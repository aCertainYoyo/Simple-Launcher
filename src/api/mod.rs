pub mod auth;
pub mod cf_import;
pub mod export;
pub mod loaders;
pub mod modrinth;
pub mod mojang;
pub mod skins;

use anyhow::{anyhow, Context, Result};
use futures_util::StreamExt;
use reqwest::Client;
use sha1::Digest as _;
use std::path::Path;
use tokio::io::AsyncWriteExt;

pub const USER_AGENT: &str = "SimpleLauncher/1.2.11 (https://github.com/aCertainYoyo/Simple-Launcher)";

pub fn build_http_client() -> Result<Client> {
    Client::builder()
        .user_agent(USER_AGENT)
        .timeout(std::time::Duration::from_secs(60))
        .connect_timeout(std::time::Duration::from_secs(15))
        .build()
        .context("Failed to initialize HTTP client")
}

#[derive(Debug, Clone, Copy)]
pub enum HashCheck<'a> {
    None,
    Sha1(&'a str),
    Sha512(&'a str),
}

pub fn verify_file_hash(path: &Path, check: HashCheck<'_>) -> bool {
    if !path.is_file() {
        return false;
    }
    match check {
        HashCheck::None => true,
        HashCheck::Sha1(expected) => {
            if let Ok(bytes) = std::fs::read(path) {
                let mut h = sha1::Sha1::new();
                h.update(&bytes);
                let got = hex::encode(h.finalize());
                got.eq_ignore_ascii_case(expected)
            } else {
                false
            }
        }
        HashCheck::Sha512(expected) => {
            if let Ok(bytes) = std::fs::read(path) {
                let mut h = sha2::Sha512::new();
                h.update(&bytes);
                let got = hex::encode(h.finalize());
                got.eq_ignore_ascii_case(expected)
            } else {
                false
            }
        }
    }
}

/// Downloads a URL to `dest`, skipping if the file already exists and matches `check`.
/// Writes to a `.part` temp file first and renames atomically upon verification.
pub async fn download_file(
    client: &Client,
    url: &str,
    dest: &Path,
    check: HashCheck<'_>,
) -> Result<()> {
    if !matches!(check, HashCheck::None) && verify_file_hash(dest, check) {
        return Ok(());
    }
    if matches!(check, HashCheck::None) && dest.is_file() && dest.metadata().map(|m| m.len() > 0).unwrap_or(false) {
        return Ok(());
    }

    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let tmp = dest.with_extension(format!(
        "{}.part",
        dest.extension()
            .and_then(|s| s.to_str())
            .unwrap_or("tmp")
    ));

    let resp = client
        .get(url)
        .send()
        .await
        .with_context(|| format!("Request failed for {}", url))?;

    if !resp.status().is_success() {
        return Err(anyhow!("HTTP {} downloading {}", resp.status(), url));
    }

    let mut file = tokio::fs::File::create(&tmp)
        .await
        .with_context(|| format!("Failed creating temp file {}", tmp.display()))?;

    let mut sha1_hasher = matches!(check, HashCheck::Sha1(_)).then(sha1::Sha1::new);
    let mut sha512_hasher = matches!(check, HashCheck::Sha512(_)).then(sha2::Sha512::new);

    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.with_context(|| format!("Stream error downloading {}", url))?;
        if let Some(ref mut h) = sha1_hasher {
            h.update(&bytes);
        }
        if let Some(ref mut h) = sha512_hasher {
            h.update(&bytes);
        }
        file.write_all(&bytes).await?;
    }
    file.flush().await?;
    drop(file);

    match check {
        HashCheck::None => {}
        HashCheck::Sha1(expected) => {
            let got = hex::encode(sha1_hasher.unwrap().finalize());
            if !got.eq_ignore_ascii_case(expected) {
                let _ = tokio::fs::remove_file(&tmp).await;
                return Err(anyhow!(
                    "SHA-1 mismatch for {}: expected {}, got {}",
                    url,
                    expected,
                    got
                ));
            }
        }
        HashCheck::Sha512(expected) => {
            let got = hex::encode(sha512_hasher.unwrap().finalize());
            if !got.eq_ignore_ascii_case(expected) {
                let _ = tokio::fs::remove_file(&tmp).await;
                return Err(anyhow!(
                    "SHA-512 mismatch for {}: expected {}, got {}",
                    url,
                    expected,
                    got
                ));
            }
        }
    }

    if dest.exists() {
        let _ = tokio::fs::remove_file(dest).await;
    }
    tokio::fs::rename(&tmp, dest).await?;
    Ok(())
}

