use crate::api::{download_file, HashCheck};
use crate::models::{
    ContentProvider, Instance, LoaderType, ModrinthProjectType, ModrinthSort, UnifiedSearchHit,
    UnifiedVersion,
};
use crate::storage::Storage;
use anyhow::{anyhow, Context, Result};
use futures_util::stream::{self, StreamExt};
use reqwest::Client;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

pub const CURSEFORGE_API_BASE: &str = "https://api.curseforge.com/v1";
pub const MINECRAFT_GAME_ID: u32 = 432;

pub fn class_id_for_type(project_type: ModrinthProjectType) -> u32 {
    match project_type {
        ModrinthProjectType::Mod => 6,
        ModrinthProjectType::Modpack => 4471,
        ModrinthProjectType::ResourcePack => 12,
        ModrinthProjectType::Shader => 6552,
    }
}

pub fn mod_loader_type_id(loader: LoaderType) -> Option<u32> {
    match loader {
        LoaderType::Vanilla => None,
        LoaderType::Forge => Some(1),
        LoaderType::Fabric => Some(4),
        LoaderType::NeoForge => Some(6),
    }
}

pub fn sort_field_id(sort: ModrinthSort) -> u32 {
    match sort {
        ModrinthSort::Relevance => 1, // Featured / Relevance
        ModrinthSort::Downloads => 6, // TotalDownloads
        ModrinthSort::Follows => 2,   // Popularity
        ModrinthSort::Newest => 11,   // ReleasedDate
        ModrinthSort::Updated => 3,   // LastUpdated
    }
}

pub struct CurseForgeSearchQuery {
    pub query: String,
    pub project_type: ModrinthProjectType,
    pub loader: Option<LoaderType>,
    pub mc_version: Option<String>,
    pub sort: ModrinthSort,
    pub offset: u32,
    pub limit: u32,
}

#[derive(Debug, Deserialize)]
struct CfSearchEnvelope {
    data: Vec<CfMod>,
    pagination: CfPagination,
}

#[derive(Debug, Deserialize)]
struct CfPagination {
    #[allow(dead_code)]
    index: u32,
    #[serde(rename = "totalCount", default)]
    total_count: u32,
}

#[derive(Debug, Deserialize)]
struct CfMod {
    id: u64,
    #[serde(default)]
    slug: String,
    name: String,
    #[serde(default)]
    summary: String,
    #[serde(rename = "downloadCount", default)]
    download_count: u64,
    #[serde(default)]
    authors: Vec<CfAuthor>,
    #[serde(default)]
    logo: Option<CfLogo>,
    #[serde(default)]
    categories: Vec<CfCategory>,
    #[serde(default)]
    links: Option<CfLinks>,
}

#[derive(Debug, Deserialize)]
struct CfAuthor {
    name: String,
}

