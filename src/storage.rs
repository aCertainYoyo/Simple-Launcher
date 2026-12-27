use crate::models::{Account, InstalledMod, Instance, LauncherSettings};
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
        fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_accounts(&self, accounts: &[Account]) -> Result<()> {
        let path = self.root.join("accounts.json");
        let data = serde_json::to_string_pretty(accounts)?;
        fs::write(&path, data)?;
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
        fs::create_dir_all(dir.join("shaderpacks"))?;
        fs::create_dir_all(dir.join("saves"))?;
        fs::create_dir_all(dir.join("config"))?;
        Ok(dir)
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
}

#[derive(Default)]
struct JarModMeta {
    id: Option<String>,
    name: Option<String>,
    version: Option<String>,
    description: Option<String>,
    authors: Vec<String>,
}

fn parse_mod_jar_metadata(jar_path: &Path) -> JarModMeta {
    let Ok(file) = fs::File::open(jar_path) else {
        return JarModMeta::default();
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return JarModMeta::default();
    };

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
                                    .or_else(|| a.get("name").and_then(|n| n.as_str()).map(String::from))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                return JarModMeta {
                    id,
                    name,
                    version,
                    description,
                    authors,
                };
            }
        }
    }

    for toml_path in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
        if let Ok(mut entry) = archive.by_name(toml_path) {
            let mut content = String::new();
            if entry.read_to_string(&mut content).is_ok() {
                if let Ok(val) = toml::from_str::<toml::Value>(&content) {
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
                        return JarModMeta {
                            id,
                            name,
                            version,
                            description,
                            authors,
                        };
                    }
                }
            }
        }
    }

    JarModMeta::default()
}
