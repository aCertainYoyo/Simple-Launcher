use crate::models::{Instance, LoaderType};
use crate::storage::Storage;
use anyhow::{Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha1::Digest as _;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const MODRINTH_HASH_LOOKUP_URL: &str = "https://api.modrinth.com/v2/version_files";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    ModrinthMrpack,
    CurseForgeZip,
}

impl ExportFormat {
    pub fn label(&self) -> &'static str {
        match self {
            ExportFormat::ModrinthMrpack => "Modrinth Modpack (.mrpack)",
            ExportFormat::CurseForgeZip => "CurseForge Modpack (.zip)",
        }
    }

    pub fn extension(&self) -> &'static str {
        match self {
            ExportFormat::ModrinthMrpack => "mrpack",
            ExportFormat::CurseForgeZip => "zip",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExportOptions {
    pub format: ExportFormat,
    pub pack_name: String,
    pub pack_version: String,
    pub author: String,
    pub summary: String,
    pub include_mods: bool,
    pub include_configs: bool,
    pub include_resourcepacks: bool,
    pub include_shaderpacks: bool,
    pub include_options_txt: bool,
    pub include_saves: bool,
}

impl ExportOptions {
    pub fn from_instance(inst: &Instance, author: String) -> Self {
        Self {
            format: ExportFormat::ModrinthMrpack,
            pack_name: inst.name.clone(),
            pack_version: "1.0.0".to_string(),
            author,
            summary: inst.notes.clone(),
            include_mods: true,
            include_configs: true,
            include_resourcepacks: true,
            include_shaderpacks: true,
            include_options_txt: false,
            include_saves: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExportSummary {
    pub output_path: PathBuf,
    pub format: ExportFormat,
    pub modrinth_referenced_count: usize,
    pub override_files_count: usize,
}

#[derive(Debug, Deserialize)]
struct ModrinthHashLookupVersion {
    #[serde(default)]
    files: Vec<ModrinthHashLookupFile>,
}

#[derive(Debug, Deserialize)]
struct ModrinthHashLookupFile {
    hashes: HashMap<String, String>,
    url: String,
    #[serde(default)]
    size: u64,
}

#[derive(Debug, Serialize)]
struct MrpackExportIndex {
    #[serde(rename = "formatVersion")]
    format_version: u32,
    game: String,
    #[serde(rename = "versionId")]
    version_id: String,
    name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    summary: String,
    files: Vec<MrpackExportFile>,
    dependencies: HashMap<String, String>,
}

#[derive(Debug, Serialize)]
struct MrpackExportFile {
    path: String,
    hashes: HashMap<String, String>,
    env: MrpackExportEnv,
    downloads: Vec<String>,
    #[serde(rename = "fileSize")]
    file_size: u64,
}

#[derive(Debug, Serialize)]
struct MrpackExportEnv {
    client: String,
    server: String,
}

#[derive(Debug, Serialize)]
struct CfExportManifest {
    minecraft: CfExportMinecraft,
    #[serde(rename = "manifestType")]
    manifest_type: String,
    #[serde(rename = "manifestVersion")]
    manifest_version: u32,
    name: String,
    version: String,
    author: String,
    files: Vec<serde_json::Value>,
    overrides: String,
}

#[derive(Debug, Serialize)]
struct CfExportMinecraft {
    version: String,
    #[serde(rename = "modLoaders")]
    mod_loaders: Vec<CfExportLoader>,
}

#[derive(Debug, Serialize)]
struct CfExportLoader {
    id: String,
    primary: bool,
}

/// Exports an `Instance` as either a Modrinth `.mrpack` (resolving Modrinth-hosted mods via SHA-512
/// bulk lookup and placing remaining files in `overrides/`) or a self-contained CurseForge `.zip`.
pub async fn export_instance_modpack<F>(
    client: &Client,
    storage: &Storage,
    instance: &Instance,
    opts: &ExportOptions,
    dest_path: &Path,
    on_progress: F,
) -> Result<ExportSummary>
where
    F: Fn(&str, f32),
{
    let inst_dir = storage.ensure_instance_dirs(&instance.id)?;
    match opts.format {
        ExportFormat::ModrinthMrpack => {
            export_to_mrpack(client, storage, instance, &inst_dir, opts, dest_path, on_progress)
                .await
        }
        ExportFormat::CurseForgeZip => {
            export_to_curseforge_zip(storage, instance, &inst_dir, opts, dest_path, on_progress)
        }
    }
}

async fn export_to_mrpack<F>(
    client: &Client,
    storage: &Storage,
    instance: &Instance,
    inst_dir: &Path,
    opts: &ExportOptions,
    dest_path: &Path,
    on_progress: F,
) -> Result<ExportSummary>
where
    F: Fn(&str, f32),
{
    on_progress("Scanning instance files...", 0.10);

    // 1. Collect candidate Modrinth-hosted files (enabled mods, resourcepacks, shaderpacks)
    let mut candidates: Vec<(String, PathBuf, String, String, u64)> = Vec::new(); // (rel, abs, sha1, sha512, size)
    let mut scan_dirs: Vec<&str> = Vec::new();
    if opts.include_mods {
        scan_dirs.push("mods");
    }
    if opts.include_resourcepacks {
        scan_dirs.push("resourcepacks");
    }
    if opts.include_shaderpacks {
        scan_dirs.push("shaderpacks");
    }

    for sub in &scan_dirs {
        let dir = inst_dir.join(sub);
        if let Ok(rd) = fs::read_dir(&dir) {
            for entry in rd.filter_map(|e| e.ok()) {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let fname = entry.file_name().to_string_lossy().to_string();
                if fname.to_ascii_lowercase().ends_with(".disabled") {
                    continue;
                }
                if let Ok(bytes) = fs::read(&p) {
                    let sha1 = hex::encode(sha1::Sha1::digest(&bytes));
                    let sha512 = hex::encode(sha2::Sha512::digest(&bytes));
                    let rel = format!("{}/{}", sub, fname);
                    candidates.push((rel, p, sha1, sha512, bytes.len() as u64));
                }
            }
        }
    }

    // 2. Bulk-query Modrinth SHA-512 hash lookup (gracefully falls back to overrides if offline)
    let mut matched_by_sha512: HashMap<String, ModrinthHashLookupVersion> = HashMap::new();
    if !candidates.is_empty() {
        on_progress("Matching files with Modrinth...", 0.30);
        let hashes: Vec<String> = candidates.iter().map(|c| c.3.clone()).collect();
        let payload = serde_json::json!({
            "hashes": hashes,
            "algorithm": "sha512"
        });
        if let Ok(resp) = client
            .post(MODRINTH_HASH_LOOKUP_URL)
            .json(&payload)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(map) = resp
                    .json::<HashMap<String, ModrinthHashLookupVersion>>()
                    .await
                {
                    matched_by_sha512 = map;
                }
            }
        }
    }

    let mut mrpack_files = Vec::new();
    let mut override_entries: Vec<(String, PathBuf)> = Vec::new();

    for (rel, abs, sha1, sha512, size) in candidates {
        if let Some(ver) = matched_by_sha512.get(&sha512) {
            if let Some(mf) = ver
                .files
                .iter()
                .find(|f| {
                    f.hashes
                        .get("sha512")
                        .map(|h| h.eq_ignore_ascii_case(&sha512))
                        .unwrap_or(false)
                })
                .or_else(|| ver.files.first())
            {
                let mut hashes = HashMap::new();
                hashes.insert("sha1".to_string(), sha1);
                hashes.insert("sha512".to_string(), sha512);
                mrpack_files.push(MrpackExportFile {
                    path: rel,
                    hashes,
                    env: MrpackExportEnv {
                        client: "required".to_string(),
                        server: "optional".to_string(),
                    },
                    downloads: vec![mf.url.clone()],
                    file_size: if mf.size > 0 { mf.size } else { size },
                });
                continue;
            }
        }
        override_entries.push((rel, abs));
    }

    // 3. Collect additional overrides (config/, datapacks/, options.txt, saves/)
    collect_extra_overrides(inst_dir, opts, &mut override_entries);

    // 4. Build dependencies map
    let mut dependencies = HashMap::new();
    dependencies.insert("minecraft".to_string(), instance.mc_version.clone());
    if let Some(ref lv) = instance.loader_version {
        if !lv.trim().is_empty() {
            match instance.loader {
                LoaderType::Fabric => {
                    dependencies.insert("fabric-loader".to_string(), lv.clone());
                }
                LoaderType::Forge => {
                    dependencies.insert("forge".to_string(), lv.clone());
                }
                LoaderType::NeoForge => {
                    dependencies.insert("neoforge".to_string(), lv.clone());
                }
                LoaderType::Vanilla => {}
            }
        }
    }

    let index = MrpackExportIndex {
        format_version: 1,
        game: "minecraft".to_string(),
        version_id: opts.pack_version.trim().to_string(),
        name: opts.pack_name.trim().to_string(),
        summary: opts.summary.trim().to_string(),
        files: mrpack_files,
        dependencies,
    };

    on_progress("Writing .mrpack archive...", 0.65);
    let out_file = fs::File::create(dest_path)
        .with_context(|| format!("Failed creating {}", dest_path.display()))?;
    let mut zip = zip::ZipWriter::new(out_file);
    let zip_opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);

    zip.start_file("modrinth.index.json", zip_opts)?;
    zip.write_all(serde_json::to_string_pretty(&index)?.as_bytes())?;

    // Include custom icon at root if set
    if let Some(ref icon_rel) = instance.custom_icon {
        let icon_p = storage.instance_custom_icon_path(&instance.id, icon_rel);
        if let Ok(bytes) = fs::read(&icon_p) {
            zip.start_file("icon.png", zip_opts)?;
            zip.write_all(&bytes)?;
        }
    }

    let total_ov = override_entries.len().max(1);
    for (idx, (rel, abs)) in override_entries.iter().enumerate() {
        let zip_path = format!("overrides/{}", rel);
        zip.start_file(&zip_path, zip_opts)?;
        let bytes = fs::read(abs)?;
        zip.write_all(&bytes)?;
        if idx % 10 == 0 {
            on_progress(
                &format!("Packing overrides ({}/{})...", idx + 1, override_entries.len()),
                0.68 + 0.30 * ((idx + 1) as f32 / total_ov as f32),
            );
        }
    }

    zip.finish()?;
    on_progress("Modrinth .mrpack exported!", 1.0);

    Ok(ExportSummary {
        output_path: dest_path.to_path_buf(),
        format: ExportFormat::ModrinthMrpack,
        modrinth_referenced_count: index.files.len(),
        override_files_count: override_entries.len(),
    })
}

fn export_to_curseforge_zip<F>(
    storage: &Storage,
    instance: &Instance,
    inst_dir: &Path,
    opts: &ExportOptions,
    dest_path: &Path,
    on_progress: F,
) -> Result<ExportSummary>
where
    F: Fn(&str, f32),
{
    on_progress("Preparing CurseForge manifest...", 0.15);

    let mut mod_loaders = Vec::new();
    if let Some(ref lv) = instance.loader_version {
        if !lv.trim().is_empty() {
            let prefix = match instance.loader {
                LoaderType::Fabric => Some("fabric"),
                LoaderType::Forge => Some("forge"),
                LoaderType::NeoForge => Some("neoforge"),
                LoaderType::Vanilla => None,
            };
            if let Some(p) = prefix {
                mod_loaders.push(CfExportLoader {
                    id: format!("{}-{}", p, lv),
                    primary: true,
                });
            }
        }
    }

    let manifest = CfExportManifest {
        minecraft: CfExportMinecraft {
            version: instance.mc_version.clone(),
            mod_loaders,
        },
        manifest_type: "minecraftModpack".to_string(),
        manifest_version: 1,
        name: opts.pack_name.trim().to_string(),
        version: opts.pack_version.trim().to_string(),
        author: if opts.author.trim().is_empty() {
            "Player".to_string()
        } else {
            opts.author.trim().to_string()
        },
        files: Vec::new(),
        overrides: "overrides".to_string(),
    };

    let mut override_entries: Vec<(String, PathBuf)> = Vec::new();
    let mut mod_names_for_html: Vec<String> = Vec::new();

    if opts.include_mods {
        let mods = storage.scan_instance_mods(&instance.id);
        for m in mods {
            if !m.enabled {
                continue;
            }
            let ver_str = m
                .version
                .as_deref()
                .map(|v| format!(" ({})", v))
                .unwrap_or_default();
            mod_names_for_html.push(format!("{}{}", m.display_name, ver_str));
            override_entries.push((format!("mods/{}", m.file_name), m.path));
        }
    }
    if opts.include_resourcepacks {
        collect_dir_files(inst_dir, "resourcepacks", &mut override_entries);
    }
    if opts.include_shaderpacks {
        collect_dir_files(inst_dir, "shaderpacks", &mut override_entries);
    }
    collect_extra_overrides(inst_dir, opts, &mut override_entries);

    on_progress("Writing CurseForge .zip archive...", 0.45);
    let out_file = fs::File::create(dest_path)
        .with_context(|| format!("Failed creating {}", dest_path.display()))?;
    let mut zip = zip::ZipWriter::new(out_file);
    let zip_opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);

    zip.start_file("manifest.json", zip_opts)?;
    zip.write_all(serde_json::to_string_pretty(&manifest)?.as_bytes())?;

    // modlist.html
    let mut modlist_html = String::from("<ul>\n");
    for name in &mod_names_for_html {
        modlist_html.push_str(&format!("  <li>{}</li>\n", name));
    }
    modlist_html.push_str("</ul>\n");
    zip.start_file("modlist.html", zip_opts)?;
    zip.write_all(modlist_html.as_bytes())?;

    // Custom icon at zip root if present
    if let Some(ref icon_rel) = instance.custom_icon {
        let icon_p = storage.instance_custom_icon_path(&instance.id, icon_rel);
        if let Ok(bytes) = fs::read(&icon_p) {
            zip.start_file("icon.png", zip_opts)?;
            zip.write_all(&bytes)?;
        }
    }

    let total_ov = override_entries.len().max(1);
    for (idx, (rel, abs)) in override_entries.iter().enumerate() {
        let zip_path = format!("overrides/{}", rel);
        zip.start_file(&zip_path, zip_opts)?;
        let bytes = fs::read(abs)?;
        zip.write_all(&bytes)?;
        if idx % 10 == 0 {
            on_progress(
                &format!("Packing files ({}/{})...", idx + 1, override_entries.len()),
                0.48 + 0.50 * ((idx + 1) as f32 / total_ov as f32),
            );
        }
    }

    zip.finish()?;
    on_progress("CurseForge .zip exported!", 1.0);

    Ok(ExportSummary {
        output_path: dest_path.to_path_buf(),
        format: ExportFormat::CurseForgeZip,
        modrinth_referenced_count: 0,
        override_files_count: override_entries.len(),
    })
}

