use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LoaderType {
    Vanilla,
    Fabric,
    Forge,
    NeoForge,
}

impl LoaderType {
    pub fn display_name(&self) -> &'static str {
        match self {
            LoaderType::Vanilla => "Vanilla",
            LoaderType::Fabric => "Fabric",
            LoaderType::Forge => "Forge",
            LoaderType::NeoForge => "NeoForge",
        }
    }

    pub fn modrinth_slug(&self) -> Option<&'static str> {
        match self {
            LoaderType::Vanilla => None,
            LoaderType::Fabric => Some("fabric"),
            LoaderType::Forge => Some("forge"),
            LoaderType::NeoForge => Some("neoforge"),
        }
    }

    pub fn from_modrinth_slug(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "fabric" | "fabric-loader" => Some(LoaderType::Fabric),
            "forge" => Some(LoaderType::Forge),
            "neoforge" => Some(LoaderType::NeoForge),
            "vanilla" => Some(LoaderType::Vanilla),
            _ => None,
        }
    }

    pub fn all() -> [LoaderType; 4] {
        [
            LoaderType::Vanilla,
            LoaderType::Fabric,
            LoaderType::Forge,
            LoaderType::NeoForge,
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub mc_version: String,
    pub loader: LoaderType,
    pub loader_version: Option<String>,
    #[serde(default)]
    pub installed_version_id: Option<String>,
    pub created_at: DateTime<Utc>,
    pub last_played: Option<DateTime<Utc>>,
    #[serde(default)]
    pub play_time_secs: u64,
    #[serde(default)]
    pub icon_color_idx: usize,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub min_ram_mb: Option<u32>,
    #[serde(default)]
    pub max_ram_mb: Option<u32>,
    #[serde(default)]
    pub custom_jvm_args: Option<String>,
    #[serde(default)]
    pub custom_java_path: Option<String>,
    #[serde(default)]
    pub window_width: Option<u32>,
    #[serde(default)]
    pub window_height: Option<u32>,
    #[serde(default)]
    pub modpack_project_id: Option<String>,
}

impl Instance {
    pub fn new(
        name: String,
        mc_version: String,
        loader: LoaderType,
        loader_version: Option<String>,
        icon_color_idx: usize,
    ) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            name,
            mc_version,
            loader,
            loader_version,
            installed_version_id: None,
            created_at: Utc::now(),
            last_played: None,
            play_time_secs: 0,
            icon_color_idx,
            notes: String::new(),
            min_ram_mb: None,
            max_ram_mb: None,
            custom_jvm_args: None,
            custom_java_path: None,
            window_width: None,
            window_height: None,
            modpack_project_id: None,
        }
    }

    pub fn format_play_time(&self) -> String {
        if self.play_time_secs < 60 {
            if self.play_time_secs == 0 {
                "Never played".to_string()
            } else {
                format!("{}s played", self.play_time_secs)
            }
        } else if self.play_time_secs < 3600 {
            format!("{}m played", self.play_time_secs / 60)
        } else {
            let h = self.play_time_secs / 3600;
            let m = (self.play_time_secs % 3600) / 60;
            format!("{}h {}m played", h, m)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccountKind {
    Offline,
    Microsoft,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub username: String,
    pub uuid: String,
    pub kind: AccountKind,
    #[serde(default)]
    pub access_token: Option<String>,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub expires_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub xuid: Option<String>,
    #[serde(default)]
    pub skin_url: Option<String>,
}

impl Account {
    pub fn new_offline(username: String) -> Self {
        let uuid = offline_player_uuid(&username);
        Self {
            id: Uuid::new_v4().to_string(),
            username,
            uuid,
            kind: AccountKind::Offline,
            access_token: None,
            refresh_token: None,
            expires_at: None,
            xuid: None,
            skin_url: None,
        }
    }

    pub fn is_token_expired(&self) -> bool {
        match self.expires_at {
            Some(exp) => Utc::now() + chrono::Duration::minutes(5) >= exp,
            None => true,
        }
    }
}

pub fn offline_player_uuid(username: &str) -> String {
    use md5::{Digest, Md5};
    let mut hasher = Md5::new();
    hasher.update(format!("OfflinePlayer:{}", username).as_bytes());
    let mut bytes: [u8; 16] = hasher.finalize().into();
    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let h = hex::encode(bytes);
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LauncherSettings {
    pub min_ram_mb: u32,
    pub max_ram_mb: u32,
    pub default_jvm_args: String,
    pub window_width: u32,
    pub window_height: u32,
    pub custom_java_path: String,
    pub auto_download_java: bool,
    pub azure_client_id: String,
    #[serde(default)]
    pub curseforge_api_key: String,
    pub active_account_id: Option<String>,
    pub close_launcher_on_launch: bool,
    pub show_snapshots: bool,
    pub concurrent_downloads: usize,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default = "default_update_repo")]
    pub update_repo: String,
}

fn default_true() -> bool {
    true
}

fn default_update_repo() -> String {
    crate::updater::DEFAULT_GITHUB_REPO.to_string()
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            min_ram_mb: 1024,
            max_ram_mb: 4096,
            default_jvm_args: "-XX:+UseG1GC -XX:+UnlockExperimentalVMOptions -XX:G1NewSizePercent=20 -XX:G1ReservePercent=20 -XX:MaxGCPauseMillis=50 -XX:G1HeapRegionSize=32M".to_string(),
            window_width: 1280,
            window_height: 720,
            custom_java_path: String::new(),
            auto_download_java: true,
            azure_client_id: String::new(),
            curseforge_api_key: String::new(),
            active_account_id: None,
            close_launcher_on_launch: false,
            show_snapshots: false,
            concurrent_downloads: 12,
            auto_check_updates: true,
            update_repo: default_update_repo(),
        }
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct InstalledMod {
    pub file_name: String,
    pub path: std::path::PathBuf,
    pub enabled: bool,
    pub display_name: String,
    pub mod_id: Option<String>,
    pub version: Option<String>,
    pub description: Option<String>,
    pub authors: Vec<String>,
    pub file_size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchSource {
    Modrinth,
    CurseForge,
    Both,
}

impl SearchSource {
    pub fn display_name(&self) -> &'static str {
        match self {
            SearchSource::Modrinth => "Modrinth",
            SearchSource::CurseForge => "CurseForge",
            SearchSource::Both => "Both",
        }
    }

    pub fn all() -> [SearchSource; 3] {
        [
            SearchSource::Modrinth,
            SearchSource::CurseForge,
            SearchSource::Both,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContentProvider {
    Modrinth,
    CurseForge,
}

impl ContentProvider {
    pub fn display_name(&self) -> &'static str {
        match self {
            ContentProvider::Modrinth => "Modrinth",
            ContentProvider::CurseForge => "CurseForge",
        }
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct UnifiedSearchHit {
    pub provider: ContentProvider,
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub author: String,
    pub categories: Vec<String>,
    pub downloads: u64,
    pub icon_url: Option<String>,
    pub project_type: String,
    pub website_url: String,
}

impl UnifiedSearchHit {
    pub fn cache_key(&self) -> String {
        format!("{:?}:{}", self.provider, self.project_id)
    }

    pub fn from_modrinth(hit: ModrinthSearchHit) -> Self {
        let website_url = format!("https://modrinth.com/{}/{}", hit.project_type, hit.slug);
        Self {
            provider: ContentProvider::Modrinth,
            project_id: hit.project_id,
            slug: hit.slug,
            title: hit.title,
            description: hit.description,
            author: hit.author,
            categories: hit.categories,
            downloads: hit.downloads,
            icon_url: hit.icon_url,
            project_type: hit.project_type,
            website_url,
        }
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct UnifiedVersion {
    pub provider: ContentProvider,
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub version_number: String,
    pub version_type: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub download_blocked: bool,
    pub raw_modrinth: Option<ModrinthVersion>,
    pub raw_curseforge: Option<crate::api::curseforge::CurseForgeFile>,
}

impl UnifiedVersion {
    pub fn from_modrinth(v: ModrinthVersion) -> Self {
        Self {
            provider: ContentProvider::Modrinth,
            id: v.id.clone(),
            project_id: v.project_id.clone(),
            name: v.name.clone(),
            version_number: v.version_number.clone(),
            version_type: v.version_type.clone(),
            game_versions: v.game_versions.clone(),
            loaders: v.loaders.clone(),
            download_blocked: false,
            raw_modrinth: Some(v),
            raw_curseforge: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModrinthProjectType {
    Mod,
    Modpack,
    ResourcePack,
    Shader,
}

impl ModrinthProjectType {
    pub fn api_value(&self) -> &'static str {
        match self {
            ModrinthProjectType::Mod => "mod",
            ModrinthProjectType::Modpack => "modpack",
            ModrinthProjectType::ResourcePack => "resourcepack",
            ModrinthProjectType::Shader => "shader",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            ModrinthProjectType::Mod => "Mods",
            ModrinthProjectType::Modpack => "Modpacks",
            ModrinthProjectType::ResourcePack => "Resource Packs",
            ModrinthProjectType::Shader => "Shaders",
        }
    }

    pub fn instance_subdir(&self) -> &'static str {
        match self {
            ModrinthProjectType::Mod => "mods",
            ModrinthProjectType::Modpack => "",
            ModrinthProjectType::ResourcePack => "resourcepacks",
            ModrinthProjectType::Shader => "shaderpacks",
        }
    }

    pub fn all() -> [ModrinthProjectType; 4] {
        [
            ModrinthProjectType::Mod,
            ModrinthProjectType::Modpack,
            ModrinthProjectType::ResourcePack,
            ModrinthProjectType::Shader,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModrinthSort {
    Relevance,
    Downloads,
    Follows,
    Newest,
    Updated,
}

impl ModrinthSort {
    pub fn api_value(&self) -> &'static str {
        match self {
            ModrinthSort::Relevance => "relevance",
            ModrinthSort::Downloads => "downloads",
            ModrinthSort::Follows => "follows",
            ModrinthSort::Newest => "newest",
            ModrinthSort::Updated => "updated",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            ModrinthSort::Relevance => "Relevance",
            ModrinthSort::Downloads => "Downloads",
            ModrinthSort::Follows => "Popularity",
            ModrinthSort::Newest => "Newest",
            ModrinthSort::Updated => "Updated",
        }
    }

    pub fn all() -> [ModrinthSort; 5] {
        [
            ModrinthSort::Relevance,
            ModrinthSort::Downloads,
            ModrinthSort::Follows,
            ModrinthSort::Newest,
            ModrinthSort::Updated,
        ]
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct ModrinthSearchResponse {
    pub hits: Vec<ModrinthSearchHit>,
    pub offset: u32,
    pub limit: u32,
    pub total_hits: u32,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct ModrinthSearchHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub display_categories: Vec<String>,
    #[serde(default)]
    pub versions: Vec<String>,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub follows: u64,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub project_type: String,
    #[serde(default)]
    pub latest_version: Option<String>,
    #[serde(default)]
    pub client_side: Option<String>,
    #[serde(default)]
    pub server_side: Option<String>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct ModrinthProject {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub followers: u64,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub project_type: String,
    #[serde(default)]
    pub loaders: Vec<String>,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub wiki_url: Option<String>,
    #[serde(default)]
    pub issues_url: Option<String>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct ModrinthVersion {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub version_number: String,
    #[serde(default)]
    pub changelog: Option<String>,
    #[serde(default)]
    pub dependencies: Vec<ModrinthDependency>,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub version_type: String,
    #[serde(default)]
    pub loaders: Vec<String>,
    #[serde(default)]
    pub files: Vec<ModrinthFile>,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub date_published: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct ModrinthDependency {
    #[serde(default)]
    pub version_id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub file_name: Option<String>,
    pub dependency_type: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct ModrinthFile {
    pub hashes: HashMap<String, String>,
    pub url: String,
    pub filename: String,
    #[serde(default)]
    pub primary: bool,
    #[serde(default)]
    pub size: u64,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct MinecraftVersionSummary {
    pub id: String,
    #[serde(rename = "type")]
    pub version_type: String,
    pub url: String,
    #[serde(rename = "releaseTime")]
    pub release_time: String,
}

#[derive(Debug, Clone)]
pub struct ProgressState {
    pub active: bool,
    pub title: String,
    pub detail: String,
    pub fraction: f32,
}

impl Default for ProgressState {
    fn default() -> Self {
        Self {
            active: false,
            title: String::new(),
            detail: String::new(),
            fraction: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
    System,
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub timestamp: String,
    pub level: LogLevel,
    pub message: String,
}

impl LogEntry {
    pub fn new(level: LogLevel, message: impl Into<String>) -> Self {
        Self {
            timestamp: chrono::Local::now().format("%H:%M:%S").to_string(),
            level,
            message: message.into(),
        }
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct DeviceCodePrompt {
    pub user_code: String,
    pub verification_uri: String,
    pub message: String,
    pub device_code: String,
    pub interval: u64,
    pub expires_in: u64,
}

pub fn format_downloads(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}K", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_offline_uuid_matches_minecraft_standard() {
        let uuid = offline_player_uuid("Steve");
        assert_eq!(uuid, "5627dd98-e6be-3c21-b8a8-e92344183641");
    }

    #[test]
    fn test_format_downloads() {
        assert_eq!(format_downloads(950), "950");
        assert_eq!(format_downloads(12_400), "12.4K");
        assert_eq!(format_downloads(3_500_000), "3.5M");
    }
}
