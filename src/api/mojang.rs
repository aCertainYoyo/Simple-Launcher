use crate::api::{download_file, HashCheck};
use crate::models::MinecraftVersionSummary;
use crate::storage::Storage;
use anyhow::{anyhow, Context, Result};
use futures_util::stream::{self, StreamExt};
use reqwest::Client;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

pub const VERSION_MANIFEST_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
pub const JAVA_RUNTIME_MANIFEST_URL: &str =
    "https://piston-meta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";
pub const RESOURCES_BASE_URL: &str = "https://resources.download.minecraft.net";

#[derive(Debug, Clone, Deserialize)]
pub struct VersionManifest {
    pub versions: Vec<MinecraftVersionSummary>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VersionJson {
    pub id: String,
    #[serde(rename = "inheritsFrom")]
    pub inherits_from: Option<String>,
    #[serde(rename = "type")]
    pub version_type: Option<String>,
    #[serde(rename = "mainClass")]
    pub main_class: Option<String>,
    #[serde(rename = "minecraftArguments")]
    pub minecraft_arguments: Option<String>,
    pub arguments: Option<VersionArguments>,
    #[serde(default)]
    pub libraries: Vec<Library>,
    pub downloads: Option<VersionDownloads>,
    #[serde(rename = "assetIndex")]
    pub asset_index: Option<AssetIndexInfo>,
    pub assets: Option<String>,
    #[serde(rename = "javaVersion")]
    pub java_version: Option<JavaVersionReq>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VersionArguments {
    #[serde(default)]
    pub game: Vec<ArgumentEntry>,
    #[serde(default)]
    pub jvm: Vec<ArgumentEntry>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum ArgumentEntry {
    Simple(String),
    Conditional {
        #[serde(default)]
        rules: Vec<Rule>,
        value: StringOrVec,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum StringOrVec {
    One(String),
    Many(Vec<String>),
}

impl StringOrVec {
    pub fn into_vec(self) -> Vec<String> {
        match self {
            StringOrVec::One(s) => vec![s],
            StringOrVec::Many(v) => v,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Rule {
    pub action: String,
    pub os: Option<OsRule>,
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OsRule {
    pub name: Option<String>,
    pub arch: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Library {
    pub name: String,
    pub url: Option<String>,
    pub downloads: Option<LibraryDownloads>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    pub natives: Option<HashMap<String, String>>,
    pub extract: Option<LibraryExtract>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LibraryDownloads {
    pub artifact: Option<ArtifactDownload>,
    #[serde(default)]
    pub classifiers: HashMap<String, ArtifactDownload>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ArtifactDownload {
    pub path: Option<String>,
    pub sha1: Option<String>,
    #[allow(dead_code)]
    pub size: Option<u64>,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LibraryExtract {
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VersionDownloads {
    pub client: Option<ArtifactDownload>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssetIndexInfo {
    pub id: String,
    pub sha1: String,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct JavaVersionReq {
    pub component: String,
    #[allow(dead_code)]
    #[serde(rename = "majorVersion")]
    pub major_version: u32,
}

#[derive(Debug, Deserialize)]
struct AssetIndexFile {
    objects: HashMap<String, AssetObject>,
}

#[derive(Debug, Deserialize)]
struct AssetObject {
    hash: String,
}

pub async fn fetch_version_manifest(client: &Client) -> Result<Vec<MinecraftVersionSummary>> {
    let manifest: VersionManifest = client
        .get(VERSION_MANIFEST_URL)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(manifest.versions)
}

/// Evaluates Mojang rule arrays for the current platform (Windows x86_64 by default on Windows).
pub fn rules_match(rules: &[Rule], has_custom_resolution: bool) -> bool {
    if rules.is_empty() {
        return true;
    }
    let current_os = if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else {
        "linux"
    };
    let current_arch = if cfg!(target_arch = "x86_64") {
        "x86_64"
    } else if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86"
    };

    let mut allowed = false;
    for rule in rules {
        let mut applies = true;
        if let Some(ref os) = rule.os {
            if let Some(ref name) = os.name {
                if name != current_os {
                    applies = false;
                }
            }
            if let Some(ref arch) = os.arch {
                if arch != current_arch && !(arch == "x86" && current_arch == "x86") {
                    applies = false;
                }
            }
        }
        if let Some(ref features) = rule.features {
            for (k, &v) in features {
                let actual = match k.as_str() {
                    "has_custom_resolution" => has_custom_resolution,
                    _ => false,
                };
                if actual != v {
                    applies = false;
                }
            }
        }
        if applies {
            allowed = rule.action == "allow";
        }
    }
    allowed
}

/// Converts Maven coordinates `group:artifact:version[:classifier][@ext]` into a relative path.
pub fn maven_coords_to_path(coords: &str) -> Result<String> {
    let (main, ext) = match coords.split_once('@') {
        Some((m, e)) => (m, e),
        None => (coords, "jar"),
    };
    let parts: Vec<&str> = main.split(':').collect();
    if parts.len() < 3 {
        return Err(anyhow!("Invalid Maven coordinate: {}", coords));
    }
    let group_path = parts[0].replace('.', "/");
    let artifact = parts[1];
    let version = parts[2];
    let file = if parts.len() >= 4 && !parts[3].is_empty() {
        format!("{}-{}-{}.{}", artifact, version, parts[3], ext)
    } else {
        format!("{}-{}.{}", artifact, version, ext)
    };
    Ok(format!("{}/{}/{}/{}", group_path, artifact, version, file))
}

/// Returns `(group:artifact[:classifier], version)` for classpath deduplication.
pub fn library_dedup_key(coords: &str) -> String {
    let main = coords.split('@').next().unwrap_or(coords);
    let parts: Vec<&str> = main.split(':').collect();
    if parts.len() >= 4 && !parts[3].is_empty() {
        format!("{}:{}:{}", parts[0], parts[1], parts[3])
    } else if parts.len() >= 2 {
        format!("{}:{}", parts[0], parts[1])
    } else {
        coords.to_string()
    }
}

/// Ensures the vanilla version JSON is saved in `versions/<mc_version>/<mc_version>.json` and returns it.
pub async fn ensure_vanilla_version_json(
    client: &Client,
    storage: &Storage,
    mc_version: &str,
) -> Result<VersionJson> {
    let json_path = storage
        .versions_dir()
        .join(mc_version)
        .join(format!("{}.json", mc_version));

    if !json_path.is_file() {
        let versions = fetch_version_manifest(client).await?;
        let summary = versions
            .into_iter()
            .find(|v| v.id == mc_version)
            .ok_or_else(|| anyhow!("Minecraft version '{}' not found in Mojang manifest", mc_version))?;
        download_file(client, &summary.url, &json_path, HashCheck::None).await?;
    }

    let raw = fs::read_to_string(&json_path)
        .with_context(|| format!("Failed reading {}", json_path.display()))?;
    serde_json::from_str(&raw).with_context(|| format!("Invalid version JSON {}", json_path.display()))
}

/// Loads a version JSON and recursively merges any `inheritsFrom` parent (e.g. Fabric/Forge/NeoForge -> Vanilla).
/// Child libraries are placed BEFORE parent libraries so classpath deduplication favors the loader's newer versions.
pub async fn load_merged_version_json(
    client: &Client,
    storage: &Storage,
    version_id: &str,
) -> Result<VersionJson> {
    let json_path = storage
        .versions_dir()
        .join(version_id)
        .join(format!("{}.json", version_id));

    let child: VersionJson = if json_path.is_file() {
        let raw = fs::read_to_string(&json_path)
            .with_context(|| format!("Failed reading {}", json_path.display()))?;
        serde_json::from_str(&raw)
            .with_context(|| format!("Invalid version JSON {}", json_path.display()))?
    } else {
        ensure_vanilla_version_json(client, storage, version_id).await?
    };

    if let Some(ref parent_id) = child.inherits_from {
        let parent = Box::pin(load_merged_version_json(client, storage, parent_id)).await?;
        Ok(merge_version_jsons(parent, child))
    } else {
        Ok(child)
    }
}

pub fn merge_version_jsons(parent: VersionJson, child: VersionJson) -> VersionJson {
    let mut libs = child.libraries;
    libs.extend(parent.libraries);

    let arguments = match (parent.arguments, child.arguments) {
        (Some(mut p), Some(c)) => {
            p.game.extend(c.game);
            p.jvm.extend(c.jvm);
            Some(p)
        }
        (Some(p), None) => Some(p),
        (None, Some(c)) => Some(c),
        (None, None) => None,
    };

    VersionJson {
        id: child.id,
        inherits_from: None,
        version_type: child.version_type.or(parent.version_type),
        main_class: child.main_class.or(parent.main_class),
        minecraft_arguments: child.minecraft_arguments.or(parent.minecraft_arguments),
        arguments,
        libraries: libs,
        downloads: child.downloads.or(parent.downloads),
        asset_index: child.asset_index.or(parent.asset_index),
        assets: child.assets.or(parent.assets),
        java_version: child.java_version.or(parent.java_version),
    }
}

/// Downloads client JAR, libraries, extracts Windows natives, and downloads assets.
/// Returns `(client_jar_path, deduplicated_classpath_jars)`.
pub async fn download_game_files<F>(
    client: &Client,
    storage: &Storage,
    version: &VersionJson,
    vanilla_id: &str,
    concurrency: usize,
    on_progress: F,
) -> Result<(PathBuf, Vec<PathBuf>)>
where
    F: Fn(&str, f32) + Send + Sync + 'static,
{
    let on_progress = Arc::new(on_progress);

    // 1. Client JAR
    let client_jar = storage
        .versions_dir()
        .join(vanilla_id)
        .join(format!("{}.jar", vanilla_id));
    if let Some(dl) = version.downloads.as_ref().and_then(|d| d.client.as_ref()) {
        on_progress("Downloading Minecraft client JAR...", 0.05);
        let check = dl
            .sha1
            .as_deref()
            .map(HashCheck::Sha1)
            .unwrap_or(HashCheck::None);
        download_file(client, &dl.url, &client_jar, check).await?;
    }

    // 2. Collect library downloads & deduplicated classpath entries
    let mut seen_keys = std::collections::HashSet::<String>::new();
    let mut classpath_jars = Vec::<PathBuf>::new();
    let mut download_tasks = Vec::<(String, PathBuf, Option<String>)>::new();
    let mut native_jars = Vec::<(PathBuf, Vec<String>)>::new();

    let native_os_key = if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else {
        "linux"
    };

    for lib in &version.libraries {
        if !rules_match(&lib.rules, false) {
            continue;
        }

        // Main artifact
        let mut artifact_path_opt: Option<PathBuf> = None;
        if let Some(ref dls) = lib.downloads {
            if let Some(ref art) = dls.artifact {
                let rel = match art.path.as_deref() {
                    Some(p) if !p.is_empty() => p.to_string(),
                    _ => maven_coords_to_path(&lib.name)?,
                };
                let dest = storage.libraries_dir().join(&rel);
                if !art.url.is_empty() {
                    download_tasks.push((art.url.clone(), dest.clone(), art.sha1.clone()));
                }
                artifact_path_opt = Some(dest);
            }

            // Native classifier (legacy Mojang format)
            if let Some(ref natives_map) = lib.natives {
                if let Some(classifier_tmpl) = natives_map.get(native_os_key) {
                    let classifier = classifier_tmpl.replace("${arch}", "64");
                    if let Some(native_art) = dls.classifiers.get(&classifier) {
                        let rel = match native_art.path.as_deref() {
                            Some(p) if !p.is_empty() => p.to_string(),
                            _ => format!("natives/{}.jar", classifier),
                        };
                        let dest = storage.libraries_dir().join(&rel);
                        if !native_art.url.is_empty() {
                            download_tasks.push((
                                native_art.url.clone(),
                                dest.clone(),
                                native_art.sha1.clone(),
                            ));
                        }
                        let excludes = lib
                            .extract
                            .as_ref()
                            .map(|e| e.exclude.clone())
                            .unwrap_or_default();
                        native_jars.push((dest, excludes));
                    }
                }
            }
        } else {
            // Fabric / Forge / NeoForge Maven library without `downloads` object
            let rel = maven_coords_to_path(&lib.name)?;
            let dest = storage.libraries_dir().join(&rel);
            let base = lib
                .url
                .as_deref()
                .unwrap_or("https://libraries.minecraft.net/");
            let url = format!("{}/{}", base.trim_end_matches('/'), rel);
            if !dest.is_file() {
                download_tasks.push((url, dest.clone(), None));
            }
            artifact_path_opt = Some(dest);
        }

        if let Some(jar_path) = artifact_path_opt {
            let key = library_dedup_key(&lib.name);
            if seen_keys.insert(key) {
                classpath_jars.push(jar_path);
            }
        }
    }

    // 3. Download libraries concurrently
    let total_libs = download_tasks.len().max(1);
    let done_libs = Arc::new(AtomicUsize::new(0));
    let client_ref = client.clone();
    let progress_ref = on_progress.clone();

    let lib_results: Vec<Result<()>> = stream::iter(download_tasks)
        .map(move |(url, dest, sha1)| {
            let client = client_ref.clone();
            let done = done_libs.clone();
            let prog = progress_ref.clone();
            async move {
                let check = sha1
                    .as_deref()
                    .map(HashCheck::Sha1)
                    .unwrap_or(HashCheck::None);
                // Some Forge/NeoForge libraries are generated locally by the installer with empty/unavailable URLs;
                // if the file already exists locally, skip downloading.
                if !dest.is_file() || !matches!(check, HashCheck::None) {
                    download_file(&client, &url, &dest, check).await?;
                }
                let c = done.fetch_add(1, Ordering::Relaxed) + 1;
                if c % 4 == 0 || c == total_libs {
                    prog(
                        &format!("Downloading libraries ({}/{})", c, total_libs),
                        0.08 + 0.37 * (c as f32 / total_libs as f32),
                    );
                }
                Ok(())
            }
        })
        .buffer_unordered(concurrency.clamp(4, 24))
        .collect()
        .await;

    for r in lib_results {
        r?;
    }

    // 4. Extract natives
    let natives_dir = storage.natives_dir(&version.id);
    fs::create_dir_all(&natives_dir)?;
    if !native_jars.is_empty() {
        on_progress("Extracting native libraries...", 0.46);
        for (jar_path, excludes) in native_jars {
            if jar_path.is_file() {
                extract_native_jar(&jar_path, &natives_dir, &excludes)?;
            }
        }
    }

    // 5. Assets
    if let Some(ref asset_index) = version.asset_index {
        on_progress("Downloading asset index...", 0.48);
        let index_path = storage
            .assets_dir()
            .join("indexes")
            .join(format!("{}.json", asset_index.id));
        download_file(
            client,
            &asset_index.url,
            &index_path,
            HashCheck::Sha1(&asset_index.sha1),
        )
        .await?;

        let raw = fs::read_to_string(&index_path)?;
        let parsed: AssetIndexFile = serde_json::from_str(&raw)?;
        let objects_dir = storage.assets_dir().join("objects");

        // Deduplicate by hash & filter already-present objects
        let mut unique_hashes = std::collections::HashSet::new();
        let mut pending_assets = Vec::new();
        for obj in parsed.objects.into_values() {
            if obj.hash.len() >= 2 && unique_hashes.insert(obj.hash.clone()) {
                let prefix = &obj.hash[0..2];
                let dest = objects_dir.join(prefix).join(&obj.hash);
                if !dest.is_file() {
                    pending_assets.push((obj.hash, dest));
                }
            }
        }

        let total_assets = pending_assets.len();
        if total_assets > 0 {
            let done_assets = Arc::new(AtomicUsize::new(0));
            let client_ref = client.clone();
            let prog_ref = on_progress.clone();
            let asset_results: Vec<Result<()>> = stream::iter(pending_assets)
                .map(move |(hash, dest)| {
                    let client = client_ref.clone();
                    let done = done_assets.clone();
                    let prog = prog_ref.clone();
                    async move {
                        let prefix = &hash[0..2];
                        let url = format!("{}/{}/{}", RESOURCES_BASE_URL, prefix, hash);
                        download_file(&client, &url, &dest, HashCheck::Sha1(&hash)).await?;
                        let c = done.fetch_add(1, Ordering::Relaxed) + 1;
                        if c % 15 == 0 || c == total_assets {
                            prog(
                                &format!("Downloading game assets ({}/{})", c, total_assets),
                                0.50 + 0.48 * (c as f32 / total_assets as f32),
                            );
                        }
                        Ok(())
                    }
                })
                .buffer_unordered(concurrency.clamp(4, 24))
                .collect()
                .await;

            for r in asset_results {
                r?;
            }
        }
    }

    on_progress("All game files verified!", 1.0);
    Ok((client_jar, classpath_jars))
}

fn extract_native_jar(jar_path: &Path, out_dir: &Path, excludes: &[String]) -> Result<()> {
    let file = fs::File::open(jar_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let name = entry.name().to_string();
        if entry.is_dir() || name.starts_with("META-INF/") {
            continue;
        }
        if excludes.iter().any(|ex| name.starts_with(ex)) {
            continue;
        }
        let Some(safe_rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = out_dir.join(safe_rel);
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out_file = fs::File::create(&out_path)?;
        std::io::copy(&mut entry, &mut out_file)?;
    }
    Ok(())
}

/// Scans standard OS locations + managed runtimes for installed Java executables.
pub fn detect_java_installations(storage: &Storage) -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let mut seen = std::collections::HashSet::new();

    let mut push_if_valid = |label: String, p: PathBuf| {
        if p.is_file() && seen.insert(p.clone()) {
            found.push((label, p));
        }
    };

    let java_bin = if cfg!(target_os = "windows") {
        "javaw.exe"
    } else {
        "java"
    };

    // 1. Launcher-managed Mojang runtimes
    if let Ok(rd) = fs::read_dir(storage.runtimes_dir()) {
        for entry in rd.filter_map(|e| e.ok()) {
            let name = entry.file_name().to_string_lossy().to_string();
            let direct = entry.path().join("bin").join(java_bin);
            if direct.is_file() {
                push_if_valid(format!("Managed ({})", name), direct);
            } else {
                let mac_bundle = entry
                    .path()
                    .join("jre.bundle")
                    .join("Contents")
                    .join("Home")
                    .join("bin")
                    .join(java_bin);
                push_if_valid(format!("Managed ({})", name), mac_bundle);
            }
        }
    }

    // 2. JAVA_HOME
    if let Ok(jh) = std::env::var("JAVA_HOME") {
        let exe = PathBuf::from(&jh).join("bin").join(java_bin);
        push_if_valid("JAVA_HOME".to_string(), exe);
    }

    // 3. Standard OS Java roots
    #[cfg(target_os = "windows")]
    for root in [
        r"C:\Program Files\Java",
        r"C:\Program Files\Eclipse Adoptium",
        r"C:\Program Files\Microsoft",
        r"C:\Program Files\Zulu",
        r"C:\Program Files\BellSoft",
    ] {
        if let Ok(rd) = fs::read_dir(root) {
            for entry in rd.filter_map(|e| e.ok()) {
                let exe = entry.path().join("bin").join("javaw.exe");
                let label = entry.file_name().to_string_lossy().to_string();
                push_if_valid(label, exe);
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(rd) = fs::read_dir("/Library/Java/JavaVirtualMachines") {
            for entry in rd.filter_map(|e| e.ok()) {
                let exe = entry.path().join("Contents/Home/bin/java");
                let label = entry.file_name().to_string_lossy().to_string();
                push_if_valid(label, exe);
            }
        }
        push_if_valid("System Java".to_string(), PathBuf::from("/usr/bin/java"));
    }

    #[cfg(target_os = "linux")]
    {
        if let Ok(rd) = fs::read_dir("/usr/lib/jvm") {
            for entry in rd.filter_map(|e| e.ok()) {
                let exe = entry.path().join("bin/java");
                let label = entry.file_name().to_string_lossy().to_string();
                push_if_valid(label, exe);
            }
        }
        push_if_valid("System Java".to_string(), PathBuf::from("/usr/bin/java"));
    }

    found
}

#[derive(Debug, Deserialize)]
struct JavaRuntimeEntry {
    manifest: ArtifactDownload,
}

#[derive(Debug, Deserialize)]
struct JavaRuntimeFilesManifest {
    files: HashMap<String, JavaRuntimeFileNode>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type")]
enum JavaRuntimeFileNode {
    #[serde(rename = "directory")]
    Directory {},
    #[serde(rename = "file")]
    File {
        downloads: JavaRuntimeFileDownloads,
        #[serde(default)]
        executable: bool,
    },
    #[serde(rename = "link")]
    Link {
        #[allow(dead_code)]
        target: String,
    },
}

#[derive(Debug, Deserialize)]
struct JavaRuntimeFileDownloads {
    raw: ArtifactDownload,
}

/// Ensures the requested Mojang Java runtime component (e.g. `java-runtime-delta`, `java-runtime-gamma`, `jre-legacy`)
/// is installed in `storage.runtimes_dir()` and returns the path to `bin/javaw.exe` (or `bin/java.exe` if `console` is true).
pub async fn ensure_mojang_java_runtime<F>(
    client: &Client,
    storage: &Storage,
    component: &str,
    console_exe: bool,
    concurrency: usize,
    on_progress: F,
) -> Result<PathBuf>
where
    F: Fn(&str, f32) + Send + Sync + 'static,
{
    let runtime_root = storage.runtimes_dir().join(component);
    let exe_name = if cfg!(target_os = "windows") {
        if console_exe {
            "java.exe"
        } else {
            "javaw.exe"
        }
    } else {
        "java"
    };
    let direct_exe = runtime_root.join("bin").join(exe_name);
    let mac_bundle_exe = runtime_root
        .join("jre.bundle")
        .join("Contents")
        .join("Home")
        .join("bin")
        .join(exe_name);
    let stamp = runtime_root.join(".complete");

    if stamp.is_file() {
        if direct_exe.is_file() {
            return Ok(direct_exe);
        }
        if mac_bundle_exe.is_file() {
            return Ok(mac_bundle_exe);
        }
    }

    let on_progress = Arc::new(on_progress);
    on_progress(
        &format!("Fetching Mojang Java runtime manifest ({})...", component),
        0.05,
    );

    let all: HashMap<String, HashMap<String, Vec<JavaRuntimeEntry>>> = client
        .get(JAVA_RUNTIME_MANIFEST_URL)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let platform = if cfg!(target_os = "windows") {
        if cfg!(target_arch = "aarch64") {
            "windows-arm64"
        } else {
            "windows-x64"
        }
    } else if cfg!(target_os = "macos") {
        "mac-os-arm64"
    } else {
        "linux"
    };

    let platform_map = all
        .get(platform)
        .or_else(|| all.get("windows-x64"))
        .ok_or_else(|| anyhow!("No Mojang Java runtime found for platform {}", platform))?;

    let entry = platform_map
        .get(component)
        .and_then(|v| v.first())
        .or_else(|| platform_map.get("java-runtime-delta").and_then(|v| v.first()))
        .or_else(|| platform_map.get("java-runtime-gamma").and_then(|v| v.first()))
        .ok_or_else(|| anyhow!("Mojang Java component '{}' not available", component))?;

    let files_manifest: JavaRuntimeFilesManifest = client
        .get(&entry.manifest.url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let mut file_downloads = Vec::new();
    let mut symlinks: Vec<(String, PathBuf)> = Vec::new();
    for (rel_path, node) in files_manifest.files {
        let dest = runtime_root.join(&rel_path);
        match node {
            JavaRuntimeFileNode::Directory {} => {
                fs::create_dir_all(&dest)?;
            }
            JavaRuntimeFileNode::File {
                downloads,
                executable,
            } => {
                file_downloads.push((downloads.raw.url, dest, downloads.raw.sha1, executable));
            }
            JavaRuntimeFileNode::Link { target } => {
                symlinks.push((target, dest));
            }
        }
    }

    let total = file_downloads.len().max(1);
    let done = Arc::new(AtomicUsize::new(0));
    let client_ref = client.clone();
    let prog_ref = on_progress.clone();
    let comp_name = component.to_string();

    let results: Vec<Result<()>> = stream::iter(file_downloads)
        .map(move |(url, dest, sha1, executable)| {
            let client = client_ref.clone();
            let done = done.clone();
            let prog = prog_ref.clone();
            let comp = comp_name.clone();
            async move {
                let check = sha1
                    .as_deref()
                    .map(HashCheck::Sha1)
                    .unwrap_or(HashCheck::None);
                download_file(&client, &url, &dest, check).await?;
                #[cfg(unix)]
                if executable {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(0o755));
                }
                #[cfg(not(unix))]
                let _ = executable;
                let c = done.fetch_add(1, Ordering::Relaxed) + 1;
                if c % 8 == 0 || c == total {
                    prog(
                        &format!("Downloading Java {} ({}/{})", comp, c, total),
                        0.08 + 0.90 * (c as f32 / total as f32),
                    );
                }
                Ok(())
            }
        })
        .buffer_unordered(concurrency.clamp(4, 24))
        .collect()
        .await;

    for r in results {
        r?;
    }

    #[cfg(unix)]
    for (target, dest) in symlinks {
        if let Some(parent) = dest.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::remove_file(&dest);
        let _ = std::os::unix::fs::symlink(target, &dest);
    }
    #[cfg(not(unix))]
    let _ = symlinks;

    let resolved_exe = if direct_exe.is_file() {
        direct_exe
    } else if mac_bundle_exe.is_file() {
        mac_bundle_exe
    } else {
        return Err(anyhow!(
            "Java runtime downloaded, but {} was not found",
            direct_exe.display()
        ));
    };

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&resolved_exe, fs::Permissions::from_mode(0o755));
    }

    fs::write(&stamp, "ok")?;
    on_progress("Java runtime ready!", 1.0);
    Ok(resolved_exe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_maven_coords_to_path() {
        assert_eq!(
            maven_coords_to_path("net.fabricmc:fabric-loader:0.16.9").unwrap(),
            "net/fabricmc/fabric-loader/0.16.9/fabric-loader-0.16.9.jar"
        );
        assert_eq!(
            maven_coords_to_path("org.lwjgl:lwjgl:3.3.3:natives-windows").unwrap(),
            "org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-windows.jar"
        );
        assert_eq!(
            maven_coords_to_path("de.oceanlabs.mcp:mcp_config:1.20.1@zip").unwrap(),
            "de/oceanlabs/mcp/mcp_config/1.20.1/mcp_config-1.20.1.zip"
        );
    }

    #[test]
    fn test_library_dedup_key() {
        assert_eq!(
            library_dedup_key("org.ow2.asm:asm:9.7"),
            library_dedup_key("org.ow2.asm:asm:9.6")
        );
        assert_ne!(
            library_dedup_key("org.lwjgl:lwjgl:3.3.3"),
            library_dedup_key("org.lwjgl:lwjgl:3.3.3:natives-windows")
        );
    }

    #[test]
    fn test_rules_match_windows() {
        let allow_win = vec![Rule {
            action: "allow".into(),
            os: Some(OsRule {
                name: Some("windows".into()),
                arch: None,
            }),
            features: None,
        }];
        let allow_osx = vec![Rule {
            action: "allow".into(),
            os: Some(OsRule {
                name: Some("osx".into()),
                arch: None,
            }),
            features: None,
        }];
        if cfg!(target_os = "windows") {
            assert!(rules_match(&allow_win, false));
            assert!(!rules_match(&allow_osx, false));
        }
    }
}
