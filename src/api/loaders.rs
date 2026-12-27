use crate::api::{download_file, mojang, HashCheck};
use crate::models::LoaderType;
use crate::storage::Storage;
use anyhow::{anyhow, Context, Result};
use reqwest::Client;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

#[derive(Debug, Clone)]
pub struct LoaderVersionOption {
    pub version: String,
    pub label: String,
    #[allow(dead_code)]
    pub stable: bool,
}

#[derive(Debug, Deserialize)]
struct FabricLoaderResponseItem {
    loader: FabricLoaderMeta,
}

#[derive(Debug, Deserialize)]
struct FabricLoaderMeta {
    version: String,
    stable: bool,
}

#[derive(Debug, Deserialize)]
struct NeoForgeVersionsResponse {
    versions: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ForgePromotions {
    promos: HashMap<String, String>,
}

/// Fetches available loader versions for a given Minecraft version & loader type.
pub async fn fetch_loader_versions(
    client: &Client,
    loader: LoaderType,
    mc_version: &str,
) -> Result<Vec<LoaderVersionOption>> {
    match loader {
        LoaderType::Vanilla => Ok(Vec::new()),
        LoaderType::Fabric => fetch_fabric_versions(client, mc_version).await,
        LoaderType::NeoForge => fetch_neoforge_versions(client, mc_version).await,
        LoaderType::Forge => fetch_forge_versions(client, mc_version).await,
    }
}

async fn fetch_fabric_versions(
    client: &Client,
    mc_version: &str,
) -> Result<Vec<LoaderVersionOption>> {
    let url = format!(
        "https://meta.fabricmc.net/v2/versions/loader/{}",
        urlencoding::encode(mc_version)
    );
    let items: Vec<FabricLoaderResponseItem> = client
        .get(&url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    Ok(items
        .into_iter()
        .take(30)
        .map(|it| LoaderVersionOption {
            label: if it.loader.stable {
                format!("{} (stable)", it.loader.version)
            } else {
                format!("{} (beta)", it.loader.version)
            },
            version: it.loader.version,
            stable: it.loader.stable,
        })
        .collect())
}

/// Maps Minecraft version (e.g., `1.21.1`, `1.21`, `1.20.4`) to NeoForge version prefix (`21.1.`, `21.0.`, `20.4.`).
pub fn neoforge_prefix_for_mc(mc_version: &str) -> Option<String> {
    let parts: Vec<&str> = mc_version.split('.').collect();
    if parts.len() >= 2 && parts[0] == "1" {
        let minor = parts[1];
        let patch = parts.get(2).copied().unwrap_or("0");
        Some(format!("{}.{}.", minor, patch))
    } else if parts.len() >= 2 {
        // Handle newer Minecraft version schemes if any
        Some(format!("{}.{}.", parts[0], parts[1]))
    } else {
        None
    }
}

async fn fetch_neoforge_versions(
    client: &Client,
    mc_version: &str,
) -> Result<Vec<LoaderVersionOption>> {
    let url = "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge";
    let resp: NeoForgeVersionsResponse = client
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let prefix = neoforge_prefix_for_mc(mc_version).unwrap_or_default();
    let mut matching: Vec<String> = resp
        .versions
        .into_iter()
        .filter(|v| !prefix.is_empty() && v.starts_with(&prefix))
        .collect();
    // Maven returns oldest -> newest; reverse so newest is first
    matching.reverse();

    Ok(matching
        .into_iter()
        .take(30)
        .map(|v| {
            let stable = !v.contains("-beta") && !v.contains("-alpha");
            LoaderVersionOption {
                label: if stable {
                    v.clone()
                } else {
                    format!("{} (beta)", v)
                },
                version: v,
                stable,
            }
        })
        .collect())
}

async fn fetch_forge_versions(
    client: &Client,
    mc_version: &str,
) -> Result<Vec<LoaderVersionOption>> {
    let promos_url =
        "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";
    let promos = client
        .get(promos_url)
        .send()
        .await
        .ok()
        .and_then(|r| if r.status().is_success() { Some(r) } else { None });
    let promos_map = match promos {
        Some(r) => r
            .json::<ForgePromotions>()
            .await
            .map(|p| p.promos)
            .unwrap_or_default(),
        None => HashMap::new(),
    };

    let recommended = promos_map.get(&format!("{}-recommended", mc_version)).cloned();
    let latest = promos_map.get(&format!("{}-latest", mc_version)).cloned();

    let meta_url =
        "https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml";
    let xml = client
        .get(meta_url)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;

    let mc_prefix = format!("{}-", mc_version);
    let mut versions = extract_xml_tag_values(&xml, "version")
        .into_iter()
        .filter_map(|v| v.strip_prefix(&mc_prefix).map(String::from))
        .collect::<Vec<_>>();

    // Maven Forge metadata lists newest first in some mirrors or oldest first; keep recommended & latest on top
    versions.dedup();
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();

    if let Some(ref rec) = recommended {
        if seen.insert(rec.clone()) {
            out.push(LoaderVersionOption {
                version: rec.clone(),
                label: format!("{} (recommended)", rec),
                stable: true,
            });
        }
    }
    if let Some(ref lat) = latest {
        if seen.insert(lat.clone()) {
            out.push(LoaderVersionOption {
                version: lat.clone(),
                label: format!("{} (latest)", lat),
                stable: true,
            });
        }
    }

    for v in versions.into_iter().take(40) {
        if seen.insert(v.clone()) {
            out.push(LoaderVersionOption {
                label: v.clone(),
                version: v,
                stable: true,
            });
        }
    }

    Ok(out)
}

fn extract_xml_tag_values(xml: &str, tag: &str) -> Vec<String> {
    let open = format!("<{}>", tag);
    let close = format!("</{}>", tag);
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find(&open) {
        let after_open = &rest[start + open.len()..];
        if let Some(end) = after_open.find(&close) {
            out.push(after_open[..end].trim().to_string());
            rest = &after_open[end + close.len()..];
        } else {
            break;
        }
    }
    out
}

/// Installs the selected mod loader into `storage` and returns the resolved version ID inside `versions/<id>/<id>.json`.
pub async fn ensure_loader_installed<FL>(
    client: &Client,
    storage: &Storage,
    loader: LoaderType,
    mc_version: &str,
    loader_version: Option<&str>,
    java_console_exe: Option<&Path>,
    on_log: FL,
) -> Result<String>
where
    FL: Fn(String) + Send + Sync + 'static,
{
    match loader {
        LoaderType::Vanilla => {
            mojang::ensure_vanilla_version_json(client, storage, mc_version).await?;
            Ok(mc_version.to_string())
        }
        LoaderType::Fabric => {
            let lv = match loader_version {
                Some(v) if !v.is_empty() => v.to_string(),
                _ => {
                    let list = fetch_fabric_versions(client, mc_version).await?;
                    list.into_iter()
                        .next()
                        .ok_or_else(|| anyhow!("No Fabric loader found for MC {}", mc_version))?
                        .version
                }
            };
            install_fabric(client, storage, mc_version, &lv, &on_log).await
        }
        LoaderType::NeoForge => {
            let lv = match loader_version {
                Some(v) if !v.is_empty() => v.to_string(),
                _ => {
                    let list = fetch_neoforge_versions(client, mc_version).await?;
                    list.into_iter()
                        .next()
                        .ok_or_else(|| anyhow!("No NeoForge version found for MC {}", mc_version))?
                        .version
                }
            };
            let java = java_console_exe
                .ok_or_else(|| anyhow!("Java runtime is required to run the NeoForge installer"))?;
            install_neoforge(client, storage, java, mc_version, &lv, &on_log).await
        }
        LoaderType::Forge => {
            let lv = match loader_version {
                Some(v) if !v.is_empty() => v.to_string(),
                _ => {
                    let list = fetch_forge_versions(client, mc_version).await?;
                    list.into_iter()
                        .next()
                        .ok_or_else(|| anyhow!("No Forge version found for MC {}", mc_version))?
                        .version
                }
            };
            let java = java_console_exe
                .ok_or_else(|| anyhow!("Java runtime is required to run the Forge installer"))?;
            install_forge(client, storage, java, mc_version, &lv, &on_log).await
        }
    }
}

async fn install_fabric<FL>(
    client: &Client,
    storage: &Storage,
    mc_version: &str,
    loader_version: &str,
    on_log: &FL,
) -> Result<String>
where
    FL: Fn(String),
{
    mojang::ensure_vanilla_version_json(client, storage, mc_version).await?;
    let version_id = format!("fabric-loader-{}-{}", loader_version, mc_version);
    let json_path = storage
        .versions_dir()
        .join(&version_id)
        .join(format!("{}.json", version_id));

    if json_path.is_file() {
        return Ok(version_id);
    }

    on_log(format!(
        "Downloading Fabric profile for Minecraft {} (loader {})...",
        mc_version, loader_version
    ));

    let url = format!(
        "https://meta.fabricmc.net/v2/versions/loader/{}/{}/profile/json",
        urlencoding::encode(mc_version),
        urlencoding::encode(loader_version)
    );
    let resp_text = client
        .get(&url)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;

    let val: serde_json::Value = serde_json::from_str(&resp_text)?;
    let actual_id = val
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or(&version_id)
        .to_string();

    let actual_dir = storage.versions_dir().join(&actual_id);
    fs::create_dir_all(&actual_dir)?;
    fs::write(actual_dir.join(format!("{}.json", actual_id)), resp_text)?;

    on_log(format!("Fabric profile '{}' installed.", actual_id));
    Ok(actual_id)
}

async fn install_neoforge<FL>(
    client: &Client,
    storage: &Storage,
    java_exe: &Path,
    mc_version: &str,
    neoforge_version: &str,
    on_log: &FL,
) -> Result<String>
where
    FL: Fn(String),
{
    mojang::ensure_vanilla_version_json(client, storage, mc_version).await?;
    let expected_id = format!("neoforge-{}", neoforge_version);
    let expected_json = storage
        .versions_dir()
        .join(&expected_id)
        .join(format!("{}.json", expected_id));
    if expected_json.is_file() {
        return Ok(expected_id);
    }

    storage.ensure_launcher_profiles_stub()?;
    let installer_jar = storage
        .cache_dir()
        .join(format!("neoforge-{}-installer.jar", neoforge_version));
    let url = format!(
        "https://maven.neoforged.net/releases/net/neoforged/neoforge/{}/neoforge-{}-installer.jar",
        neoforge_version, neoforge_version
    );

    on_log(format!("Downloading NeoForge {} installer...", neoforge_version));
    download_file(client, &url, &installer_jar, HashCheck::None).await?;

    on_log(format!(
        "Running NeoForge {} installer (this may take 20-60s on first run)...",
        neoforge_version
    ));
    run_loader_installer_jar(java_exe, &installer_jar, &storage.root, on_log).await?;

    if expected_json.is_file() {
        return Ok(expected_id);
    }

    find_installed_version_dir(storage, &["neoforge", neoforge_version])
        .ok_or_else(|| anyhow!("NeoForge installer finished but version JSON was not found"))
}

async fn install_forge<FL>(
    client: &Client,
    storage: &Storage,
    java_exe: &Path,
    mc_version: &str,
    forge_version: &str,
    on_log: &FL,
) -> Result<String>
where
    FL: Fn(String),
{
    mojang::ensure_vanilla_version_json(client, storage, mc_version).await?;

    let expected_id = format!("{}-forge-{}", mc_version, forge_version);
    let expected_json = storage
        .versions_dir()
        .join(&expected_id)
        .join(format!("{}.json", expected_id));
    if expected_json.is_file() {
        return Ok(expected_id);
    }

    storage.ensure_launcher_profiles_stub()?;
    let full = format!("{}-{}", mc_version, forge_version);
    let installer_jar = storage
        .cache_dir()
        .join(format!("forge-{}-installer.jar", full));
    let url = format!(
        "https://maven.minecraftforge.net/net/minecraftforge/forge/{}/forge-{}-installer.jar",
        full, full
    );

    on_log(format!("Downloading Forge {} installer...", full));
    download_file(client, &url, &installer_jar, HashCheck::None).await?;

    on_log(format!(
        "Running Forge {} installer (this may take 20-60s on first run)...",
        full
    ));
    run_loader_installer_jar(java_exe, &installer_jar, &storage.root, on_log).await?;

    if expected_json.is_file() {
        return Ok(expected_id);
    }

    find_installed_version_dir(storage, &[mc_version, "forge", forge_version])
        .ok_or_else(|| anyhow!("Forge installer finished but version JSON was not found"))
}

async fn run_loader_installer_jar<FL>(
    java_exe: &Path,
    installer_jar: &Path,
    target_root: &Path,
    on_log: &FL,
) -> Result<()>
where
    FL: Fn(String),
{
    let mut cmd = Command::new(java_exe);
    cmd.arg("-jar")
        .arg(installer_jar)
        .arg("--installClient")
        .arg(target_root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .with_context(|| format!("Failed to start Java installer at {}", java_exe.display()))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    if let Some(out) = stdout {
        let mut reader = BufReader::new(out).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            if !line.trim().is_empty() {
                on_log(format!("[Installer] {}", line));
            }
        }
    }
    if let Some(err) = stderr {
        let mut reader = BufReader::new(err).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            if !line.trim().is_empty() {
                on_log(format!("[Installer ERR] {}", line));
            }
        }
    }

    let status = child.wait().await?;
    if !status.success() {
        return Err(anyhow!(
            "Mod loader installer exited with status {}",
            status
        ));
    }
    Ok(())
}

fn find_installed_version_dir(storage: &Storage, needles: &[&str]) -> Option<String> {
    let rd = fs::read_dir(storage.versions_dir()).ok()?;
    for entry in rd.filter_map(|e| e.ok()) {
        if !entry.path().is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let lower = name.to_ascii_lowercase();
        if needles.iter().all(|n| lower.contains(&n.to_ascii_lowercase()))
            && entry.path().join(format!("{}.json", name)).is_file()
        {
            return Some(name);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_neoforge_prefix_mapping() {
        assert_eq!(neoforge_prefix_for_mc("1.21.1").as_deref(), Some("21.1."));
        assert_eq!(neoforge_prefix_for_mc("1.21").as_deref(), Some("21.0."));
        assert_eq!(neoforge_prefix_for_mc("1.20.4").as_deref(), Some("20.4."));
    }

    #[test]
    fn test_extract_xml_tag_values() {
        let xml = "<versions><version>1.21.1-52.0.1</version><version>1.20.1-47.3.0</version></versions>";
        assert_eq!(
            extract_xml_tag_values(xml, "version"),
            vec!["1.21.1-52.0.1", "1.20.1-47.3.0"]
        );
    }
}
