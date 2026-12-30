use crate::models::{
    Account, CustomCapeEntry, InstalledMod, Instance, LauncherSettings, SkinHistoryEntry,
    SkinVariant,
};
use anyhow::{Context, Result};
use directories::ProjectDirs;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Storage {
    pub root: PathBuf,
}

impl Storage {
    pub fn new() -> Result<Self> {
        let root = if let Some(proj) = ProjectDirs::from("com", "aCertainYoyo", "SimpleLauncher") {
            proj.data_dir().to_path_buf()
        } else {
            std::env::current_dir()?.join("simple_launcher_data")
        };
        let storage = Self { root };
        storage.ensure_dirs()?;
        Ok(storage)
    }

    #[allow(dead_code)]
    pub fn with_root(root: PathBuf) -> Result<Self> {
        let storage = Self { root };
        storage.ensure_dirs()?;
        Ok(storage)
    }

    pub fn ensure_dirs(&self) -> Result<()> {
        for dir in [
            self.root.clone(),
            self.instances_dir(),
            self.versions_dir(),
            self.libraries_dir(),
            self.assets_dir(),
            self.runtimes_dir(),
            self.cache_dir(),
            self.skins_dir(),
        ] {
            fs::create_dir_all(&dir)
                .with_context(|| format!("Failed to create directory {}", dir.display()))?;
        }
        Ok(())
    }

    pub fn instances_dir(&self) -> PathBuf {
        self.root.join("instances")
    }

    pub fn instance_dir(&self, instance_id: &str) -> PathBuf {
        self.instances_dir().join(instance_id)
    }

    pub fn instance_mods_dir(&self, instance_id: &str) -> PathBuf {
        self.instance_dir(instance_id).join("mods")
    }

    pub fn versions_dir(&self) -> PathBuf {
        self.root.join("versions")
    }

    pub fn libraries_dir(&self) -> PathBuf {
        self.root.join("libraries")
    }

    pub fn assets_dir(&self) -> PathBuf {
        self.root.join("assets")
    }

    pub fn runtimes_dir(&self) -> PathBuf {
        self.root.join("runtimes")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.root.join("cache")
    }

    pub fn skins_dir(&self) -> PathBuf {
        self.root.join("skins")
    }

    pub fn skin_file_path(&self, skin_id: &str) -> PathBuf {
        self.skins_dir().join(format!("{}.png", skin_id))
    }

    pub fn default_skins_dir(&self) -> PathBuf {
        self.skins_dir().join("default_skins")
    }

    pub fn capes_dir(&self) -> PathBuf {
        self.skins_dir().join("capes")
    }

    pub fn cape_file_path(&self, cape_id: &str) -> PathBuf {
        let safe: String = cape_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        self.capes_dir().join(format!("{}.png", safe))
    }

    pub fn custom_capes_dir(&self) -> PathBuf {
        self.capes_dir().join("custom")
    }

    pub fn custom_cape_file_path(&self, id: &str) -> PathBuf {
        self.custom_capes_dir().join(format!("{}.png", id))
    }

    pub fn load_custom_capes(&self) -> Vec<CustomCapeEntry> {
        let path = self.custom_capes_dir().join("custom_capes.json");
        let mut list: Vec<CustomCapeEntry> = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        list.sort_by(|a, b| b.added_at.cmp(&a.added_at));
        list
    }

    pub fn save_custom_capes(&self, list: &[CustomCapeEntry]) -> Result<()> {
        fs::create_dir_all(self.custom_capes_dir())?;
        let path = self.custom_capes_dir().join("custom_capes.json");
        fs::write(&path, serde_json::to_string_pretty(list)?)?;
        Ok(())
    }

