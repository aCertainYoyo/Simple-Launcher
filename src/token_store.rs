use anyhow::{anyhow, Context, Result};
use base64::Engine as _;
use keyring::{Entry, Error as KeyringError};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const KEYRING_SERVICE: &str = "com.acertainyoyo.SimpleLauncher";
const CHUNK_MANIFEST_PREFIX: &str = "sl_chunks:v1:";
const VAULT_HEADER_PREFIX: &str = "sl_vault:v1:";

/// Windows Credential Manager (`CredWriteW`) caps credential blobs at 2,560 bytes (`CRED_MAX_CREDENTIAL_BLOB_SIZE`),
/// and `keyring` encodes passwords as UTF-16LE on Windows (2 bytes per ASCII/BMP char).
/// Capping each chunk at 800 UTF-8 bytes keeps every Windows blob safely <= 1,600 UTF-16LE bytes.
const MAX_CHUNK_BYTES: usize = 800;

/// Cross-platform secure token store:
/// 1. Primary: OS keychain via `keyring` (Windows Credential Manager, macOS Keychain, Linux Secret Service)
///    with automatic chunking for long Microsoft OAuth2 / Minecraft JWTs on Windows.
/// 2. Fallback: Authenticated encrypted local vault (`tokens.vault` + `0600` `.vault_key`) when the OS
///    has no Secret Service daemon available (e.g. minimal Linux WMs or headless environments).
pub struct TokenStore {
    root: PathBuf,
}

impl TokenStore {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn store_account_tokens(
        &self,
        account_id: &str,
        access_token: Option<&str>,
        refresh_token: Option<&str>,
    ) -> Result<()> {
        self.set_or_clear_slot(&access_slot(account_id), access_token)?;
        self.set_or_clear_slot(&refresh_slot(account_id), refresh_token)?;
        Ok(())
    }

    pub fn load_account_tokens(&self, account_id: &str) -> (Option<String>, Option<String>) {
        let access = self.get_slot(&access_slot(account_id));
        let refresh = self.get_slot(&refresh_slot(account_id));
        (access, refresh)
    }

    pub fn delete_account_tokens(&self, account_id: &str) {
        let _ = self.delete_slot(&access_slot(account_id));
        let _ = self.delete_slot(&refresh_slot(account_id));
    }

    fn set_or_clear_slot(&self, slot: &str, value: Option<&str>) -> Result<()> {
        match value.filter(|v| !v.is_empty()) {
            Some(secret) => self.set_slot(slot, secret),
            None => {
                self.delete_slot(slot);
                Ok(())
            }
        }
    }

    fn set_slot(&self, slot: &str, secret: &str) -> Result<()> {
        match keyring_set_chunked(slot, secret) {
            Ok(()) => {
                // Remove any stale fallback entry so secrets live exclusively in the OS keychain
                let _ = self.fallback_delete(slot);
                Ok(())
            }
            Err(_) => {
                // Clear any stale OS keychain entry so it cannot shadow the fallback vault
                let _ = keyring_delete_chunked(slot);
                // OS keychain unavailable (e.g. Linux without Secret Service) -> encrypted fallback vault
                self.fallback_set(slot, secret)
            }
        }
    }

    fn get_slot(&self, slot: &str) -> Option<String> {
        match keyring_get_chunked(slot) {
            Ok(Some(val)) => return Some(val),
            Ok(None) | Err(_) => {}
        }
        self.fallback_get(slot).ok().flatten()
    }

    fn delete_slot(&self, slot: &str) {
        let _ = keyring_delete_chunked(slot);
        let _ = self.fallback_delete(slot);
    }

    // ---- Encrypted Local Fallback Vault (for Linux without Secret Service) ----

    fn vault_path(&self) -> PathBuf {
        self.root.join("tokens.vault")
    }

    fn vault_key_path(&self) -> PathBuf {
        self.root.join(".vault_key")
    }

    fn load_or_create_vault_key(&self) -> Result<[u8; 32]> {
        let key_path = self.vault_key_path();
        if let Ok(raw) = fs::read(&key_path) {
            if raw.len() == 32 {
                let mut key = [0u8; 32];
                key.copy_from_slice(&raw);
                return Ok(key);
            }
        }
        fs::create_dir_all(&self.root)?;
        let mut h = Sha256::new();
        for _ in 0..4 {
            h.update(Uuid::new_v4().as_bytes());
        }
        let key: [u8; 32] = h.finalize().into();
        write_private_file(&key_path, &key)?;
        Ok(key)
    }

