use crate::api::{download_file, HashCheck};
use crate::models::{Instance, LoaderType};
use crate::storage::Storage;
use anyhow::{anyhow, Context, Result};
use futures_util::stream::{self, StreamExt};
use reqwest::Client;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

const CURSEFORGE_API_BASE: &str = "https://api.curseforge.com/v1";

#[derive(Debug, Clone)]
pub struct CurseForgeMissingMod {
    pub project_id: u64,
    pub file_id: u64,
    pub display_name: Option<String>,
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct CurseForgeImportReport {
    pub instance: Instance,
    pub downloaded_mods: usize,
    pub extracted_overrides: usize,
    pub missing_mods: Vec<CurseForgeMissingMod>,
    pub modlist_html_path: Option<PathBuf>,
}

#[derive(Debug, Deserialize)]
struct CfPackManifest {
    name: String,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    author: Option<String>,
    minecraft: CfPackMinecraft,
    #[serde(default)]
    files: Vec<CfPackFileRef>,
    #[serde(default = "default_overrides")]
    overrides: String,
}

fn default_overrides() -> String {
    "overrides".to_string()
}

#[derive(Debug, Deserialize)]
struct CfPackMinecraft {
    version: String,
    #[serde(rename = "modLoaders", default)]
    mod_loaders: Vec<CfPackLoader>,
}

#[derive(Debug, Deserialize)]
struct CfPackLoader {
    id: String,
    #[serde(default)]
    primary: bool,
}

#[derive(Debug, Deserialize)]
struct CfPackFileRef {
    #[serde(rename = "projectID")]
    project_id: u64,
    #[serde(rename = "fileID")]
    file_id: u64,
    #[serde(default = "default_true")]
    required: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
struct CfFilesEnvelope {
    data: Vec<CfResolvedFile>,
}

#[derive(Debug, Deserialize)]
struct CfResolvedFile {
    id: u64,
    #[serde(rename = "fileName")]
    file_name: String,
    #[serde(rename = "downloadUrl", default)]
    download_url: Option<String>,
    #[serde(default)]
    hashes: Vec<CfHash>,
}

#[derive(Debug, Deserialize)]
struct CfHash {
    value: String,
    algo: u8,
}

/// Parses a CurseForge modpack loader ID string like `"forge-47.3.0"`, `"fabric-0.16.9"`, or `"neoforge-21.1.72"`.
pub fn parse_cf_loader_id(id: &str) -> (LoaderType, Option<String>) {
    let lower = id.to_ascii_lowercase();
    if let Some(ver) = lower.strip_prefix("fabric-") {
        (LoaderType::Fabric, Some(ver.to_string()))
    } else if let Some(ver) = lower.strip_prefix("neoforge-") {
        (LoaderType::NeoForge, Some(ver.to_string()))
    } else if let Some(ver) = lower.strip_prefix("forge-") {
        (LoaderType::Forge, Some(ver.to_string()))
    } else {
        (LoaderType::Vanilla, None)
    }
}

/// Detects whether a local archive is a Modrinth `.mrpack` or a CurseForge `.zip`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalPackKind {
    ModrinthMrpack,
    CurseForgeZip,
}

pub fn detect_local_pack_kind(path: &Path) -> Result<LocalPackKind> {
    let f = fs::File::open(path).with_context(|| format!("Could not open {}", path.display()))?;
    let mut archive = zip::ZipArchive::new(f).context("Selected file is not a valid ZIP archive")?;
    if archive.by_name("modrinth.index.json").is_ok() {
        return Ok(LocalPackKind::ModrinthMrpack);
    }
    if archive.by_name("manifest.json").is_ok() {
        return Ok(LocalPackKind::CurseForgeZip);
    }
    Err(anyhow!(
        "Archive is neither a Modrinth modpack (missing modrinth.index.json) nor a CurseForge modpack (missing manifest.json)."
    ))
}

/// Imports a local CurseForge `.zip` modpack into a new configured `Instance`.
/// - Parses `manifest.json` for Minecraft version, Fabric/Forge/NeoForge loader, name, and author.
/// - Extracts all `overrides/` files safely (configs, scripts, resourcepacks, shaders, bundled mods).
/// - Automatically imports `icon.png` / `logo.png` from the zip root if present.
/// - Copies `modlist.html` (or generates a clickable HTML modlist) if external CurseForge mods are referenced.
/// - If `curseforge_api_key` is provided in Settings, downloads external mods automatically via CurseForge's API.
pub async fn import_curseforge_zip<F>(
    client: &Client,
    storage: &Storage,
    zip_path: &Path,
    curseforge_api_key: &str,
    concurrency: usize,
    on_progress: Arc<F>,
) -> Result<CurseForgeImportReport>
where
    F: Fn(&str, f32) + Send + Sync + 'static,
{
    on_progress("Reading manifest.json...", 0.08);

    let (manifest, modlist_html_raw, bundled_icon_bytes) = {
        let f = fs::File::open(zip_path)?;
        let mut archive = zip::ZipArchive::new(f)?;

        let manifest: CfPackManifest = {
            let mut entry = archive
                .by_name("manifest.json")
                .context("CurseForge zip is missing manifest.json")?;
            let mut s = String::new();
            entry.read_to_string(&mut s)?;
            serde_json::from_str(&s).context("Invalid manifest.json in CurseForge zip")?
        };

        let modlist_html = archive.by_name("modlist.html").ok().and_then(|mut e| {
            let mut s = String::new();
            e.read_to_string(&mut s).ok().map(|_| s)
        });

        let icon_bytes = ["icon.png", "logo.png", "pack.png"].iter().find_map(|cand| {
            archive.by_name(cand).ok().and_then(|mut e| {
                let mut buf = Vec::new();
                e.read_to_end(&mut buf).ok().map(|_| buf)
            })
        });

        (manifest, modlist_html, icon_bytes)
    };

    let primary_loader = manifest
        .minecraft
        .mod_loaders
        .iter()
        .find(|l| l.primary)
        .or_else(|| manifest.minecraft.mod_loaders.first());
    let (loader, loader_version) = primary_loader
        .map(|l| parse_cf_loader_id(&l.id))
        .unwrap_or((LoaderType::Vanilla, None));

    let mut instance = Instance::new(
        manifest.name.clone(),
        manifest.minecraft.version.clone(),
        loader,
        loader_version,
        2,
    );
    let mut note_parts = Vec::new();
    if let Some(ref v) = manifest.version {
        if !v.trim().is_empty() {
            note_parts.push(format!("v{}", v.trim()));
        }
    }
    if let Some(ref a) = manifest.author {
        if !a.trim().is_empty() {
            note_parts.push(format!("by {}", a.trim()));
        }
    }
    if !note_parts.is_empty() {
        instance.notes = note_parts.join(" · ");
    }

    let inst_dir = storage.ensure_instance_dirs(&instance.id)?;
    let mods_dir = inst_dir.join("mods");

    // Save bundled icon if present inside the zip
    if let Some(bytes) = bundled_icon_bytes {
        if let Ok(icon_rel) = storage.save_instance_icon_bytes(&instance.id, &bytes) {
            instance.custom_icon = Some(icon_rel);
        }
    }

    // Extract overrides directory safely (preventing path traversal)
    on_progress("Extracting overrides...", 0.25);
    let overrides_prefix = format!("{}/", manifest.overrides.trim_matches('/'));
    let mut extracted_overrides = 0usize;
    {
        let f = fs::File::open(zip_path)?;
        let mut archive = zip::ZipArchive::new(f)?;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().to_string();
            if let Some(rel_str) = name.strip_prefix(&overrides_prefix) {
                if rel_str.is_empty() {
                    continue;
                }
                if let Some(clean_rel) = sanitize_relative_path(rel_str) {
                    let out_path = inst_dir.join(clean_rel);
                    if let Some(parent) = out_path.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    let mut out_file = fs::File::create(&out_path)?;
                    std::io::copy(&mut entry, &mut out_file)?;
                    extracted_overrides += 1;
                }
            }
        }
    }