    pub fn record_custom_cape(
        &self,
        name: String,
        png_bytes: &[u8],
    ) -> Result<(CustomCapeEntry, Vec<CustomCapeEntry>)> {
        fs::create_dir_all(self.custom_capes_dir())?;
        let sha = crate::api::skins::sha256_hex(png_bytes);
        let mut list = self.load_custom_capes();
        if let Some(existing) = list.iter().find(|c| c.sha256 == sha).cloned() {
            let p = self.custom_cape_file_path(&existing.id);
            if !p.is_file() {
                fs::write(&p, png_bytes)?;
            }
            return Ok((existing, list));
        }
        let entry = CustomCapeEntry {
            id: format!("custom_{}", uuid::Uuid::new_v4().simple()),
            name: if name.trim().is_empty() {
                "Custom Cape".to_string()
            } else {
                name.trim().to_string()
            },
            sha256: sha,
            added_at: chrono::Utc::now(),
        };
        fs::write(self.custom_cape_file_path(&entry.id), png_bytes)?;
        list.insert(0, entry.clone());
        self.save_custom_capes(&list)?;
        Ok((entry, list))
    }

    pub fn delete_custom_cape(&self, id: &str) -> Result<Vec<CustomCapeEntry>> {
        let mut list = self.load_custom_capes();
        list.retain(|c| c.id != id);
        let _ = fs::remove_file(self.custom_cape_file_path(id));
        self.save_custom_capes(&list)?;
        Ok(list)
    }

    pub fn load_skin_history(&self) -> Vec<SkinHistoryEntry> {
        let path = self.skins_dir().join("history.json");
        let mut entries: Vec<SkinHistoryEntry> = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        entries.sort_by(|a, b| b.last_used.cmp(&a.last_used));
        entries
    }

    pub fn save_skin_history(&self, entries: &[SkinHistoryEntry]) -> Result<()> {
        fs::create_dir_all(self.skins_dir())?;
        let path = self.skins_dir().join("history.json");
        fs::write(&path, serde_json::to_string_pretty(entries)?)?;
        Ok(())
    }

    /// Saves a skin PNG into the persistent Skin History (deduplicating by SHA-256 + variant).
    pub fn record_skin_in_history(
        &self,
        name: String,
        variant: SkinVariant,
        source: String,
        png_bytes: &[u8],
    ) -> Result<Vec<SkinHistoryEntry>> {
        fs::create_dir_all(self.skins_dir())?;
        let sha = crate::api::skins::sha256_hex(png_bytes);
        let mut history = self.load_skin_history();
        let now = chrono::Utc::now();

        if let Some(existing) = history
            .iter_mut()
            .find(|e| e.sha256 == sha && e.variant == variant)
        {
            existing.last_used = now;
            existing.use_count = existing.use_count.saturating_add(1);
            if !name.trim().is_empty() {
                existing.name = name;
            }
            let p = self.skin_file_path(&existing.id);
            if !p.is_file() {
                fs::write(&p, png_bytes)?;
            }
        } else {
            let id = uuid::Uuid::new_v4().to_string();
            fs::write(self.skin_file_path(&id), png_bytes)?;
            history.push(SkinHistoryEntry {
                id,
                name: if name.trim().is_empty() {
                    "Custom Skin".to_string()
                } else {
                    name
                },
                variant,
                sha256: sha,
                source,
                added_at: now,
                last_used: now,
                use_count: 1,
            });
        }

        history.sort_by(|a, b| b.last_used.cmp(&a.last_used));
        self.save_skin_history(&history)?;
        Ok(history)
    }

    pub fn delete_skin_from_history(&self, skin_id: &str) -> Result<Vec<SkinHistoryEntry>> {
        let mut history = self.load_skin_history();
        history.retain(|e| e.id != skin_id);
        let _ = fs::remove_file(self.skin_file_path(skin_id));
        self.save_skin_history(&history)?;
        Ok(history)
    }

    pub fn natives_dir(&self, version_id: &str) -> PathBuf {
        self.versions_dir().join(version_id).join("natives")
    }

    pub fn ensure_launcher_profiles_stub(&self) -> Result<()> {
        let path = self.root.join("launcher_profiles.json");
        if !path.exists() {
            let stub = serde_json::json!({
                "profiles": {},
                "version": 3
            });
            fs::write(&path, serde_json::to_string_pretty(&stub)?)?;
        }
        Ok(())
    }