    fn load_fallback_map(&self) -> Result<HashMap<String, String>> {
        let path = self.vault_path();
        if !path.is_file() {
            return Ok(HashMap::new());
        }
        let encoded = fs::read_to_string(&path)?;
        let key = self.load_or_create_vault_key()?;
        let plain = decrypt_vault_payload(&key, encoded.trim())?;
        let map: HashMap<String, String> =
            serde_json::from_slice(&plain).context("Corrupted fallback token vault JSON")?;
        Ok(map)
    }

    fn save_fallback_map(&self, map: &HashMap<String, String>) -> Result<()> {
        let path = self.vault_path();
        if map.is_empty() {
            if path.exists() {
                let _ = fs::remove_file(&path);
            }
            return Ok(());
        }
        fs::create_dir_all(&self.root)?;
        let key = self.load_or_create_vault_key()?;
        let plain = serde_json::to_vec(map)?;
        let payload = encrypt_vault_payload(&key, &plain);
        write_private_file(&path, payload.as_bytes())?;
        Ok(())
    }

    fn fallback_set(&self, slot: &str, secret: &str) -> Result<()> {
        let mut map = self.load_fallback_map().unwrap_or_default();
        map.insert(slot.to_string(), secret.to_string());
        self.save_fallback_map(&map)
    }

    fn fallback_get(&self, slot: &str) -> Result<Option<String>> {
        let map = self.load_fallback_map()?;
        Ok(map.get(slot).cloned())
    }

    fn fallback_delete(&self, slot: &str) -> Result<()> {
        let path = self.vault_path();
        if !path.is_file() {
            return Ok(());
        }
        let mut map = self.load_fallback_map().unwrap_or_default();
        if map.remove(slot).is_some() {
            self.save_fallback_map(&map)?;
        }
        Ok(())
    }
}

fn access_slot(account_id: &str) -> String {
    format!("access:{}", account_id)
}

fn refresh_slot(account_id: &str) -> String {
    format!("refresh:{}", account_id)
}

fn chunk_slot(slot: &str, idx: usize) -> String {
    format!("{}#{}", slot, idx)
}

/// Splits a UTF-8 string into slices each at most `max_bytes` bytes long along valid char boundaries.
pub fn split_secret_chunks(secret: &str, max_bytes: usize) -> Vec<&str> {
    let limit = max_bytes.max(16);
    if secret.len() <= limit {
        return vec![secret];
    }
    let mut chunks = Vec::new();
    let mut start = 0usize;
    while start < secret.len() {
        let mut end = (start + limit).min(secret.len());
        while end > start && !secret.is_char_boundary(end) {
            end -= 1;
        }
        if end == start {
            // Single character exceeds limit; take that character
            if let Some(ch) = secret[start..].chars().next() {
                end = start + ch.len_utf8();
            } else {
                break;
            }
        }
        chunks.push(&secret[start..end]);
        start = end;
    }
    chunks
}

fn parse_chunk_manifest(raw: &str) -> Option<usize> {
    let rest = raw.strip_prefix(CHUNK_MANIFEST_PREFIX)?;
    rest.trim().parse::<usize>().ok().filter(|&n| n > 0 && n <= 64)
}

fn keyring_set_chunked(slot: &str, secret: &str) -> Result<()> {
    let root_entry = Entry::new(KEYRING_SERVICE, slot)?;
    let old_chunks = match root_entry.get_password() {
        Ok(existing) => parse_chunk_manifest(&existing).unwrap_or(0),
        Err(_) => 0,
    };

    let chunks = split_secret_chunks(secret, MAX_CHUNK_BYTES);
    if chunks.len() == 1 && !secret.starts_with(CHUNK_MANIFEST_PREFIX) {
        root_entry.set_password(secret)?;
        for i in 0..old_chunks {
            let _ = Entry::new(KEYRING_SERVICE, &chunk_slot(slot, i))
                .and_then(|e| e.delete_credential());
        }
    } else {
        for (i, chunk) in chunks.iter().enumerate() {
            if let Err(err) = Entry::new(KEYRING_SERVICE, &chunk_slot(slot, i))
                .and_then(|e| e.set_password(chunk))
            {
                for j in 0..i {
                    let _ = Entry::new(KEYRING_SERVICE, &chunk_slot(slot, j))
                        .and_then(|e| e.delete_credential());
                }
                return Err(err.into());
            }
        }
        let manifest = format!("{}{}", CHUNK_MANIFEST_PREFIX, chunks.len());
        if let Err(err) = root_entry.set_password(&manifest) {
            for j in 0..chunks.len() {
                let _ = Entry::new(KEYRING_SERVICE, &chunk_slot(slot, j))
                    .and_then(|e| e.delete_credential());
            }
            return Err(err.into());
        }
        for i in chunks.len()..old_chunks {
            let _ = Entry::new(KEYRING_SERVICE, &chunk_slot(slot, i))
                .and_then(|e| e.delete_credential());
        }
    }
    Ok(())
}