fn collect_extra_overrides(
    inst_dir: &Path,
    opts: &ExportOptions,
    out: &mut Vec<(String, PathBuf)>,
) {
    if opts.include_configs {
        collect_dir_files(inst_dir, "config", out);
    }
    collect_dir_files(inst_dir, "datapacks", out);
    if opts.include_options_txt {
        let opt_p = inst_dir.join("options.txt");
        if opt_p.is_file() {
            out.push(("options.txt".to_string(), opt_p));
        }
    }
    if opts.include_saves {
        collect_dir_files(inst_dir, "saves", out);
    }
}

fn collect_dir_files(inst_dir: &Path, subdir: &str, out: &mut Vec<(String, PathBuf)>) {
    let base = inst_dir.join(subdir);
    if !base.is_dir() {
        return;
    }
    let mut stack = vec![base];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.filter_map(|e| e.ok()) {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.is_file() {
                if let Ok(rel) = p.strip_prefix(inst_dir) {
                    let rel_str = rel.to_string_lossy().replace('\\', "/");
                    if !rel_str.to_ascii_lowercase().ends_with(".disabled") {
                        out.push((rel_str, p));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::cf_import::{detect_local_pack_kind, LocalPackKind};

    #[tokio::test]
    async fn test_export_curseforge_zip_and_mrpack_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("sl_exp_test_{}", uuid::Uuid::new_v4()));
        let storage = Storage::with_root(tmp.join("data")).unwrap();
        let inst = Instance::new(
            "Export Pack".into(),
            "1.21.1".into(),
            LoaderType::Fabric,
            Some("0.16.9".into()),
            0,
        );
        let dir = storage.ensure_instance_dirs(&inst.id).unwrap();
        fs::write(dir.join("mods/custom.jar"), b"fake-jar-bytes").unwrap();
        fs::write(dir.join("config/test.toml"), b"enabled = true").unwrap();

        let client = crate::api::build_http_client().unwrap();

        // 1. Export CurseForge .zip
        let cf_out = tmp.join("export.zip");
        let mut cf_opts = ExportOptions::from_instance(&inst, "aCertainYoyo".into());
        cf_opts.format = ExportFormat::CurseForgeZip;
        let cf_sum = export_instance_modpack(&client, &storage, &inst, &cf_opts, &cf_out, |_, _| {})
            .await
            .unwrap();
        assert_eq!(cf_sum.override_files_count, 2);
        assert_eq!(
            detect_local_pack_kind(&cf_out).unwrap(),
            LocalPackKind::CurseForgeZip
        );

        // 2. Export Modrinth .mrpack (works offline by falling back to overrides)
        let mr_out = tmp.join("export.mrpack");
        let mut mr_opts = ExportOptions::from_instance(&inst, "aCertainYoyo".into());
        mr_opts.format = ExportFormat::ModrinthMrpack;
        let mr_sum = export_instance_modpack(&client, &storage, &inst, &mr_opts, &mr_out, |_, _| {})
            .await
            .unwrap();
        assert_eq!(mr_sum.override_files_count + mr_sum.modrinth_referenced_count, 2);
        assert_eq!(
            detect_local_pack_kind(&mr_out).unwrap(),
            LocalPackKind::ModrinthMrpack
        );

        let _ = fs::remove_dir_all(&tmp);
    }
}