#[cfg(test)]
mod live_api_tests {
    use super::*;
    use crate::models::{LoaderType, ModrinthProjectType, ModrinthSort};

    /// Run with `cargo test live_apis_smoke -- --ignored --nocapture` (requires network).
    #[tokio::test]
    #[ignore]
    async fn live_apis_smoke() {
        let client = build_http_client().expect("http client");

        // 1. Mojang version manifest
        let versions = mojang::fetch_version_manifest(&client)
            .await
            .expect("Mojang version manifest");
        assert!(versions.len() > 50, "Expected 50+ MC versions");
        let latest_release = versions
            .iter()
            .find(|v| v.version_type == "release")
            .expect("latest release");
        println!("Mojang OK: {} versions, latest release = {}", versions.len(), latest_release.id);

        // 2. Fabric loader versions for 1.21.1
        let fabric = loaders::fetch_loader_versions(&client, LoaderType::Fabric, "1.21.1")
            .await
            .expect("Fabric versions");
        assert!(!fabric.is_empty(), "Expected Fabric versions for 1.21.1");
        println!("Fabric OK: {} versions, top = {}", fabric.len(), fabric[0].version);

        // 3. NeoForge versions for 1.21.1
        let neoforge = loaders::fetch_loader_versions(&client, LoaderType::NeoForge, "1.21.1")
            .await
            .expect("NeoForge versions");
        assert!(!neoforge.is_empty(), "Expected NeoForge versions for 1.21.1");
        println!("NeoForge OK: {} versions, top = {}", neoforge.len(), neoforge[0].version);

        // 4. Forge versions for 1.20.1
        let forge = loaders::fetch_loader_versions(&client, LoaderType::Forge, "1.20.1")
            .await
            .expect("Forge versions");
        assert!(!forge.is_empty(), "Expected Forge versions for 1.20.1");
        println!("Forge OK: {} versions, top = {}", forge.len(), forge[0].label);

        // 5. Modrinth search for Sodium (Fabric 1.21.1)
        let search = modrinth::search_projects(
            &client,
            &modrinth::ModrinthSearchQuery {
                query: "sodium".into(),
                project_type: ModrinthProjectType::Mod,
                loader: Some(LoaderType::Fabric),
                mc_version: Some("1.21.1".into()),
                categories: Vec::new(),
                client_env: false,
                server_env: false,
                sort: ModrinthSort::Downloads,
                offset: 0,
                limit: 5,
            },
        )
        .await
        .expect("Modrinth search");
        assert!(!search.hits.is_empty(), "Expected Modrinth hits for sodium");
        let top = &search.hits[0];
        println!("Modrinth Search OK: {} hits, top = {} ({})", search.total_hits, top.title, top.project_id);

        // 6. Modrinth versions for top hit
        let mod_vers = modrinth::get_project_versions(
            &client,
            &top.project_id,
            Some(LoaderType::Fabric),
            Some("1.21.1"),
        )
        .await
        .expect("Modrinth project versions");
        assert!(!mod_vers.is_empty(), "Expected versions for top hit");
        println!("Modrinth Versions OK: {} compatible versions, latest = {}", mod_vers.len(), mod_vers[0].version_number);
    }
}