    // Save modlist.html into instance folder if bundled
    let mut modlist_html_path = None;
    let parsed_modlist_links = modlist_html_raw
        .as_deref()
        .map(parse_modlist_html_entries)
        .unwrap_or_default();

    if let Some(ref html) = modlist_html_raw {
        let p = inst_dir.join("modlist.html");
        if fs::write(&p, html).is_ok() {
            modlist_html_path = Some(p);
        }
    }

    let required_files: Vec<&CfPackFileRef> =
        manifest.files.iter().filter(|f| f.required).collect();
    let mut downloaded_mods = 0usize;
    let mut missing_mods: Vec<CurseForgeMissingMod> = Vec::new();

    if !required_files.is_empty() {
        let api_key = curseforge_api_key.trim();
        let mut resolved_map: HashMap<u64, CfResolvedFile> = HashMap::new();

        if !api_key.is_empty() {
            on_progress(
                &format!("Resolving {} CurseForge mod files...", required_files.len()),
                0.45,
            );
            let file_ids: Vec<u64> = required_files.iter().map(|f| f.file_id).collect();
            for chunk in file_ids.chunks(100) {
                let payload = serde_json::json!({ "fileIds": chunk });
                if let Ok(resp) = client
                    .post(format!("{}/mods/files", CURSEFORGE_API_BASE))
                    .header("x-api-key", api_key)
                    .header("Accept", "application/json")
                    .json(&payload)
                    .send()
                    .await
                {
                    if resp.status().is_success() {
                        if let Ok(env) = resp.json::<CfFilesEnvelope>().await {
                            for cf in env.data {
                                resolved_map.insert(cf.id, cf);
                            }
                        }
                    }
                }
            }
        }

        let mut downloadable = Vec::new();
        for (idx, fref) in required_files.iter().enumerate() {
            if let Some(cf) = resolved_map.remove(&fref.file_id) {
                if let Some(url) = cf.download_url {
                    let sha1 = cf
                        .hashes
                        .into_iter()
                        .find(|h| h.algo == 1)
                        .map(|h| h.value);
                    downloadable.push((url, mods_dir.join(&cf.file_name), sha1));
                    continue;
                }
            }
            let (name_opt, url) = parsed_modlist_links
                .get(idx)
                .map(|(n, u)| (Some(n.clone()), u.clone()))
                .unwrap_or_else(|| {
                    (
                        None,
                        format!(
                            "https://www.curseforge.com/projects/{}/files/{}",
                            fref.project_id, fref.file_id
                        ),
                    )
                });
            missing_mods.push(CurseForgeMissingMod {
                project_id: fref.project_id,
                file_id: fref.file_id,
                display_name: name_opt,
                url,
            });
        }

        if !downloadable.is_empty() {
            let total = downloadable.len();
            let done = Arc::new(AtomicUsize::new(0));
            let client_ref = client.clone();
            let prog_ref = on_progress.clone();
            let results: Vec<Result<()>> = stream::iter(downloadable)
                .map(move |(url, dest, sha1)| {
                    let client = client_ref.clone();
                    let done = done.clone();
                    let prog = prog_ref.clone();
                    async move {
                        let check = sha1
                            .as_deref()
                            .map(HashCheck::Sha1)
                            .unwrap_or(HashCheck::None);
                        download_file(&client, &url, &dest, check).await?;
                        let c = done.fetch_add(1, Ordering::Relaxed) + 1;
                        prog(
                            &format!("Downloading mods ({}/{})", c, total),
                            0.50 + 0.45 * (c as f32 / total as f32),
                        );
                        Ok(())
                    }
                })
                .buffer_unordered(concurrency.clamp(4, 16))
                .collect()
                .await;

            for r in results {
                if r.is_ok() {
                    downloaded_mods += 1;
                }
            }
        }

        // If no bundled modlist.html existed and mods still need manual download, generate a clean clickable list
        if modlist_html_path.is_none() && !missing_mods.is_empty() {
            let mut html = String::from(
                "<!doctype html><html><head><meta charset='utf-8'><title>Modlist</title></head><body><h2>CurseForge Mods to Download</h2><p>Drop downloaded .jar files into this instance's <code>mods/</code> folder:</p><ul>",
            );
            for m in &missing_mods {
                let label = m
                    .display_name
                    .clone()
                    .unwrap_or_else(|| format!("Project {} (File {})", m.project_id, m.file_id));
                html.push_str(&format!(
                    "<li><a href=\"{}\" target=\"_blank\">{}</a></li>",
                    m.url, label
                ));
            }
            html.push_str("</ul></body></html>");
            let p = inst_dir.join("curseforge-modlist.html");
            if fs::write(&p, html).is_ok() {
                modlist_html_path = Some(p);
            }
        }
    }