    pub fn load_instances(&self) -> Vec<Instance> {
        let path = self.root.join("instances.json");
        fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_instances(&self, instances: &[Instance]) -> Result<()> {
        let path = self.root.join("instances.json");
        let data = serde_json::to_string_pretty(instances)?;
        fs::write(&path, data)?;
        Ok(())
    }

    pub fn load_accounts(&self) -> Vec<Account> {
        let path = self.root.join("accounts.json");
        let mut accounts: Vec<Account> = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        let store = crate::token_store::TokenStore::new(self.root.clone());
        let mut migrated_plaintext = false;

        for acc in &mut accounts {
            let has_legacy_plaintext = acc
                .access_token
                .as_deref()
                .map(|s| !s.is_empty())
                .unwrap_or(false)
                || acc
                    .refresh_token
                    .as_deref()
                    .map(|s| !s.is_empty())
                    .unwrap_or(false);

            if has_legacy_plaintext {
                if store
                    .store_account_tokens(
                        &acc.id,
                        acc.access_token.as_deref(),
                        acc.refresh_token.as_deref(),
                    )
                    .is_ok()
                {
                    migrated_plaintext = true;
                }
            } else {
                let (access, refresh) = store.load_account_tokens(&acc.id);
                acc.access_token = access;
                acc.refresh_token = refresh;
            }
        }

        // Scrub legacy plaintext tokens from accounts.json immediately after migrating to OS keychain / encrypted vault
        if migrated_plaintext {
            let _ = self.write_accounts_metadata_only(&accounts);
        }

        accounts
    }

    pub fn save_accounts(&self, accounts: &[Account]) -> Result<()> {
        let store = crate::token_store::TokenStore::new(self.root.clone());
        for acc in accounts {
            store.store_account_tokens(
                &acc.id,
                acc.access_token.as_deref(),
                acc.refresh_token.as_deref(),
            )?;
        }
        self.write_accounts_metadata_only(accounts)
    }

    pub fn delete_account_tokens(&self, account_id: &str) {
        let store = crate::token_store::TokenStore::new(self.root.clone());
        store.delete_account_tokens(account_id);
    }

    fn write_accounts_metadata_only(&self, accounts: &[Account]) -> Result<()> {
        let path = self.root.join("accounts.json");
        let sanitized: Vec<Account> = accounts
            .iter()
            .map(|a| {
                let mut copy = a.clone();
                copy.access_token = None;
                copy.refresh_token = None;
                copy
            })
            .collect();
        let data = serde_json::to_string_pretty(&sanitized)?;
        crate::token_store::write_private_file(&path, data.as_bytes())?;
        Ok(())
    }

    pub fn load_settings(&self) -> LauncherSettings {
        let path = self.root.join("settings.json");
        fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &LauncherSettings) -> Result<()> {
        let path = self.root.join("settings.json");
        let data = serde_json::to_string_pretty(settings)?;
        fs::write(&path, data)?;
        Ok(())
    }

    pub fn ensure_instance_dirs(&self, instance_id: &str) -> Result<PathBuf> {
        let dir = self.instance_dir(instance_id);
        fs::create_dir_all(dir.join("mods"))?;
        fs::create_dir_all(dir.join("resourcepacks"))?;
        fs::create_dir_all(dir.join("datapacks"))?;
        fs::create_dir_all(dir.join("shaderpacks"))?;
        fs::create_dir_all(dir.join("saves"))?;
        fs::create_dir_all(dir.join("config"))?;
        Ok(dir)
    }

    /// Scans resourcepacks, datapacks, or shaderpacks in an instance folder.
    pub fn scan_instance_pack_files(&self, instance_id: &str, subdir: &str) -> Vec<InstalledMod> {
        let dir = self.instance_dir(instance_id).join(subdir);
        let Ok(entries) = fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut items = Vec::new();
        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().to_string();
            let lower = file_name.to_ascii_lowercase();
            let enabled = if lower.ends_with(".zip") || lower.ends_with(".jar") {
                true
            } else if lower.ends_with(".zip.disabled") || lower.ends_with(".jar.disabled") {
                false
            } else {
                continue;
            };
            let file_size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            let display_name = file_name
                .trim_end_matches(".disabled")
                .trim_end_matches(".zip")
                .trim_end_matches(".jar")
                .to_string();
            let icon_bytes = extract_pack_zip_icon(&path);
            items.push(InstalledMod {
                file_name,
                path,
                enabled,
                display_name,
                mod_id: None,
                version: None,
                description: None,
                authors: Vec::new(),
                file_size,
                icon_bytes,
            });
        }
        items.sort_by(|a, b| {
            a.display_name
                .to_ascii_lowercase()
                .cmp(&b.display_name.to_ascii_lowercase())
        });
        items
    }

