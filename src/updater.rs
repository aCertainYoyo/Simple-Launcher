#[cfg(target_os = "windows")]
use crate::api::{download_file, HashCheck};
use anyhow::{anyhow, Context, Result};
use reqwest::Client;
use serde::Deserialize;
#[cfg(target_os = "windows")]
use sha2::Digest as _;
#[cfg(target_os = "windows")]
use std::fs;
#[cfg(target_os = "windows")]
use std::path::PathBuf;
#[cfg(target_os = "windows")]
use std::process::Command;

pub const DEFAULT_GITHUB_REPO: &str = "aCertainYoyo/Simple-Launcher";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub tag_name: String,
    pub title: String,
    pub notes: String,
    pub html_url: String,
    pub download_url: String,
    pub asset_name: String,
    pub is_setup_installer: bool,
    pub sha256_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

/// Parses a semver-like string (`v1.2.3`, `1.2.3-beta`) into `(major, minor, patch)`.
pub fn parse_semver(s: &str) -> Option<(u64, u64, u64)> {
    let clean = s.trim().trim_start_matches(['v', 'V']);
    let core = clean.split('-').next().unwrap_or(clean);
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

/// Checks GitHub Releases (`GET /repos/<owner>/<repo>/releases/latest`) for a newer version.
/// Returns `Ok(None)` if already up-to-date or if the repository has no releases published yet.
pub async fn check_for_update(client: &Client, repo: &str) -> Result<Option<UpdateInfo>> {
    let slug = repo.trim().trim_matches('/');
    if slug.is_empty() || !slug.contains('/') {
        return Ok(None);
    }

    let url = format!("https://api.github.com/repos/{}/releases/latest", slug);
    let resp = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .context("Failed to contact GitHub Releases API")?;

    // 404 simply means no releases have been published yet
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(anyhow!("GitHub Releases API returned HTTP {}", resp.status()));
    }

    let release: GitHubRelease = resp.json().await?;
    if release.draft || release.prerelease {
        return Ok(None);
    }

    if !is_newer_version(APP_VERSION, &release.tag_name) {
        return Ok(None);
    }

    // Select the right release asset for the current OS + CPU architecture
    let (chosen, is_setup) = select_platform_asset(&release.assets).ok_or_else(|| {
        anyhow!("No compatible download asset found in release {}", release.tag_name)
    })?;

    let sha256_name = format!("{}.sha256", chosen.name.to_ascii_lowercase());
    let sha256_url = release
        .assets
        .iter()
        .find(|a| a.name.to_ascii_lowercase() == sha256_name)
        .map(|a| a.browser_download_url.clone());

    let clean_ver = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();

    Ok(Some(UpdateInfo {
        version: clean_ver,
        tag_name: release.tag_name,
        title: if release.name.is_empty() {
            "New Update".to_string()
        } else {
            release.name
        },
        notes: release.body,
        html_url: release.html_url,
        download_url: chosen.browser_download_url.clone(),
        asset_name: chosen.name.clone(),
        is_setup_installer: is_setup,
        sha256_url,
    }))
}

/// Downloads the release asset (with optional SHA-256 verification) and launches the atomic self-updater
/// on Windows, or opens the release download directly on macOS/Linux.
pub async fn download_and_stage_update<F>(
    client: &Client,
    update: &UpdateInfo,
    on_progress: F,
) -> Result<()>
where
    F: Fn(&str, f32),
{
    #[cfg(not(target_os = "windows"))]
    {
        let _ = client;
        on_progress(&format!("Opening {} download...", update.asset_name), 0.9);
        open::that(&update.download_url)
            .or_else(|_| open::that(&update.html_url))
            .context("Failed opening update download")?;
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        let expected_sha256 = if let Some(ref sum_url) = update.sha256_url {
            on_progress("Fetching release checksum...", 0.08);
            let text = client
                .get(sum_url)
                .send()
                .await?
                .error_for_status()?
                .text()
                .await?;
            text.split_whitespace().next().map(String::from)
        } else {
            None
        };

        if update.is_setup_installer {
            let dest = std::env::temp_dir().join(&update.asset_name);
            on_progress(&format!("Downloading {}...", update.asset_name), 0.25);
            download_file(client, &update.download_url, &dest, HashCheck::None).await?;
            if let Some(ref exp) = expected_sha256 {
                verify_sha256(&dest, exp)?;
            }
            on_progress("Launching installer...", 0.95);
            Command::new(&dest)
                .args(["--silent", "--launch"])
                .spawn()
                .context("Failed to launch update installer")?;
            return Ok(());
        }

        // In-place binary replacement
        let current_exe = std::env::current_exe().context("Could not determine current exe path")?;
        let exe_dir = current_exe
            .parent()
            .ok_or_else(|| anyhow!("Invalid executable directory"))?;
        let staged_exe = exe_dir.join("SimpleLauncher.exe.new");

        on_progress(&format!("Downloading {}...", update.asset_name), 0.25);
        download_file(client, &update.download_url, &staged_exe, HashCheck::None).await?;

        if let Some(ref exp) = expected_sha256 {
            on_progress("Verifying SHA-256 checksum...", 0.85);
            verify_sha256(&staged_exe, exp)?;
        }

        on_progress("Applying update and restarting...", 0.95);
        spawn_windows_self_replace(&current_exe, &staged_exe, &update.version)?;
        Ok(())
    }
}