#[derive(Debug, Deserialize)]
struct CfLogo {
    #[serde(rename = "thumbnailUrl", default)]
    thumbnail_url: Option<String>,
    #[serde(default)]
    url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CfCategory {
    name: String,
}

#[derive(Debug, Deserialize)]
struct CfLinks {
    #[serde(rename = "websiteUrl", default)]
    website_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CfFilesEnvelope {
    data: Vec<CurseForgeFile>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CurseForgeFile {
    pub id: u64,
    #[serde(rename = "modId")]
    pub mod_id: u64,
    #[serde(rename = "displayName", default)]
    pub display_name: String,
    #[serde(rename = "fileName")]
    pub file_name: String,
    /// 1 = Release, 2 = Beta, 3 = Alpha
    #[serde(rename = "releaseType", default)]
    pub release_type: u8,
    #[serde(rename = "downloadUrl", default)]
    pub download_url: Option<String>,
    #[serde(default)]
    pub hashes: Vec<CfHash>,
    #[serde(rename = "gameVersions", default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub dependencies: Vec<CfDependency>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CfHash {
    pub value: String,
    /// 1 = SHA1, 2 = MD5
    pub algo: u8,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CfDependency {
    #[serde(rename = "modId")]
    pub mod_id: u64,
    /// 3 = RequiredDependency
    #[serde(rename = "relationType")]
    pub relation_type: u8,
}

impl CurseForgeFile {
    pub fn sha1(&self) -> Option<&str> {
        self.hashes
            .iter()
            .find(|h| h.algo == 1)
            .map(|h| h.value.as_str())
    }

    pub fn release_type_str(&self) -> &'static str {
        match self.release_type {
            1 => "release",
            2 => "beta",
            3 => "alpha",
            _ => "release",
        }
    }

    pub fn into_unified(self) -> UnifiedVersion {
        let mut loaders = Vec::new();
        let mut mc_versions = Vec::new();
        for gv in &self.game_versions {
            let lower = gv.to_ascii_lowercase();
            if matches!(lower.as_str(), "fabric" | "forge" | "neoforge" | "quilt") {
                loaders.push(gv.clone());
            } else if gv.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
                mc_versions.push(gv.clone());
            }
        }
        UnifiedVersion {
            provider: ContentProvider::CurseForge,
            id: self.id.to_string(),
            project_id: self.mod_id.to_string(),
            name: if self.display_name.is_empty() {
                self.file_name.clone()
            } else {
                self.display_name.clone()
            },
            version_number: self.file_name.clone(),
            version_type: self.release_type_str().to_string(),
            game_versions: mc_versions,
            loaders,
            download_blocked: self.download_url.is_none(),
            raw_modrinth: None,
            raw_curseforge: Some(self),
        }
    }
}

pub struct CurseForgeSearchResult {
    pub hits: Vec<UnifiedSearchHit>,
    pub total_hits: u32,
}

pub fn build_search_url(q: &CurseForgeSearchQuery) -> String {
    let mut url = format!(
        "{}/mods/search?gameId={}&classId={}&sortField={}&sortOrder=desc&index={}&pageSize={}",
        CURSEFORGE_API_BASE,
        MINECRAFT_GAME_ID,
        class_id_for_type(q.project_type),
        sort_field_id(q.sort),
        q.offset,
        q.limit.min(50)
    );
    let trimmed = q.query.trim();
    if !trimmed.is_empty() {
        url.push_str(&format!("&searchFilter={}", urlencoding::encode(trimmed)));
    }
    if matches!(
        q.project_type,
        ModrinthProjectType::Mod | ModrinthProjectType::Modpack
    ) {
        if let Some(loader) = q.loader {
            if let Some(id) = mod_loader_type_id(loader) {
                url.push_str(&format!("&modLoaderType={}", id));
            }
        }
    }
    if let Some(ref mc) = q.mc_version {
        let mc_t = mc.trim();
        if !mc_t.is_empty() {
            url.push_str(&format!("&gameVersion={}", urlencoding::encode(mc_t)));
        }
    }
    url
}

pub async fn search_projects(
    client: &Client,
    api_key: &str,
    q: &CurseForgeSearchQuery,
) -> Result<CurseForgeSearchResult> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err(anyhow!(
            "CurseForge API key is not configured. Get a free key at console.curseforge.com and paste it in Settings or the banner above."
        ));
    }

    let url = build_search_url(q);
    let resp = client
        .get(&url)
        .header("x-api-key", key)
        .header("Accept", "application/json")
        .send()
        .await
        .context("CurseForge search request failed")?;

    if resp.status() == reqwest::StatusCode::FORBIDDEN
        || resp.status() == reqwest::StatusCode::UNAUTHORIZED
    {
        return Err(anyhow!(
            "CurseForge rejected the API key (HTTP {}). Check your key in Settings.",
            resp.status()
        ));
    }

    let envelope: CfSearchEnvelope = resp
        .error_for_status()
        .context("CurseForge search returned an error")?
        .json()
        .await
        .context("Failed to parse CurseForge search response")?;

    let ptype_str = q.project_type.api_value().to_string();
    let hits = envelope
        .data
        .into_iter()
        .map(|m| {
            let author = m
                .authors
                .first()
                .map(|a| a.name.clone())
                .unwrap_or_default();
            let icon_url = m.logo.and_then(|l| l.thumbnail_url.or(l.url));
            let categories = m.categories.into_iter().map(|c| c.name).collect();
            let website_url = m
                .links
                .and_then(|l| l.website_url)
                .unwrap_or_else(|| format!("https://www.curseforge.com/minecraft/mc-mods/{}", m.slug));

            UnifiedSearchHit {
                provider: ContentProvider::CurseForge,
                project_id: m.id.to_string(),
                slug: m.slug,
                title: m.name,
                description: m.summary,
                author,
                categories,
                downloads: m.download_count,
                icon_url,
                project_type: ptype_str.clone(),
                website_url,
            }
        })
        .collect();

    Ok(CurseForgeSearchResult {
        hits,
        total_hits: envelope.pagination.total_count,
    })
}