    /// Duplicates an entire instance folder to a brand-new instance ID.
    pub fn duplicate_instance_files(&self, src_id: &str, dst_id: &str) -> Result<()> {
        let src = self.instance_dir(src_id);
        let dst = self.instance_dir(dst_id);
        copy_dir_recursive(&src, &dst)
    }

    pub fn account_avatar_path(&self, account_id: &str) -> PathBuf {
        self.skins_dir().join(format!("avatar_{}.png", account_id))
    }

    pub fn save_account_avatar(&self, account_id: &str, skin_png: &[u8]) -> Result<()> {
        fs::create_dir_all(self.skins_dir())?;
        let rgba = crate::api::skins::decode_skin_to_64x64_rgba(skin_png)?;
        let (w, h, head) = crate::api::skins::render_head_avatar_8x8(&rgba);
        let img = image::RgbaImage::from_raw(w as u32, h as u32, head)
            .context("Failed building avatar image")?;
        img.save_with_format(self.account_avatar_path(account_id), image::ImageFormat::Png)?;
        Ok(())
    }

    pub fn delete_instance_files(&self, instance_id: &str) -> Result<()> {
        let dir = self.instance_dir(instance_id);
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        Ok(())
    }

    pub fn count_instance_mods(&self, instance_id: &str) -> usize {
        let mods_dir = self.instance_mods_dir(instance_id);
        fs::read_dir(mods_dir)
            .ok()
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter(|e| {
                        let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                        name.ends_with(".jar") || name.ends_with(".jar.disabled")
                    })
                    .count()
            })
            .unwrap_or(0)
    }

    pub fn scan_instance_mods(&self, instance_id: &str) -> Vec<InstalledMod> {
        let mods_dir = self.instance_mods_dir(instance_id);
        let Ok(entries) = fs::read_dir(&mods_dir) else {
            return Vec::new();
        };

        let mut mods = Vec::new();
        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().to_string();
            let lower = file_name.to_ascii_lowercase();
            let enabled = if lower.ends_with(".jar") {
                true
            } else if lower.ends_with(".jar.disabled") {
                false
            } else {
                continue;
            };

            let file_size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            let meta = parse_mod_jar_metadata(&path);

            let fallback_name = file_name
                .trim_end_matches(".disabled")
                .trim_end_matches(".jar")
                .to_string();

            mods.push(InstalledMod {
                file_name,
                path,
                enabled,
                display_name: meta.name.unwrap_or(fallback_name),
                mod_id: meta.id,
                version: meta.version,
                description: meta.description,
                authors: meta.authors,
                file_size,
                icon_bytes: meta.icon_bytes,
            });
        }

        mods.sort_by(|a, b| {
            a.display_name
                .to_ascii_lowercase()
                .cmp(&b.display_name.to_ascii_lowercase())
        });
        mods
    }

    pub fn toggle_mod_enabled(mod_path: &Path) -> Result<PathBuf> {
        let name = mod_path
            .file_name()
            .context("Invalid mod path")?
            .to_string_lossy()
            .to_string();
        let new_name = if let Some(stripped) = name.strip_suffix(".disabled") {
            stripped.to_string()
        } else {
            format!("{}.disabled", name)
        };
        let new_path = mod_path.with_file_name(new_name);
        fs::rename(mod_path, &new_path)?;
        Ok(new_path)
    }

    pub fn delete_mod(mod_path: &Path) -> Result<()> {
        if mod_path.exists() {
            fs::remove_file(mod_path)?;
        }
        Ok(())
    }

    /// Loads any supported image file (`png`, `jpg`, `webp`, `gif`), square-crops & resizes to 128×128 PNG,
    /// and saves it inside `instances/<instance_id>/icon.png`. Returns `"icon.png"`.
    pub fn set_instance_custom_icon(&self, instance_id: &str, src_path: &Path) -> Result<String> {
        let bytes = fs::read(src_path)
            .with_context(|| format!("Failed reading icon image {}", src_path.display()))?;
        self.save_instance_icon_bytes(instance_id, &bytes)
    }

    pub fn save_instance_icon_bytes(&self, instance_id: &str, raw_bytes: &[u8]) -> Result<String> {
        let img = image::load_from_memory(raw_bytes)
            .context("Unsupported image format (use PNG, JPG, WebP, or GIF)")?;
        let resized = img.resize_to_fill(128, 128, image::imageops::FilterType::Lanczos3);
        let dir = self.ensure_instance_dirs(instance_id)?;
        let out_path = dir.join("icon.png");
        resized
            .save_with_format(&out_path, image::ImageFormat::Png)
            .with_context(|| format!("Failed saving custom icon to {}", out_path.display()))?;
        Ok("icon.png".to_string())
    }

    pub fn instance_custom_icon_path(&self, instance_id: &str, rel_name: &str) -> PathBuf {
        self.instance_dir(instance_id).join(rel_name)
    }

    pub fn clear_instance_custom_icon(&self, instance_id: &str, rel_name: &str) {
        let p = self.instance_custom_icon_path(instance_id, rel_name);
        if p.is_file() {
            let _ = fs::remove_file(p);
        }
    }
}

