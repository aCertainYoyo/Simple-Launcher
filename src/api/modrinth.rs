use crate::api::{download_file, HashCheck};
use crate::models::{
    Instance, LoaderType, ModrinthProject, ModrinthProjectType, ModrinthSearchResponse,
    ModrinthSort, ModrinthVersion,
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

pub const MODRINTH_API_BASE: &str = "https://api.modrinth.com/v2";

pub struct ModrinthSearchQuery {
    pub query: String,
    pub project_type: ModrinthProjectType,
    pub loader: Option<LoaderType>,
    pub mc_version: Option<String>,
    pub categories: Vec<String>,
    pub client_env: bool,
    pub server_env: bool,
    pub sort: ModrinthSort,
    pub offset: u32,
    pub limit: u32,
}

/// Builds the Modrinth `facets` JSON array string.
pub fn build_facets_json(q: &ModrinthSearchQuery) -> String {
    let mut facets: Vec<Vec<String>> = Vec::new();
    facets.push(vec![format!("project_type:{}", q.project_type.api_value())]);

    if matches!(
        q.project_type,
        ModrinthProjectType::Mod | ModrinthProjectType::Modpack
    ) {
        if let Some(loader) = q.loader {
            if let Some(slug) = loader.modrinth_slug() {
                facets.push(vec![format!("categories:{}", slug)]);
            }
        }
    }

    if let Some(ref mc) = q.mc_version {
        let trimmed = mc.trim();
        if !trimmed.is_empty() {
            facets.push(vec![format!("versions:{}", trimmed)]);
        }
    }

    for cat in &q.categories {
        let c = cat.trim().to_ascii_lowercase();
        if !c.is_empty() {
            facets.push(vec![format!("categories:{}", c)]);
        }
    }

    if q.client_env {
        facets.push(vec![
            "client_side:required".to_string(),
            "client_side:optional".to_string(),
        ]);
    }
    if q.server_env {
        facets.push(vec![
            "server_side:required".to_string(),
            "server_side:optional".to_string(),
        ]);
    }

    serde_json::to_string(&facets).unwrap_or_else(|_| "[]".to_string())
}

pub async fn search_projects(
    client: &Client,
    q: &ModrinthSearchQuery,
) -> Result<ModrinthSearchResponse> {
    let facets = build_facets_json(q);
    let url = format!(
        "{}/search?query={}&facets={}&index={}&offset={}&limit={}",
        MODRINTH_API_BASE,
        urlencoding::encode(q.query.trim()),
        urlencoding::encode(&facets),
        q.sort.api_value(),
        q.offset,
        q.limit
    );

    let resp = client
        .get(&url)
        .send()
        .await
        .context("Modrinth search request failed")?
        .error_for_status()
        .context("Modrinth search returned an error")?
        .json::<ModrinthSearchResponse>()
        .await
        .context("Failed to parse Modrinth search response")?;

    Ok(resp)
}

#[allow(dead_code)]
pub async fn get_project(client: &Client, id_or_slug: &str) -> Result<ModrinthProject> {
    let url = format!(
        "{}/project/{}",
        MODRINTH_API_BASE,
        urlencoding::encode(id_or_slug)
    );
    let proj = client
        .get(&url)
        .send()
        .await?
        .error_for_status()?
        .json::<ModrinthProject>()
        .await?;
    Ok(proj)
}

pub async fn get_project_versions(
    client: &Client,
    id_or_slug: &str,
    loader: Option<LoaderType>,
    mc_version: Option<&str>,
) -> Result<Vec<ModrinthVersion>> {
    let mut params = Vec::new();
    if let Some(l) = loader {
        if let Some(slug) = l.modrinth_slug() {
            params.push(format!(
                "loaders={}",
                urlencoding::encode(&format!("[\"{}\"]", slug))
            ));
        }
    }
    if let Some(mc) = mc_version {
        if !mc.trim().is_empty() {
            params.push(format!(
                "game_versions={}",
                urlencoding::encode(&format!("[\"{}\"]", mc.trim()))
            ));
        }
    }

    let query_str = if params.is_empty() {
        String::new()
    } else {
        format!("?{}", params.join("&"))
    };

    let url = format!(
        "{}/project/{}/version{}",
        MODRINTH_API_BASE,
        urlencoding::encode(id_or_slug),
        query_str
    );

    let versions = client
        .get(&url)
        .send()
        .await?
        .error_for_status()?
        .json::<Vec<ModrinthVersion>>()
        .await?;
    Ok(versions)
}

pub async fn get_version_by_id(client: &Client, version_id: &str) -> Result<ModrinthVersion> {
    let url = format!(
        "{}/version/{}",
        MODRINTH_API_BASE,
        urlencoding::encode(version_id)
    );
    let ver = client
        .get(&url)
        .send()
        .await?
        .error_for_status()?
        .json::<ModrinthVersion>()
        .await?;
    Ok(ver)
}

/// Installs a Modrinth project (Mod, Resource Pack, or Shader) into the target instance,
/// automatically resolving and downloading any `required` dependencies for Mods.
/// Returns the list of installed filenames.
pub async fn install_project_to_instance(
    client: &Client,
    storage: &Storage,
    instance: &Instance,
    project_id: &str,
    project_type: ModrinthProjectType,
    explicit_version: Option<ModrinthVersion>,
) -> Result<Vec<String>> {
    let target_dir = storage
        .ensure_instance_dirs(&instance.id)?
        .join(project_type.instance_subdir());
    fs::create_dir_all(&target_dir)?;

    let loader_filter = match project_type {
        ModrinthProjectType::Mod => Some(instance.loader),
        _ => None,
    };

    let root_version = match explicit_version {
        Some(v) => v,
        None => {
            let versions = get_project_versions(
                client,
                project_id,
                loader_filter,
                Some(&instance.mc_version),
            )
            .await?;
            versions.into_iter().next().ok_or_else(|| {
                anyhow!(
                    "No compatible version found for Minecraft {} ({})",
                    instance.mc_version,
                    instance.loader.display_name()
                )
            })?
        }
    };

    let mut installed_files = Vec::new();
    let mut visited_projects = HashSet::new();
    let mut queue = vec![root_version];

    while let Some(ver) = queue.pop() {
        if !visited_projects.insert(ver.project_id.clone()) {
            continue;
        }

        let primary_file = ver
            .files
            .iter()
            .find(|f| f.primary)
            .or_else(|| ver.files.first())
            .ok_or_else(|| anyhow!("Version {} has no downloadable files", ver.version_number))?;

        let dest = target_dir.join(&primary_file.filename);
        let check = primary_file
            .hashes
            .get("sha512")
            .map(|h| HashCheck::Sha512(h.as_str()))
            .or_else(|| {
                primary_file
                    .hashes
                    .get("sha1")
                    .map(|h| HashCheck::Sha1(h.as_str()))
            })
            .unwrap_or(HashCheck::None);

        download_file(client, &primary_file.url, &dest, check).await?;
        installed_files.push(primary_file.filename.clone());

        // Resolve required dependencies for mods
        if project_type == ModrinthProjectType::Mod {
            for dep in &ver.dependencies {
                if dep.dependency_type != "required" {
                    continue;
                }
                if let Some(ref dep_pid) = dep.project_id {
                    if visited_projects.contains(dep_pid) {
                        continue;
                    }
                }
                let dep_ver = if let Some(ref vid) = dep.version_id {
                    get_version_by_id(client, vid).await.ok()
                } else if let Some(ref pid) = dep.project_id {
                    get_project_versions(client, pid, loader_filter, Some(&instance.mc_version))
                        .await
                        .ok()
                        .and_then(|v| v.into_iter().next())
                } else {
                    None
                };

                if let Some(dv) = dep_ver {
                    if !visited_projects.contains(&dv.project_id) {
                        queue.push(dv);
                    }
                }
            }
        }
    }

    Ok(installed_files)
}

#[derive(Debug, Deserialize)]
struct MrpackIndex {
    name: String,
    #[serde(default)]
    summary: Option<String>,
    dependencies: HashMap<String, String>,
    files: Vec<MrpackFile>,
}

#[derive(Debug, Deserialize)]
struct MrpackFile {
    path: String,
    hashes: HashMap<String, String>,
    #[serde(default)]
    env: Option<MrpackEnv>,
    downloads: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct MrpackEnv {
    #[serde(default)]
    client: Option<String>,
}

/// Downloads and installs a Modrinth `.mrpack` modpack into a brand-new `Instance`.
pub async fn install_modpack_from_modrinth<F>(
    client: &Client,
    storage: &Storage,
    project_id: &str,
    project_title: &str,
    icon_url: Option<&str>,
    explicit_version: Option<ModrinthVersion>,
    concurrency: usize,
    on_progress: F,
) -> Result<Instance>
where
    F: Fn(&str, f32) + Send + Sync + 'static,
{
    let on_progress = Arc::new(on_progress);
    on_progress("Fetching modpack release...", 0.05);

    let version = match explicit_version {
        Some(v) => v,
        None => {
            let versions = get_project_versions(client, project_id, None, None).await?;
            versions
                .into_iter()
                .next()
                .ok_or_else(|| anyhow!("No modpack versions found for {}", project_title))?
        }
    };

    let file = version
        .files
        .iter()
        .find(|f| f.primary || f.filename.ends_with(".mrpack"))
        .or_else(|| version.files.first())
        .ok_or_else(|| anyhow!("Modpack version has no .mrpack file"))?;

    let mrpack_path = storage.cache_dir().join(&file.filename);
    on_progress(&format!("Downloading {}...", file.filename), 0.12);
    let check = file
        .hashes
        .get("sha512")
        .map(|h| HashCheck::Sha512(h.as_str()))
        .unwrap_or(HashCheck::None);
    download_file(client, &file.url, &mrpack_path, check).await?;

    let mut instance = install_local_mrpack(
        client,
        storage,
        &mrpack_path,
        Some(project_id.to_string()),
        concurrency,
        on_progress,
    )
    .await?;

    // Save the Modrinth modpack icon automatically as the instance's custom icon
    if let Some(url) = icon_url {
        if !url.is_empty() {
            if let Ok(resp) = client.get(url).send().await {
                if resp.status().is_success() {
                    if let Ok(bytes) = resp.bytes().await {
                        if let Ok(rel) = storage.save_instance_icon_bytes(&instance.id, &bytes) {
                            instance.custom_icon = Some(rel);
                        }
                    }
                }
            }
        }
    }

    Ok(instance)
}

/// Installs any local `.mrpack` archive into a new Instance.
pub async fn install_local_mrpack<F>(
    client: &Client,
    storage: &Storage,
    mrpack_path: &Path,
    modpack_project_id: Option<String>,
    concurrency: usize,
    on_progress: Arc<F>,
) -> Result<Instance>
where
    F: Fn(&str, f32) + Send + Sync + 'static,
{
    let index: MrpackIndex = {
        let f = fs::File::open(mrpack_path)?;
        let mut archive = zip::ZipArchive::new(f)?;
        let mut idx_entry = archive
            .by_name("modrinth.index.json")
            .context("Archive is missing modrinth.index.json")?;
        let mut s = String::new();
        std::io::Read::read_to_string(&mut idx_entry, &mut s)?;
        serde_json::from_str(&s)?
    };

    let mc_version = index
        .dependencies
        .get("minecraft")
        .cloned()
        .ok_or_else(|| anyhow!("Modpack does not specify a Minecraft version"))?;

    let (loader, loader_version) = if let Some(v) = index.dependencies.get("fabric-loader") {
        (LoaderType::Fabric, Some(v.clone()))
    } else if let Some(v) = index.dependencies.get("neoforge") {
        (LoaderType::NeoForge, Some(v.clone()))
    } else if let Some(v) = index.dependencies.get("forge") {
        (LoaderType::Forge, Some(v.clone()))
    } else {
        (LoaderType::Vanilla, None)
    };

    let mut instance = Instance::new(index.name.clone(), mc_version, loader, loader_version, 1);
    instance.modpack_project_id = modpack_project_id;
    if let Some(summary) = index.summary {
        instance.notes = summary;
    }

    let inst_dir = storage.ensure_instance_dirs(&instance.id)?;

    // Filter client-compatible files and validate relative paths (prevent Zip Slip)
    let mut downloads = Vec::new();
    for mf in index.files {
        if let Some(ref env) = mf.env {
            if env.client.as_deref() == Some("unsupported") {
                continue;
            }
        }
        let rel = sanitize_relative_path(&mf.path)?;
        let dest = inst_dir.join(rel);
        let sha512 = mf.hashes.get("sha512").cloned();
        let sha1 = mf.hashes.get("sha1").cloned();
        if !mf.downloads.is_empty() {
            downloads.push((mf.downloads, dest, sha512, sha1));
        }
    }

    let total = downloads.len().max(1);
    let done = Arc::new(AtomicUsize::new(0));
    let client_ref = client.clone();
    let prog_ref = on_progress.clone();

    let results: Vec<Result<()>> = stream::iter(downloads)
        .map(move |(urls, dest, sha512, sha1)| {
            let client = client_ref.clone();
            let done = done.clone();
            let prog = prog_ref.clone();
            async move {
                let check = sha512
                    .as_deref()
                    .map(HashCheck::Sha512)
                    .or_else(|| sha1.as_deref().map(HashCheck::Sha1))
                    .unwrap_or(HashCheck::None);
                let mut last_err = None;
                for url in urls {
                    match download_file(&client, &url, &dest, check).await {
                        Ok(()) => {
                            last_err = None;
                            break;
                        }
                        Err(e) => last_err = Some(e),
                    }
                }
                if let Some(e) = last_err {
                    return Err(e);
                }
                let c = done.fetch_add(1, Ordering::Relaxed) + 1;
                prog(
                    &format!("Downloading modpack files ({}/{})", c, total),
                    0.20 + 0.65 * (c as f32 / total as f32),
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

    // Extract overrides/ and client-overrides/
    on_progress("Extracting modpack overrides...", 0.90);
    {
        let f = fs::File::open(mrpack_path)?;
        let mut archive = zip::ZipArchive::new(f)?;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().to_string();
            let stripped = name
                .strip_prefix("overrides/")
                .or_else(|| name.strip_prefix("client-overrides/"));
            if let Some(rel_str) = stripped {
                if rel_str.is_empty() {
                    continue;
                }
                let rel = sanitize_relative_path(rel_str)?;
                let out_path = inst_dir.join(rel);
                if let Some(parent) = out_path.parent() {
                    fs::create_dir_all(parent)?;
                }
                let mut out_file = fs::File::create(&out_path)?;
                std::io::copy(&mut entry, &mut out_file)?;
            }
        }
    }

    on_progress("Modpack installed!", 1.0);
    Ok(instance)
}

fn sanitize_relative_path(p: &str) -> Result<std::path::PathBuf> {
    let mut clean = std::path::PathBuf::new();
    for comp in Path::new(p).components() {
        match comp {
            std::path::Component::Normal(c) => clean.push(c),
            std::path::Component::CurDir => {}
            _ => return Err(anyhow!("Unsafe path in modpack: {}", p)),
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(anyhow!("Empty relative path"));
    }
    Ok(clean)
}

#[derive(Debug, Deserialize)]
struct ModrinthProjectIconItem {
    id: String,
    #[serde(default)]
    icon_url: Option<String>,
}

/// Batch-looks up Modrinth project icon URLs for local mod/pack files by their SHA-1 hashes.
/// Returns a map of `sha1_hex -> icon_url`.
pub async fn lookup_icons_by_sha1(
    client: &Client,
    hashes: &[String],
) -> Result<HashMap<String, String>> {
    if hashes.is_empty() {
        return Ok(HashMap::new());
    }

    let body = serde_json::json!({
        "hashes": hashes,
        "algorithm": "sha1",
    });

    let versions_by_hash: HashMap<String, ModrinthVersion> = client
        .post(format!("{}/version_files", MODRINTH_API_BASE))
        .json(&body)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    if versions_by_hash.is_empty() {
        return Ok(HashMap::new());
    }

    let unique_pids: Vec<String> = versions_by_hash
        .values()
        .map(|v| v.project_id.clone())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();

    let ids_json = serde_json::to_string(&unique_pids)?;
    let url = format!(
        "{}/projects?ids={}",
        MODRINTH_API_BASE,
        urlencoding::encode(&ids_json)
    );
    let projects: Vec<ModrinthProjectIconItem> = client
        .get(&url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let pid_to_icon: HashMap<String, String> = projects
        .into_iter()
        .filter_map(|p| {
            let u = p.icon_url?.trim().to_string();
            if u.is_empty() {
                None
            } else {
                Some((p.id, u))
            }
        })
        .collect();

    let mut out = HashMap::new();
    for (hash, ver) in versions_by_hash {
        if let Some(icon_url) = pid_to_icon.get(&ver.project_id) {
            out.insert(hash, icon_url.clone());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_facets_builder() {
        let q = ModrinthSearchQuery {
            query: "sodium".into(),
            project_type: ModrinthProjectType::Mod,
            loader: Some(LoaderType::Fabric),
            mc_version: Some("1.21.1".into()),
            categories: Vec::new(),
            client_env: false,
            server_env: false,
            sort: ModrinthSort::Downloads,
            offset: 0,
            limit: 20,
        };
        assert_eq!(
            build_facets_json(&q),
            r#"[["project_type:mod"],["categories:fabric"],["versions:1.21.1"]]"#
        );
    }

    #[test]
    fn test_sanitize_blocks_traversal() {
        assert!(sanitize_relative_path("mods/sodium.jar").is_ok());
        assert!(sanitize_relative_path("../evil.exe").is_err());
    }
}