fn select_platform_asset(assets: &[GitHubAsset]) -> Option<(&GitHubAsset, bool)> {
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        let portable = assets.iter().find(|a| {
            let l = a.name.to_ascii_lowercase();
            l.ends_with(".exe") && l.contains("arm64") && !l.contains("setup") && !l.contains("installer")
        });
        let setup = assets.iter().find(|a| {
            let l = a.name.to_ascii_lowercase();
            l.ends_with(".exe") && l.contains("arm64") && (l.contains("setup") || l.contains("installer"))
        });
        return match (portable, setup) {
            (Some(a), _) => Some((a, false)),
            (None, Some(a)) => Some((a, true)),
            (None, None) => None,
        };
    }

    #[cfg(all(target_os = "windows", not(target_arch = "aarch64")))]
    {
        let portable = assets.iter().find(|a| {
            let l = a.name.to_ascii_lowercase();
            l == "simplelauncher.exe"
                || (l.ends_with(".exe")
                    && !l.contains("arm64")
                    && !l.contains("setup")
                    && !l.contains("installer"))
        });
        let setup = assets.iter().find(|a| {
            let l = a.name.to_ascii_lowercase();
            l.ends_with(".exe")
                && !l.contains("arm64")
                && (l.contains("setup") || l.contains("installer"))
        });
        return match (portable, setup) {
            (Some(a), _) => Some((a, false)),
            (None, Some(a)) => Some((a, true)),
            (None, None) => None,
        };
    }

    #[cfg(target_os = "macos")]
    {
        return assets
            .iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with(".dmg"))
            .map(|a| (a, false));
    }

    #[cfg(target_os = "linux")]
    {
        return assets
            .iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with(".appimage"))
            .or_else(|| assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".deb")))
            .or_else(|| assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".rpm")))
            .map(|a| (a, false));
    }
}

#[cfg(target_os = "windows")]
fn verify_sha256(path: &PathBuf, expected: &str) -> Result<()> {
    let bytes = fs::read(path)?;
    let mut hasher = sha2::Sha256::new();
    hasher.update(&bytes);
    let got = hex::encode(hasher.finalize());
    if !got.eq_ignore_ascii_case(expected.trim()) {
        let _ = fs::remove_file(path);
        return Err(anyhow!(
            "Update SHA-256 verification failed (expected {}, got {})",
            expected,
            got
        ));
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn spawn_windows_self_replace(
    current_exe: &PathBuf,
    staged_exe: &PathBuf,
    new_version: &str,
) -> Result<()> {
    let pid = std::process::id();
    let script_path = std::env::temp_dir().join(format!("simple-launcher-update-{}.cmd", pid));

    let cur_str = current_exe.to_string_lossy();
    let new_str = staged_exe.to_string_lossy();

    // Wait for running PID to exit, replace exe, update Windows Uninstall DisplayVersion if present, relaunch, self-delete.
    let script = format!(
        "@echo off\r\n\
         setlocal\r\n\
         :wait\r\n\
         tasklist /FI \"PID eq {pid}\" 2>NUL | find /I \"{pid}\" >NUL\r\n\
         if \"%ERRORLEVEL%\"==\"0\" (\r\n\
           ping 127.0.0.1 -n 2 >NUL\r\n\
           goto wait\r\n\
         )\r\n\
         move /Y \"{new_str}\" \"{cur_str}\" >NUL\r\n\
         reg query \"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\SimpleLauncher\" >NUL 2>&1\r\n\
         if \"%ERRORLEVEL%\"==\"0\" (\r\n\
           reg add \"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\SimpleLauncher\" /v DisplayVersion /t REG_SZ /d \"{new_version}\" /f >NUL 2>&1\r\n\
         )\r\n\
         start \"\" \"{cur_str}\"\r\n\
         del \"%~f0\" >NUL 2>&1\r\n"
    );

    fs::write(&script_path, script)?;

    let mut cmd = Command::new("cmd.exe");
    cmd.args(["/C", &script_path.to_string_lossy()]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn().context("Failed to start updater helper")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_semver_comparison() {
        assert!(is_newer_version("1.0.0", "v1.0.1"));
        assert!(is_newer_version("1.0.0", "1.1.0"));
        assert!(is_newer_version("1.2.9", "v2.0.0"));
        assert!(!is_newer_version("1.0.0", "v1.0.0"));
        assert!(!is_newer_version("1.2.0", "v1.1.9"));
    }
}