#[cfg(test)]
mod icon_tests {
    use super::*;

    #[test]
    fn test_custom_icon_save_resize_and_clear() {
        let tmp = std::env::temp_dir().join(format!("sl_icon_test_{}", uuid::Uuid::new_v4()));
        let storage = Storage::with_root(tmp.clone()).unwrap();
        let src_png = tmp.join("upload.png");
        let img = image::RgbaImage::from_pixel(300, 180, image::Rgba([80, 200, 120, 255]));
        img.save(&src_png).unwrap();

        let rel = storage.set_instance_custom_icon("inst1", &src_png).unwrap();
        assert_eq!(rel, "icon.png");

        let saved = storage.instance_custom_icon_path("inst1", &rel);
        assert!(saved.is_file());
        let decoded = image::open(&saved).unwrap();
        assert_eq!(decoded.width(), 128);
        assert_eq!(decoded.height(), 128);

        storage.clear_instance_custom_icon("inst1", &rel);
        assert!(!saved.exists());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_accounts_migrate_legacy_plaintext_and_never_store_tokens_in_json() {
        let tmp = std::env::temp_dir().join(format!("sl_acc_mig_{}", uuid::Uuid::new_v4()));
        let storage = Storage::with_root(tmp.clone()).unwrap();

        let acc_id = format!("mig-acc-{}", uuid::Uuid::new_v4());
        let big_access = format!("eyJ.legacy.access.{}", "X".repeat(2800));
        let big_refresh = format!("M.C500.legacy.refresh.{}", "Y".repeat(1700));

        // Simulate a legacy plaintext accounts.json on disk
        let legacy = vec![Account {
            id: acc_id.clone(),
            username: "TestPlayer".to_string(),
            uuid: "5627dd98-e6be-3c21-b8a8-e92344183641".to_string(),
            kind: crate::models::AccountKind::Microsoft,
            access_token: Some(big_access.clone()),
            refresh_token: Some(big_refresh.clone()),
            expires_at: None,
            xuid: None,
            skin_url: None,
            capes: Vec::new(),
        }];
        fs::write(
            tmp.join("accounts.json"),
            serde_json::to_string_pretty(&legacy).unwrap(),
        )
        .unwrap();

        // 1. Loading migrates plaintext tokens out of accounts.json into OS keychain / encrypted vault
        let loaded = storage.load_accounts();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].access_token.as_deref(), Some(big_access.as_str()));
        assert_eq!(loaded[0].refresh_token.as_deref(), Some(big_refresh.as_str()));