pub async fn get_mod_files(
    client: &Client,
    api_key: &str,
    mod_id: u64,
    loader: Option<LoaderType>,
    mc_version: Option<&str>,
) -> Result<Vec<CurseForgeFile>> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err(anyhow!("CurseForge API key is not configured."));
    }

    let mut url = format!("{}/mods/{}/files?pageSize=25", CURSEFORGE_API_BASE, mod_id);
    if let Some(mc) = mc_version {
        if !mc.trim().is_empty() {
            url.push_str(&format!("&gameVersion={}", urlencoding::encode(mc.trim())));
        }
    }
    if let Some(l) = loader {
        if let Some(lid) = mod_loader_type_id(l) {
            url.push_str(&format!("&modLoaderType={}", lid));
        }
    }

    let resp = client
        .get(&url)
        .header("x-api-key", key)
        .header("Accept", "application/json")
        .send()
        .await?
        .error_for_status()?
        .json::<CfFilesEnvelope>()
        .await?;

    Ok(resp.data)
}

/// Installs a CurseForge mod, resource pack, or shader into an instance,
/// automatically resolving `RequiredDependency` (`relationType == 3`) dependencies.
pub async fn install_project_to_instance(
    client: &Client,
    api_key: &str,
    storage: &Storage,
    instance: &Instance,
    mod_id: u64,
    project_type: ModrinthProjectType,
    explicit_file: Option<CurseForgeFile>,
) -> Result<Vec<String>> {
    let target_dir = storage
        .ensure_instance_dirs(&instance.id)?
        .join(project_type.instance_subdir());
    fs::create_dir_all(&target_dir)?;

    let loader_filter = match project_type {
        ModrinthProjectType::Mod => Some(instance.loader),
        _ => None,
    };

    let root_file = match explicit_file {
        Some(f) => f,
        None => {
            let files = get_mod_files(
                client,
                api_key,
                mod_id,
                loader_filter,
                Some(&instance.mc_version),
            )
            .await?;
            files.into_iter().next().ok_or_else(|| {
                anyhow!(
                    "No compatible CurseForge file found for Minecraft {} ({})",
                    instance.mc_version,
                    instance.loader.display_name()
                )
            })?
        }
    };

    let mut installed_files = Vec::new();
    let mut visited_mods = HashSet::new();
    let mut queue = vec![root_file];

    while let Some(file) = queue.pop() {
        if !visited_mods.insert(file.mod_id) {
            continue;
        }

        let dl_url = file.download_url.as_deref().ok_or_else(|| {
            anyhow!(
                "The author of '{}' disabled third-party downloads on CurseForge. Open it on CurseForge.com to download manually.",
                file.file_name
            )
        })?;

        let dest = target_dir.join(&file.file_name);
        let check = file
            .sha1()
            .map(HashCheck::Sha1)
            .unwrap_or(HashCheck::None);
        download_file(client, dl_url, &dest, check).await?;
        installed_files.push(file.file_name.clone());

        if project_type == ModrinthProjectType::Mod {
            for dep in &file.dependencies {
                // 3 = RequiredDependency
                if dep.relation_type != 3 || visited_mods.contains(&dep.mod_id) {
                    continue;
                }
                if let Ok(dep_files) = get_mod_files(
                    client,
                    api_key,
                    dep.mod_id,
                    loader_filter,
                    Some(&instance.mc_version),
                )
                .await
                {
                    if let Some(df) = dep_files.into_iter().find(|f| f.download_url.is_some()) {
                        queue.push(df);
                    }
                }
            }
        }
    }

    Ok(installed_files)
}

#[derive(Debug, Deserialize)]
struct CfPackManifest {
    name: String,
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
    #[allow(dead_code)]
    project_id: u64,
    #[serde(rename = "fileID")]
    file_id: u64,
    #[serde(default = "default_true")]
    required: bool,
}