fn keyring_get_chunked(slot: &str) -> std::result::Result<Option<String>, KeyringError> {
    let root_entry = Entry::new(KEYRING_SERVICE, slot)?;
    let raw = match root_entry.get_password() {
        Ok(v) => v,
        Err(KeyringError::NoEntry) => return Ok(None),
        Err(e) => return Err(e),
    };

    if let Some(count) = parse_chunk_manifest(&raw) {
        let mut combined = String::new();
        for i in 0..count {
            let chunk = Entry::new(KEYRING_SERVICE, &chunk_slot(slot, i))?.get_password()?;
            combined.push_str(&chunk);
        }
        Ok(Some(combined))
    } else {
        Ok(Some(raw))
    }
}

fn keyring_delete_chunked(slot: &str) -> Result<()> {
    let root_entry = Entry::new(KEYRING_SERVICE, slot)?;
    let old_chunks = match root_entry.get_password() {
        Ok(existing) => parse_chunk_manifest(&existing).unwrap_or(0),
        Err(_) => 0,
    };
    for i in 0..old_chunks {
        let _ = Entry::new(KEYRING_SERVICE, &chunk_slot(slot, i))
            .and_then(|e| e.delete_credential());
    }
    match root_entry.delete_credential() {
        Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

// ---- Authenticated Encryption (SHA-256-CTR + HMAC-SHA256) for Fallback Vault ----

fn derive_subkey(master: &[u8; 32], domain: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(domain);
    h.update(master);
    h.finalize().into()
}

fn hmac_sha256(key: &[u8; 32], parts: &[&[u8]]) -> [u8; 32] {
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..32 {
        ipad[i] ^= key[i];
        opad[i] ^= key[i];
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    for p in parts {
        inner.update(p);
    }
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    outer.finalize().into()
}

fn xor_sha256_ctr(enc_key: &[u8; 32], nonce: &[u8; 16], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut ctr = 0u64;
    for chunk in data.chunks(32) {
        let mut h = Sha256::new();
        h.update(enc_key);
        h.update(nonce);
        h.update(ctr.to_be_bytes());
        let stream: [u8; 32] = h.finalize().into();
        for (i, &b) in chunk.iter().enumerate() {
            out.push(b ^ stream[i]);
        }
        ctr = ctr.wrapping_add(1);
    }
    out
}

pub fn encrypt_vault_payload(master_key: &[u8; 32], plaintext: &[u8]) -> String {
    let enc_key = derive_subkey(master_key, b"SimpleLauncher-Vault-Enc-v1");
    let mac_key = derive_subkey(master_key, b"SimpleLauncher-Vault-Mac-v1");
    let nonce: [u8; 16] = *Uuid::new_v4().as_bytes();
    let ciphertext = xor_sha256_ctr(&enc_key, &nonce, plaintext);
    let tag = hmac_sha256(&mac_key, &[VAULT_HEADER_PREFIX.as_bytes(), &nonce, &ciphertext]);

    let mut combined = Vec::with_capacity(16 + ciphertext.len() + 32);
    combined.extend_from_slice(&nonce);
    combined.extend_from_slice(&ciphertext);
    combined.extend_from_slice(&tag);
    format!(
        "{}{}",
        VAULT_HEADER_PREFIX,
        base64::engine::general_purpose::STANDARD.encode(combined)
    )
}

pub fn decrypt_vault_payload(master_key: &[u8; 32], payload: &str) -> Result<Vec<u8>> {
    let b64 = payload
        .strip_prefix(VAULT_HEADER_PREFIX)
        .ok_or_else(|| anyhow!("Unrecognized token vault format"))?;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .context("Invalid base64 in token vault")?;
    if raw.len() < 16 + 32 {
        return Err(anyhow!("Truncated token vault payload"));
    }

    let nonce: [u8; 16] = raw[0..16].try_into().unwrap();
    let ciphertext = &raw[16..raw.len() - 32];
    let given_tag = &raw[raw.len() - 32..];

    let enc_key = derive_subkey(master_key, b"SimpleLauncher-Vault-Enc-v1");
    let mac_key = derive_subkey(master_key, b"SimpleLauncher-Vault-Mac-v1");
    let expected_tag =
        hmac_sha256(&mac_key, &[VAULT_HEADER_PREFIX.as_bytes(), &nonce, ciphertext]);

    // Constant-time MAC verification
    let mut diff = 0u8;
    for i in 0..32 {
        diff |= given_tag[i] ^ expected_tag[i];
    }
    if diff != 0 {
        return Err(anyhow!("Token vault authentication check failed"));
    }

    Ok(xor_sha256_ctr(&enc_key, &nonce, ciphertext))
}

/// Writes a file with owner-only (`0600`) permissions on Unix systems.
pub fn write_private_file(path: &Path, bytes: &[u8]) -> Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut f = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(bytes)?;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
        Ok(())
    }
    #[cfg(not(unix))]
    {
        fs::write(path, bytes)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_split_long_jwt_for_windows_credential_limit() {
        // 3,200-char token exceeds Windows CredWriteW 2,560-byte limit
        let jwt = "eyJhbGciOiJSUzI1NiJ9.".repeat(150) + "émoji_tail";
        assert!(jwt.len() > 2560);
        let chunks = split_secret_chunks(&jwt, MAX_CHUNK_BYTES);
        assert!(chunks.len() >= 4);
        for c in &chunks {
            assert!(c.len() <= MAX_CHUNK_BYTES);
            // UTF-16LE byte length on Windows stays well under 2,560 bytes
            assert!(c.encode_utf16().count() * 2 < 2560);
        }
        let rejoined: String = chunks.concat();
        assert_eq!(rejoined, jwt);
    }

    #[test]
    fn test_encrypted_fallback_vault_roundtrip_and_tamper_detection() {
        let key = [0x42u8; 32];
        let secret = b"super-secret-microsoft-oauth-refresh-token-value";
        let encrypted = encrypt_vault_payload(&key, secret);
        assert!(encrypted.starts_with(VAULT_HEADER_PREFIX));
        assert!(!encrypted.contains("super-secret"));

        let decrypted = decrypt_vault_payload(&key, &encrypted).unwrap();
        assert_eq!(decrypted, secret);

        // Tamper one byte in the ciphertext -> HMAC verification MUST reject
        let mut raw = base64::engine::general_purpose::STANDARD
            .decode(encrypted.strip_prefix(VAULT_HEADER_PREFIX).unwrap())
            .unwrap();
        raw[20] ^= 0xff;
        let tampered = format!(
            "{}{}",
            VAULT_HEADER_PREFIX,
            base64::engine::general_purpose::STANDARD.encode(raw)
        );
        assert!(decrypt_vault_payload(&key, &tampered).is_err());
    }

    #[test]
    fn test_token_store_end_to_end_long_tokens_and_delete() {
        let tmp = std::env::temp_dir().join(format!("sl_tok_test_{}", Uuid::new_v4()));
        fs::create_dir_all(&tmp).unwrap();
        let store = TokenStore::new(tmp.clone());
        let acc_id = format!("test-acc-{}", Uuid::new_v4());
        let long_access = format!("eyJ.access.{}", "A".repeat(2900));
        let long_refresh = format!("M.C500.refresh.{}", "R".repeat(1900));

        store
            .store_account_tokens(&acc_id, Some(&long_access), Some(&long_refresh))
            .unwrap();

        let (got_a, got_r) = store.load_account_tokens(&acc_id);
        assert_eq!(got_a.as_deref(), Some(long_access.as_str()));
        assert_eq!(got_r.as_deref(), Some(long_refresh.as_str()));

        store.delete_account_tokens(&acc_id);
        let (after_a, after_r) = store.load_account_tokens(&acc_id);
        assert!(after_a.is_none());
        assert!(after_r.is_none());

        let _ = fs::remove_dir_all(&tmp);
    }
}