        // 2. Plaintext copies MUST be gone from accounts.json immediately
        let raw_json = fs::read_to_string(tmp.join("accounts.json")).unwrap();
        assert!(!raw_json.contains("eyJ.legacy.access"));
        assert!(!raw_json.contains("M.C500.legacy.refresh"));

        // 3. Subsequent load hydrates tokens cleanly from secure store
        let reloaded = storage.load_accounts();
        assert_eq!(reloaded[0].access_token.as_deref(), Some(big_access.as_str()));
        assert_eq!(reloaded[0].refresh_token.as_deref(), Some(big_refresh.as_str()));

        // 4. Clean up OS keychain entries
        storage.delete_account_tokens(&acc_id);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_scan_instance_mods_extracts_embedded_jar_icon() {
        use std::io::Write;
        let tmp = std::env::temp_dir().join(format!("sl_mod_ico_{}", uuid::Uuid::new_v4()));
        let storage = Storage::with_root(tmp.clone()).unwrap();
        storage.ensure_instance_dirs("inst1").unwrap();

        let jar_path = storage.instance_mods_dir("inst1").join("demo-mod-1.0.0.jar");
        let file = fs::File::create(&jar_path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();

        zip.start_file("fabric.mod.json", opts).unwrap();
        zip.write_all(
            br#"{"id":"demomod","name":"Demo Mod","version":"1.2.3","authors":["Alice"],"icon":"assets/demomod/icon.png"}"#,
        )
        .unwrap();

        let mut png_buf = Vec::new();
        let img = image::RgbaImage::from_pixel(16, 16, image::Rgba([46, 160, 67, 255]));
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png_buf), image::ImageFormat::Png)
            .unwrap();

        zip.start_file("assets/demomod/icon.png", opts).unwrap();
        zip.write_all(&png_buf).unwrap();
        zip.finish().unwrap();

        let scanned = storage.scan_instance_mods("inst1");
        assert_eq!(scanned.len(), 1);
        assert_eq!(scanned[0].display_name, "Demo Mod");
        assert_eq!(scanned[0].version.as_deref(), Some("1.2.3"));
        assert_eq!(scanned[0].icon_bytes.as_deref(), Some(png_buf.as_slice()));

        let _ = fs::remove_dir_all(&tmp);
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    if !src.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            copy_dir_recursive(&p, &target)?;
        } else if p.is_file() {
            fs::copy(&p, &target)?;
        }
    }
    Ok(())
}

#[derive(Default)]
struct JarModMeta {
    id: Option<String>,
    name: Option<String>,
    version: Option<String>,
    description: Option<String>,
    authors: Vec<String>,
    icon_bytes: Option<Vec<u8>>,
}

fn read_zip_icon_entry<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    raw_path: &str,
) -> Option<Vec<u8>> {
    let clean = raw_path
        .trim()
        .trim_start_matches("./")
        .trim_start_matches('/')
        .replace('\\', "/");
    if clean.is_empty() {
        return None;
    }
    let mut entry = archive.by_name(&clean).ok()?;
    if entry.is_dir() || entry.size() > 4 * 1024 * 1024 {
        return None;
    }
    let mut buf = Vec::new();
    entry.read_to_end(&mut buf).ok()?;
    if buf.is_empty() {
        None
    } else {
        Some(buf)
    }
}

fn extract_pack_zip_icon(pack_path: &Path) -> Option<Vec<u8>> {
    let file = fs::File::open(pack_path).ok()?;
    let mut archive = zip::ZipArchive::new(file).ok()?;
    read_zip_icon_entry(&mut archive, "pack.png")
        .or_else(|| read_zip_icon_entry(&mut archive, "icon.png"))
}