fn default_true() -> bool {
    true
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

/// Downloads and installs a CurseForge modpack `.zip` into a new `Instance`.
/// Returns `(Instance, skipped_third_party_blocked_count)`.
pub async fn install_modpack_from_curseforge<F>(
    client: &Client,
    api_key: &str,
    storage: &Storage,
    mod_id: u64,
    title: &str,
    explicit_file: Option<CurseForgeFile>,
    concurrency: usize,
    on_progress: F,
) -> Result<(Instance, usize)>
where
    F: Fn(&str, f32) + Send + Sync + 'static,
{
    let on_progress = Arc::new(on_progress);
    on_progress("Fetching CurseForge modpack release...", 0.05);

    let pack_file = match explicit_file {
        Some(f) => f,
        None => {
            let files = get_mod_files(client, api_key, mod_id, None, None).await?;
            files
                .into_iter()
                .next()
                .ok_or_else(|| anyhow!("No modpack files found for {}", title))?
        }
    };

    let pack_url = pack_file.download_url.as_deref().ok_or_else(|| {
        anyhow!(
            "The author of '{}' disabled third-party modpack downloads on CurseForge.",
            title
        )
    })?;

    let zip_path = storage.cache_dir().join(&pack_file.file_name);
    on_progress(&format!("Downloading {}...", pack_file.file_name), 0.10);
    let check = pack_file
        .sha1()
        .map(HashCheck::Sha1)
        .unwrap_or(HashCheck::None);
    download_file(client, pack_url, &zip_path, check).await?;

    let manifest: CfPackManifest = {
        let f = fs::File::open(&zip_path)?;
        let mut archive = zip::ZipArchive::new(f)?;
        let mut entry = archive
            .by_name("manifest.json")
            .context("CurseForge modpack zip is missing manifest.json")?;
        let mut s = String::new();
        std::io::Read::read_to_string(&mut entry, &mut s)?;
        serde_json::from_str(&s)?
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
        5, // warm orange accent for CurseForge packs
    );
    if let Some(author) = manifest.author {
        instance.notes = format!("CurseForge modpack by {}", author);
    }

    let inst_dir = storage.ensure_instance_dirs(&instance.id)?;
    let mods_dir = inst_dir.join("mods");

    // Batch-resolve mod file metadata from CurseForge POST /v1/mods/files
    let required_file_ids: Vec<u64> = manifest
        .files
        .iter()
        .filter(|f| f.required)
        .map(|f| f.file_id)
        .collect();

    let mut resolved_files: HashMap<u64, CurseForgeFile> = HashMap::new();
    let key = api_key.trim();
    on_progress(
        &format!("Resolving {} mod files...", required_file_ids.len()),
        0.18,
    );
    for chunk in required_file_ids.chunks(100) {
        let payload = serde_json::json!({ "fileIds": chunk });
        let env: CfFilesEnvelope = client
            .post(format!("{}/mods/files", CURSEFORGE_API_BASE))
            .header("x-api-key", key)
            .header("Accept", "application/json")
            .json(&payload)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        for cf in env.data {
            resolved_files.insert(cf.id, cf);
        }
    }

    let mut downloadable = Vec::new();
    let mut blocked_count = 0usize;
    for fid in required_file_ids {
        if let Some(cf) = resolved_files.remove(&fid) {
            if let Some(url) = cf.download_url.clone() {
                let sha1 = cf.sha1().map(String::from);
                downloadable.push((url, mods_dir.join(&cf.file_name), sha1));
            } else {
                blocked_count += 1;
            }
        }
    }

    let total = downloadable.len().max(1);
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
                    &format!("Downloading CurseForge pack mods ({}/{})", c, total),
                    0.22 + 0.65 * (c as f32 / total as f32),
                );
                Ok(())
            }
        })
        .buffer_unordered(concurrency.clamp(4, 16))
        .collect()
        .await;

    for r in results {
        r?;
    }

    // Extract overrides directory safely
    on_progress("Extracting modpack overrides...", 0.90);
    let overrides_prefix = format!("{}/", manifest.overrides.trim_matches('/'));
    {
        let f = fs::File::open(&zip_path)?;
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
                let mut clean = std::path::PathBuf::new();
                let mut safe = true;
                for comp in Path::new(rel_str).components() {
                    match comp {
                        std::path::Component::Normal(c) => clean.push(c),
                        std::path::Component::CurDir => {}
                        _ => {
                            safe = false;
                            break;
                        }
                    }
                }
                if !safe || clean.as_os_str().is_empty() {
                    continue;
                }
                let out_path = inst_dir.join(clean);
                if let Some(parent) = out_path.parent() {
                    fs::create_dir_all(parent)?;
                }
                let mut out_file = fs::File::create(&out_path)?;
                std::io::copy(&mut entry, &mut out_file)?;
            }
        }
    }

    on_progress("CurseForge modpack installed!", 1.0);
    Ok((instance, blocked_count))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_curseforge_search_url() {
        let q = CurseForgeSearchQuery {
            query: "create mod".into(),
            project_type: ModrinthProjectType::Mod,
            loader: Some(LoaderType::NeoForge),
            mc_version: Some("1.21.1".into()),
            sort: ModrinthSort::Downloads,
            offset: 0,
            limit: 20,
        };
        let url = build_search_url(&q);
        assert!(url.contains("gameId=432"));
        assert!(url.contains("classId=6"));
        assert!(url.contains("modLoaderType=6"));
        assert!(url.contains("gameVersion=1.21.1"));
        assert!(url.contains("searchFilter=create%20mod"));
        assert!(url.contains("sortField=6"));
    }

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
}