    on_progress("CurseForge zip imported!", 1.0);
    Ok(CurseForgeImportReport {
        instance,
        downloaded_mods,
        extracted_overrides,
        missing_mods,
        modlist_html_path,
    })
}

fn sanitize_relative_path(p: &str) -> Option<PathBuf> {
    let mut clean = PathBuf::new();
    for comp in Path::new(p).components() {
        match comp {
            std::path::Component::Normal(c) => clean.push(c),
            std::path::Component::CurDir => {}
            _ => return None,
        }
    }
    (!clean.as_os_str().is_empty()).then_some(clean)
}

/// Parses `<a href="...">Mod Name</a>` entries from CurseForge's `modlist.html`.
pub fn parse_modlist_html_entries(html: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(a_idx) = rest.find("<a ") {
        rest = &rest[a_idx..];
        let Some(href_pos) = rest.find("href=\"") else {
            break;
        };
        let after_href = &rest[href_pos + 6..];
        let Some(href_end) = after_href.find('"') else {
            break;
        };
        let url = after_href[..href_end].to_string();
        let Some(gt) = after_href[href_end..].find('>') else {
            break;
        };
        let text_start = &after_href[href_end + gt + 1..];
        let Some(close) = text_start.find("</a>") else {
            break;
        };
        let name = text_start[..close].trim().to_string();
        if !url.is_empty() && !name.is_empty() {
            out.push((name, url));
        }
        rest = &text_start[close + 4..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn test_parse_cf_loader_id() {
        assert_eq!(
            parse_cf_loader_id("forge-47.3.0"),
            (LoaderType::Forge, Some("47.3.0".into()))
        );
        assert_eq!(
            parse_cf_loader_id("fabric-0.16.9"),
            (LoaderType::Fabric, Some("0.16.9".into()))
        );
        assert_eq!(
            parse_cf_loader_id("neoforge-21.1.72"),
            (LoaderType::NeoForge, Some("21.1.72".into()))
        );
    }

    #[test]
    fn test_parse_modlist_html() {
        let html = r#"<ul><li><a href="https://www.curseforge.com/projects/238222">JEI (by mezz)</a></li><li><a href="https://www.curseforge.com/projects/328085">Create</a></li></ul>"#;
        let entries = parse_modlist_html_entries(html);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].0, "JEI (by mezz)");
        assert_eq!(entries[1].1, "https://www.curseforge.com/projects/328085");
    }

    #[tokio::test]
    async fn test_import_local_curseforge_zip_end_to_end() {
        let tmp_dir = std::env::temp_dir().join(format!("sl_cf_test_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&tmp_dir).unwrap();
        let storage = Storage::with_root(tmp_dir.join("data")).unwrap();
        let zip_path = tmp_dir.join("sample-pack.zip");

        // Create a real CurseForge modpack zip with manifest.json, overrides/config/test.cfg,
        // overrides/mods/bundled.jar, modlist.html, and icon.png
        {
            let file = fs::File::create(&zip_path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();

            let manifest = serde_json::json!({
                "name": "Test CurseForge Pack",
                "version": "1.2",
                "author": "Tester",
                "minecraft": {
                    "version": "1.21.1",
                    "modLoaders": [{ "id": "neoforge-21.1.72", "primary": true }]
                },
                "overrides": "overrides",
                "files": [
                    { "projectID": 238222, "fileID": 5555555, "required": true }
                ]
            });
            zip.start_file("manifest.json", opts).unwrap();
            zip.write_all(manifest.to_string().as_bytes()).unwrap();

            zip.start_file("modlist.html", opts).unwrap();
            zip.write_all(b"<ul><li><a href=\"https://www.curseforge.com/projects/238222\">JEI</a></li></ul>")
                .unwrap();

            zip.start_file("overrides/config/demo.txt", opts).unwrap();
            zip.write_all(b"hello=true").unwrap();

            zip.start_file("overrides/mods/bundled-mod.jar", opts).unwrap();
            zip.write_all(b"PK\x03\x04dummy").unwrap();

            // Write a valid tiny 2x2 PNG as bundled icon.png
            let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([46, 160, 67, 255]));
            let mut png_bytes = std::io::Cursor::new(Vec::new());
            img.write_to(&mut png_bytes, image::ImageFormat::Png).unwrap();
            zip.start_file("icon.png", opts).unwrap();
            zip.write_all(png_bytes.get_ref()).unwrap();

            zip.finish().unwrap();
        }

        assert_eq!(
            detect_local_pack_kind(&zip_path).unwrap(),
            LocalPackKind::CurseForgeZip
        );

        let client = crate::api::build_http_client().unwrap();
        let report = import_curseforge_zip(
            &client,
            &storage,
            &zip_path,
            "",
            4,
            Arc::new(|_: &str, _: f32| {}),
        )
        .await
        .unwrap();

        assert_eq!(report.instance.name, "Test CurseForge Pack");
        assert_eq!(report.instance.mc_version, "1.21.1");
        assert_eq!(report.instance.loader, LoaderType::NeoForge);
        assert_eq!(report.instance.loader_version.as_deref(), Some("21.1.72"));
        assert_eq!(report.extracted_overrides, 2);
        assert_eq!(report.missing_mods.len(), 1);
        assert_eq!(report.missing_mods[0].display_name.as_deref(), Some("JEI"));
        assert!(report.instance.custom_icon.is_some());

        let inst_dir = storage.instance_dir(&report.instance.id);
        assert!(inst_dir.join("config/demo.txt").is_file());
        assert!(inst_dir.join("mods/bundled-mod.jar").is_file());
        assert!(inst_dir.join("icon.png").is_file());
        assert!(inst_dir.join("modlist.html").is_file());

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