fn parse_mod_jar_metadata(jar_path: &Path) -> JarModMeta {
    let Ok(file) = fs::File::open(jar_path) else {
        return JarModMeta::default();
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return JarModMeta::default();
    };

    let mut parsed: Option<(JarModMeta, Vec<String>)> = None;

    if let Ok(mut entry) = archive.by_name("fabric.mod.json") {
        let mut content = String::new();
        if entry.read_to_string(&mut content).is_ok() {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) {
                let id = json.get("id").and_then(|v| v.as_str()).map(String::from);
                let name = json.get("name").and_then(|v| v.as_str()).map(String::from);
                let version = json
                    .get("version")
                    .and_then(|v| v.as_str())
                    .map(String::from);
                let description = json
                    .get("description")
                    .and_then(|v| v.as_str())
                    .map(String::from);
                let authors = json
                    .get("authors")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|a| {
                                a.as_str()
                                    .map(String::from)
                                    .or_else(|| {
                                        a.get("name").and_then(|n| n.as_str()).map(String::from)
                                    })
                            })
                            .collect()
                    })
                    .unwrap_or_default();

                let mut icon_candidates = Vec::new();
                if let Some(icon_val) = json.get("icon") {
                    if let Some(s) = icon_val.as_str() {
                        icon_candidates.push(s.to_string());
                    } else if let Some(map) = icon_val.as_object() {
                        let mut sized: Vec<(u32, String)> = map
                            .iter()
                            .filter_map(|(k, v)| {
                                Some((k.parse::<u32>().unwrap_or(0), v.as_str()?.to_string()))
                            })
                            .collect();
                        sized.sort_by(|a, b| b.0.cmp(&a.0));
                        for (_, p) in sized {
                            icon_candidates.push(p);
                        }
                    }
                }

                parsed = Some((
                    JarModMeta {
                        id,
                        name,
                        version,
                        description,
                        authors,
                        icon_bytes: None,
                    },
                    icon_candidates,
                ));
            }
        }
    }

    if parsed.is_none() {
        for toml_path in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
            if let Ok(mut entry) = archive.by_name(toml_path) {
                let mut content = String::new();
                if entry.read_to_string(&mut content).is_ok() {
                    if let Ok(val) = toml::from_str::<toml::Value>(&content) {
                        let root_logo = val
                            .get("logoFile")
                            .and_then(|v| v.as_str())
                            .map(String::from);
                        if let Some(first_mod) = val
                            .get("mods")
                            .and_then(|m| m.as_array())
                            .and_then(|a| a.first())
                        {
                            let id = first_mod
                                .get("modId")
                                .and_then(|v| v.as_str())
                                .map(String::from);
                            let name = first_mod
                                .get("displayName")
                                .and_then(|v| v.as_str())
                                .map(String::from);
                            let version = first_mod
                                .get("version")
                                .and_then(|v| v.as_str())
                                .filter(|s| *s != "${file.jarVersion}")
                                .map(String::from);
                            let description = first_mod
                                .get("description")
                                .and_then(|v| v.as_str())
                                .map(|s| s.trim().to_string());
                            let authors = first_mod
                                .get("authors")
                                .and_then(|v| v.as_str())
                                .map(|s| vec![s.to_string()])
                                .unwrap_or_default();
                            let mut icon_candidates = Vec::new();
                            if let Some(s) = first_mod.get("logoFile").and_then(|v| v.as_str()) {
                                icon_candidates.push(s.to_string());
                            }
                            if let Some(s) = root_logo {
                                icon_candidates.push(s);
                            }
                            parsed = Some((
                                JarModMeta {
                                    id,
                                    name,
                                    version,
                                    description,
                                    authors,
                                    icon_bytes: None,
                                },
                                icon_candidates,
                            ));
                            break;
                        }
                    }
                }
            }
        }
    }

    let (mut meta, mut candidates) = parsed.unwrap_or_default();
    candidates.extend(
        ["icon.png", "pack.png", "logo.png"]
            .into_iter()
            .map(String::from),
    );
    for cand in candidates {
        if let Some(bytes) = read_zip_icon_entry(&mut archive, &cand) {
            meta.icon_bytes = Some(bytes);
            break;
        }
    }
    meta
}
