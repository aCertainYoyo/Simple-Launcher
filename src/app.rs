use crate::api::curseforge::{self, CurseForgeSearchQuery};
use crate::api::loaders::{self, LoaderVersionOption};
use crate::api::modrinth::{self, ModrinthSearchQuery};
use crate::api::{auth, build_http_client, mojang};
use crate::launcher::{self, LaunchEvent};
use crate::models::{
    Account, ContentProvider, DeviceCodePrompt, InstalledMod, Instance, LauncherSettings,
    LoaderType, LogEntry, LogLevel, MinecraftVersionSummary, ModrinthProjectType, ModrinthSort,
    ProgressState, SearchSource, UnifiedSearchHit, UnifiedVersion,
};
use crate::storage::Storage;
use crate::ui;
use crate::ui::theme::{apply_launcher_theme, green_button, Palette};
use crate::updater::{self, UpdateInfo};
use chrono::Utc;
use eframe::egui::{self, Color32, Margin, Rounding, Stroke};
use reqwest::Client;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

pub const LOGO_PNG_BYTES: &[u8] = include_bytes!("../assets/logo.png");

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveTab {
    Home,
    InstanceDetail(String),
    Browse,
    Console,
    Accounts,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceDetailTab {
    Mods,
    Settings,
}

pub struct Toast {
    pub message: String,
    pub is_error: bool,
    pub created_at: std::time::Instant,
}

pub enum AppMessage {
    McVersionsLoaded(Result<Vec<MinecraftVersionSummary>, String>),
    LoaderVersionsLoaded {
        mc_version: String,
        loader: LoaderType,
        result: Result<Vec<LoaderVersionOption>, String>,
    },
    UnifiedSearchDone {
        append: bool,
        hits: Vec<UnifiedSearchHit>,
        total_hits: u32,
        next_modrinth_offset: u32,
        next_cf_offset: u32,
        error: Option<String>,
    },
    UnifiedVersionsLoaded {
        cache_key: String,
        result: Result<Vec<UnifiedVersion>, String>,
    },
    ModrinthInstallFinished {
        cache_key: String,
        instance_id: String,
        title: String,
        result: Result<Vec<String>, String>,
    },
    ModpackInstallProgress {
        title: String,
        detail: String,
        fraction: f32,
    },
    ModpackInstallFinished {
        cache_key: String,
        blocked_count: usize,
        result: Result<Instance, String>,
    },
    IconLoaded {
        url: String,
        rgba: Vec<u8>,
        width: usize,
        height: usize,
    },
    MsDeviceCodeReady(Result<DeviceCodePrompt, String>),
    MsLoginFinished(Result<Account, String>),
    Launch(LaunchEvent),
    UpdateCheckFinished {
        manual: bool,
        result: Result<Option<UpdateInfo>, String>,
    },
    UpdateApplyProgress {
        detail: String,
        fraction: f32,
    },
    UpdateApplyFinished(Result<(), String>),
}

pub struct SimpleLauncherApp {
    pub runtime: Arc<tokio::runtime::Runtime>,
    pub http: Client,
    pub storage: Storage,

    pub tx: Sender<AppMessage>,
    pub rx: Receiver<AppMessage>,

    pub logo_texture: Option<egui::TextureHandle>,

    pub active_tab: ActiveTab,
    pub instances: Vec<Instance>,
    pub accounts: Vec<Account>,
    pub settings: LauncherSettings,

    // Home UI
    pub home_search: String,
    pub home_loader_filter: Option<LoaderType>,
    pub show_create_modal: bool,
    pub create_name: String,
    pub create_loader: LoaderType,
    pub create_mc_version: String,
    pub create_loader_version: String,
    pub create_loader_versions: Vec<LoaderVersionOption>,
    pub create_loader_versions_loading: bool,
    pub create_color_idx: usize,

    // Mojang manifest cache
    pub mc_versions: Vec<MinecraftVersionSummary>,
    pub mc_versions_loading: bool,

    // Instance detail UI
    pub detail_tab: InstanceDetailTab,
    pub detail_mods: Vec<InstalledMod>,
    pub detail_mod_search: String,
    pub confirm_delete_instance_id: Option<String>,

    // Browse (Modrinth + CurseForge) UI
    pub search_source: SearchSource,
    pub cf_key_draft: String,
    pub modrinth_type: ModrinthProjectType,
    pub modrinth_query: String,
    pub modrinth_sort: ModrinthSort,
    pub modrinth_loader_filter: Option<LoaderType>,
    pub modrinth_mc_version_filter: String,
    pub modrinth_target_instance_id: Option<String>,
    pub modrinth_hits: Vec<UnifiedSearchHit>,
    pub modrinth_total_hits: u32,
    pub modrinth_offset: u32,
    pub cf_offset: u32,
    pub modrinth_loading: bool,
    pub modrinth_error: Option<String>,
    pub installing_modrinth_ids: HashSet<String>,

    pub modrinth_inspect_hit: Option<UnifiedSearchHit>,
    pub modrinth_inspect_versions: Vec<UnifiedVersion>,
    pub modrinth_inspect_loading: bool,

    // Icon texture cache
    pub icon_textures: HashMap<String, egui::TextureHandle>,
    pub icon_in_flight: HashSet<String>,

    // Accounts UI
    pub new_offline_username: String,
    pub ms_device_code: Option<DeviceCodePrompt>,
    pub ms_login_in_progress: bool,
    pub ms_cancel_flag: Option<Arc<AtomicBool>>,

    // Settings UI
    pub detected_javas: Vec<(String, PathBuf)>,

    // Auto-updater state
    pub update_checking: bool,
    pub available_update: Option<UpdateInfo>,
    pub update_dismissed: bool,
    pub update_status_text: Option<String>,
    pub show_update_notes_modal: bool,

    // Console & Running process
    pub logs: Vec<LogEntry>,
    pub console_filter: String,
    pub console_auto_scroll: bool,
    pub running_instance_id: Option<String>,
    pub kill_game_tx: Option<tokio::sync::oneshot::Sender<()>>,

    // Global progress bar & toasts
    pub progress: ProgressState,
    pub toasts: Vec<Toast>,
}

impl SimpleLauncherApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_launcher_theme(&cc.egui_ctx);

        let logo_texture = image::load_from_memory(LOGO_PNG_BYTES).ok().map(|img| {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            let color_img =
                egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba.into_raw());
            cc.egui_ctx
                .load_texture("simple_launcher_logo", color_img, egui::TextureOptions::LINEAR)
        });

        let runtime = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("Failed to create Tokio runtime"),
        );
        let http = build_http_client().expect("Failed to build HTTP client");
        let storage = Storage::new().expect("Failed to initialize launcher storage");

        let instances = storage.load_instances();
        let mut accounts = storage.load_accounts();
        let mut settings = storage.load_settings();

        if settings.active_account_id.is_none() {
            if let Some(first) = accounts.first() {
                settings.active_account_id = Some(first.id.clone());
            }
        }
        if accounts.is_empty() {
            let default_acc = Account::new_offline("Player".to_string());
            settings.active_account_id = Some(default_acc.id.clone());
            accounts.push(default_acc);
            let _ = storage.save_accounts(&accounts);
            let _ = storage.save_settings(&settings);
        }

        let detected_javas = mojang::detect_java_installations(&storage);
        let (tx, rx) = mpsc::channel();

        let first_inst_id = instances.first().map(|i| i.id.clone());
        let first_inst_loader = instances
            .first()
            .and_then(|i| (i.loader != LoaderType::Vanilla).then_some(i.loader));
        let first_inst_mc = instances
            .first()
            .map(|i| i.mc_version.clone())
            .unwrap_or_default();

        let should_auto_check = settings.auto_check_updates;

        let mut app = Self {
            runtime,
            http,
            storage,
            tx,
            rx,
            logo_texture,
            active_tab: ActiveTab::Home,
            instances,
            accounts,
            settings,
            home_search: String::new(),
            home_loader_filter: None,
            show_create_modal: false,
            create_name: String::new(),
            create_loader: LoaderType::Fabric,
            create_mc_version: String::new(),
            create_loader_version: String::new(),
            create_loader_versions: Vec::new(),
            create_loader_versions_loading: false,
            create_color_idx: 0,
            mc_versions: Vec::new(),
            mc_versions_loading: false,
            detail_tab: InstanceDetailTab::Mods,
            detail_mods: Vec::new(),
            detail_mod_search: String::new(),
            confirm_delete_instance_id: None,
            search_source: SearchSource::Modrinth,
            cf_key_draft: String::new(),
            modrinth_type: ModrinthProjectType::Mod,
            modrinth_query: String::new(),
            modrinth_sort: ModrinthSort::Downloads,
            modrinth_loader_filter: first_inst_loader,
            modrinth_mc_version_filter: first_inst_mc,
            modrinth_target_instance_id: first_inst_id,
            modrinth_hits: Vec::new(),
            modrinth_total_hits: 0,
            modrinth_offset: 0,
            cf_offset: 0,
            modrinth_loading: false,
            modrinth_error: None,
            installing_modrinth_ids: HashSet::new(),
            modrinth_inspect_hit: None,
            modrinth_inspect_versions: Vec::new(),
            modrinth_inspect_loading: false,
            icon_textures: HashMap::new(),
            icon_in_flight: HashSet::new(),
            new_offline_username: String::new(),
            ms_device_code: None,
            ms_login_in_progress: false,
            ms_cancel_flag: None,
            detected_javas,
            update_checking: false,
            available_update: None,
            update_dismissed: false,
            update_status_text: None,
            show_update_notes_modal: false,
            logs: vec![LogEntry::new(
                LogLevel::System,
                format!("Simple Launcher v{} started.", updater::APP_VERSION),
            )],
            console_filter: String::new(),
            console_auto_scroll: true,
            running_instance_id: None,
            kill_game_tx: None,
            progress: ProgressState::default(),
            toasts: Vec::new(),
        };

        app.fetch_mc_versions();
        if should_auto_check {
            app.check_for_updates(false);
        }
        app
    }

    pub fn active_account(&self) -> Option<&Account> {
        self.settings
            .active_account_id
            .as_ref()
            .and_then(|id| self.accounts.iter().find(|a| &a.id == id))
            .or_else(|| self.accounts.first())
    }

    pub fn push_toast(&mut self, message: impl Into<String>, is_error: bool) {
        self.toasts.push(Toast {
            message: message.into(),
            is_error,
            created_at: std::time::Instant::now(),
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    pub fn push_log(&mut self, level: LogLevel, message: impl Into<String>) {
        self.logs.push(LogEntry::new(level, message));
        if self.logs.len() > 4000 {
            self.logs.drain(0..500);
        }
    }

    pub fn check_for_updates(&mut self, manual: bool) {
        if self.update_checking {
            return;
        }
        self.update_checking = true;
        if manual {
            self.update_status_text = None;
        }
        let client = self.http.clone();
        let repo = self.settings.update_repo.clone();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let res = updater::check_for_update(&client, &repo)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(AppMessage::UpdateCheckFinished { manual, result: res });
        });
    }

    pub fn start_apply_update(&mut self, info: UpdateInfo) {
        if self.progress.active {
            return;
        }
        self.progress = ProgressState {
            active: true,
            title: format!("Updating to v{}", info.version),
            detail: "Starting download...".to_string(),
            fraction: 0.05,
        };
        let client = self.http.clone();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let tx_p = tx.clone();
            let res = updater::download_and_stage_update(&client, &info, move |detail, frac| {
                let _ = tx_p.send(AppMessage::UpdateApplyProgress {
                    detail: detail.to_string(),
                    fraction: frac,
                });
            })
            .await
            .map_err(|e| e.to_string());
            let _ = tx.send(AppMessage::UpdateApplyFinished(res));
        });
    }

    pub fn fetch_mc_versions(&mut self) {
        if self.mc_versions_loading {
            return;
        }
        self.mc_versions_loading = true;
        let client = self.http.clone();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let res = mojang::fetch_version_manifest(&client)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(AppMessage::McVersionsLoaded(res));
        });
    }

    pub fn open_create_modal(&mut self) {
        self.show_create_modal = true;
        self.create_name.clear();
        self.create_color_idx = self.instances.len() % Palette::INSTANCE_COLORS.len();
        if self.mc_versions.is_empty() && !self.mc_versions_loading {
            self.fetch_mc_versions();
        }
        if self.create_mc_version.is_empty() {
            if let Some(latest_rel) = self
                .mc_versions
                .iter()
                .find(|v| v.version_type == "release")
            {
                self.create_mc_version = latest_rel.id.clone();
            }
        }
        if !self.create_mc_version.is_empty() {
            self.refresh_create_loader_versions();
        }
    }

    pub fn refresh_create_loader_versions(&mut self) {
        self.create_loader_versions.clear();
        self.create_loader_version.clear();
        if self.create_loader == LoaderType::Vanilla || self.create_mc_version.is_empty() {
            self.create_loader_versions_loading = false;
            return;
        }
        self.create_loader_versions_loading = true;
        let client = self.http.clone();
        let loader = self.create_loader;
        let mc_version = self.create_mc_version.clone();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let res = loaders::fetch_loader_versions(&client, loader, &mc_version)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(AppMessage::LoaderVersionsLoaded {
                mc_version,
                loader,
                result: res,
            });
        });
    }

    pub fn confirm_create_instance(&mut self) {
        let name = if self.create_name.trim().is_empty() {
            format!(
                "{} {}",
                self.create_loader.display_name(),
                self.create_mc_version
            )
        } else {
            self.create_name.trim().to_string()
        };
        let loader_ver = if self.create_loader == LoaderType::Vanilla {
            None
        } else {
            Some(self.create_loader_version.clone())
        };
        let inst = Instance::new(
            name.clone(),
            self.create_mc_version.clone(),
            self.create_loader,
            loader_ver,
            self.create_color_idx,
        );
        let _ = self.storage.ensure_instance_dirs(&inst.id);
        let new_id = inst.id.clone();
        self.instances.insert(0, inst);
        let _ = self.storage.save_instances(&self.instances);
        if self.modrinth_target_instance_id.is_none() {
            self.select_modrinth_target_instance(&new_id);
        }
        self.show_create_modal = false;
        self.push_toast(format!("Created '{}'.", name), false);
    }

    pub fn open_instance_detail(&mut self, instance_id: &str) {
        self.detail_tab = InstanceDetailTab::Mods;
        self.detail_mod_search.clear();
        self.confirm_delete_instance_id = None;
        self.detail_mods = self.storage.scan_instance_mods(instance_id);
        self.active_tab = ActiveTab::InstanceDetail(instance_id.to_string());
    }

    pub fn delete_instance(&mut self, instance_id: &str) {
        self.instances.retain(|i| i.id != instance_id);
        let _ = self.storage.save_instances(&self.instances);
        let _ = self.storage.delete_instance_files(instance_id);
        if self.modrinth_target_instance_id.as_deref() == Some(instance_id) {
            self.modrinth_target_instance_id = self.instances.first().map(|i| i.id.clone());
        }
        self.confirm_delete_instance_id = None;
        self.active_tab = ActiveTab::Home;
        self.push_toast("Instance deleted.", false);
    }

    pub fn select_modrinth_target_instance(&mut self, instance_id: &str) {
        self.modrinth_target_instance_id = Some(instance_id.to_string());
        if let Some(inst) = self.instances.iter().find(|i| i.id == instance_id) {
            self.modrinth_mc_version_filter = inst.mc_version.clone();
            self.modrinth_loader_filter = (inst.loader != LoaderType::Vanilla).then_some(inst.loader);
        }
    }

    pub fn open_modrinth_for_instance(&mut self, instance_id: &str) {
        self.modrinth_type = ModrinthProjectType::Mod;
        self.select_modrinth_target_instance(instance_id);
        self.active_tab = ActiveTab::Browse;
        self.trigger_modrinth_search(true);
    }

    pub fn trigger_modrinth_search(&mut self, reset: bool) {
        if reset {
            self.modrinth_offset = 0;
            self.cf_offset = 0;
            self.modrinth_hits.clear();
            self.modrinth_loading = true;
        }
        self.modrinth_error = None;

        let source = self.search_source;
        let query = self.modrinth_query.clone();
        let project_type = self.modrinth_type;
        let loader = self.modrinth_loader_filter;
        let mc_version = (!self.modrinth_mc_version_filter.trim().is_empty())
            .then(|| self.modrinth_mc_version_filter.clone());
        let sort = self.modrinth_sort;
        let mr_offset = self.modrinth_offset;
        let cf_offset = self.cf_offset;
        let cf_key = self.settings.curseforge_api_key.clone();
        let client = self.http.clone();
        let tx = self.tx.clone();
        let append = !reset;

        self.runtime.spawn(async move {
            let page_limit = if source == SearchSource::Both { 12 } else { 20 };

            let (mr_res, cf_res) = match source {
                SearchSource::Modrinth => {
                    let q = ModrinthSearchQuery {
                        query,
                        project_type,
                        loader,
                        mc_version,
                        sort,
                        offset: mr_offset,
                        limit: page_limit,
                    };
                    (Some(modrinth::search_projects(&client, &q).await), None)
                }
                SearchSource::CurseForge => {
                    let q = CurseForgeSearchQuery {
                        query,
                        project_type,
                        loader,
                        mc_version,
                        sort,
                        offset: cf_offset,
                        limit: page_limit,
                    };
                    (None, Some(curseforge::search_projects(&client, &cf_key, &q).await))
                }
                SearchSource::Both => {
                    let mq = ModrinthSearchQuery {
                        query: query.clone(),
                        project_type,
                        loader,
                        mc_version: mc_version.clone(),
                        sort,
                        offset: mr_offset,
                        limit: page_limit,
                    };
                    let cq = CurseForgeSearchQuery {
                        query,
                        project_type,
                        loader,
                        mc_version,
                        sort,
                        offset: cf_offset,
                        limit: page_limit,
                    };
                    let cf_fut = async {
                        if cf_key.trim().is_empty() {
                            Err(anyhow::anyhow!("CurseForge API key not set"))
                        } else {
                            curseforge::search_projects(&client, &cf_key, &cq).await
                        }
                    };
                    let (m, c) = tokio::join!(modrinth::search_projects(&client, &mq), cf_fut);
                    (Some(m), Some(c))
                }
            };

            let mut hits: Vec<UnifiedSearchHit> = Vec::new();
            let mut total_hits: u32 = 0;
            let mut next_mr = mr_offset;
            let mut next_cf = cf_offset;
            let mut errors: Vec<String> = Vec::new();
            let mut mr_list = Vec::new();
            let mut cf_list = Vec::new();

            if let Some(res) = mr_res {
                match res {
                    Ok(resp) => {
                        total_hits = total_hits.saturating_add(resp.total_hits);
                        next_mr = resp.offset + resp.hits.len() as u32;
                        mr_list = resp
                            .hits
                            .into_iter()
                            .map(UnifiedSearchHit::from_modrinth)
                            .collect();
                    }
                    Err(e) => errors.push(format!("Modrinth: {}", e)),
                }
            }

            if let Some(res) = cf_res {
                match res {
                    Ok(resp) => {
                        total_hits = total_hits.saturating_add(resp.total_hits);
                        next_cf = cf_offset + resp.hits.len() as u32;
                        cf_list = resp.hits;
                    }
                    Err(e) => {
                        if !(source == SearchSource::Both && cf_key.trim().is_empty()) {
                            errors.push(format!("CurseForge: {}", e));
                        }
                    }
                }
            }

            if !mr_list.is_empty() && !cf_list.is_empty() {
                if sort == ModrinthSort::Downloads {
                    hits.extend(mr_list);
                    hits.extend(cf_list);
                    hits.sort_by(|a, b| b.downloads.cmp(&a.downloads));
                } else {
                    let mut m_it = mr_list.into_iter();
                    let mut c_it = cf_list.into_iter();
                    loop {
                        match (m_it.next(), c_it.next()) {
                            (Some(m), Some(c)) => {
                                hits.push(m);
                                hits.push(c);
                            }
                            (Some(m), None) => hits.push(m),
                            (None, Some(c)) => hits.push(c),
                            (None, None) => break,
                        }
                    }
                }
            } else {
                hits.extend(mr_list);
                hits.extend(cf_list);
            }

            let error = if errors.is_empty() {
                None
            } else {
                Some(errors.join("  |  "))
            };

            let _ = tx.send(AppMessage::UnifiedSearchDone {
                append,
                hits,
                total_hits,
                next_modrinth_offset: next_mr,
                next_cf_offset: next_cf,
                error,
            });
        });
    }

    pub fn open_versions_modal(&mut self, hit: UnifiedSearchHit) {
        let cache_key = hit.cache_key();
        let project_id = hit.project_id.clone();
        let provider = hit.provider;
        let loader = match self.modrinth_type {
            ModrinthProjectType::Mod | ModrinthProjectType::Modpack => self.modrinth_loader_filter,
            _ => None,
        };
        let mc_ver = (!self.modrinth_mc_version_filter.trim().is_empty())
            .then(|| self.modrinth_mc_version_filter.clone());

        self.modrinth_inspect_hit = Some(hit);
        self.modrinth_inspect_versions.clear();
        self.modrinth_inspect_loading = true;

        let client = self.http.clone();
        let cf_key = self.settings.curseforge_api_key.clone();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let res: Result<Vec<UnifiedVersion>, String> = match provider {
                ContentProvider::Modrinth => {
                    modrinth::get_project_versions(&client, &project_id, loader, mc_ver.as_deref())
                        .await
                        .map(|v| v.into_iter().map(UnifiedVersion::from_modrinth).collect())
                        .map_err(|e| e.to_string())
                }
                ContentProvider::CurseForge => match project_id.parse::<u64>() {
                    Ok(mod_id) => curseforge::get_mod_files(
                        &client,
                        &cf_key,
                        mod_id,
                        loader,
                        mc_ver.as_deref(),
                    )
                    .await
                    .map(|v| v.into_iter().map(|f| f.into_unified()).collect())
                    .map_err(|e| e.to_string()),
                    Err(_) => Err("Invalid CurseForge mod ID".to_string()),
                },
            };
            let _ = tx.send(AppMessage::UnifiedVersionsLoaded {
                cache_key,
                result: res,
            });
        });
    }

    pub fn quick_install_hit(&mut self, hit: UnifiedSearchHit) {
        if self.modrinth_type == ModrinthProjectType::Modpack {
            self.start_modpack_install(hit, None);
        } else {
            self.start_project_install(hit, None);
        }
    }

    pub fn install_specific_version(&mut self, hit: UnifiedSearchHit, ver: UnifiedVersion) {
        if self.modrinth_type == ModrinthProjectType::Modpack {
            self.start_modpack_install(hit, Some(ver));
        } else {
            self.start_project_install(hit, Some(ver));
        }
    }

    fn start_project_install(
        &mut self,
        hit: UnifiedSearchHit,
        explicit_ver: Option<UnifiedVersion>,
    ) {
        let Some(inst) = self
            .modrinth_target_instance_id
            .as_ref()
            .and_then(|id| self.instances.iter().find(|i| &i.id == id))
            .cloned()
        else {
            self.push_toast("Create or select an instance first.", true);
            return;
        };

        let cache_key = hit.cache_key();
        let pid = hit.project_id.clone();
        let provider = hit.provider;
        let title = hit.title.clone();
        let ptype = self.modrinth_type;
        self.installing_modrinth_ids.insert(cache_key.clone());
        self.push_log(
            LogLevel::System,
            format!("Installing '{}' ({}) into '{}'...", title, provider.display_name(), inst.name),
        );

        let client = self.http.clone();
        let cf_key = self.settings.curseforge_api_key.clone();
        let storage = self.storage.clone();
        let tx = self.tx.clone();
        let inst_id = inst.id.clone();

        self.runtime.spawn(async move {
            let res = match provider {
                ContentProvider::Modrinth => {
                    let raw_mr = explicit_ver.and_then(|v| v.raw_modrinth);
                    modrinth::install_project_to_instance(
                        &client,
                        &storage,
                        &inst,
                        &pid,
                        ptype,
                        raw_mr,
                    )
                    .await
                    .map_err(|e| e.to_string())
                }
                ContentProvider::CurseForge => match pid.parse::<u64>() {
                    Ok(mod_id) => {
                        let raw_cf = explicit_ver.and_then(|v| v.raw_curseforge);
                        curseforge::install_project_to_instance(
                            &client,
                            &cf_key,
                            &storage,
                            &inst,
                            mod_id,
                            ptype,
                            raw_cf,
                        )
                        .await
                        .map_err(|e| e.to_string())
                    }
                    Err(_) => Err("Invalid CurseForge project ID".to_string()),
                },
            };
            let _ = tx.send(AppMessage::ModrinthInstallFinished {
                cache_key,
                instance_id: inst_id,
                title,
                result: res,
            });
        });
    }

    fn start_modpack_install(
        &mut self,
        hit: UnifiedSearchHit,
        explicit_ver: Option<UnifiedVersion>,
    ) {
        let cache_key = hit.cache_key();
        let pid = hit.project_id.clone();
        let provider = hit.provider;
        let title = hit.title.clone();
        self.installing_modrinth_ids.insert(cache_key.clone());
        self.progress = ProgressState {
            active: true,
            title: format!("Installing {}", title),
            detail: "Starting download...".to_string(),
            fraction: 0.05,
        };
        self.push_log(
            LogLevel::System,
            format!("Downloading {} modpack '{}'...", provider.display_name(), title),
        );

        let client = self.http.clone();
        let cf_key = self.settings.curseforge_api_key.clone();
        let storage = self.storage.clone();
        let concurrency = self.settings.concurrent_downloads;
        let tx = self.tx.clone();

        self.runtime.spawn(async move {
            let tx_prog = tx.clone();
            let title_prog = format!("Installing {}", title);
            let prog_fn = move |detail: &str, frac: f32| {
                let _ = tx_prog.send(AppMessage::ModpackInstallProgress {
                    title: title_prog.clone(),
                    detail: detail.to_string(),
                    fraction: frac,
                });
            };

            match provider {
                ContentProvider::Modrinth => {
                    let raw_mr = explicit_ver.and_then(|v| v.raw_modrinth);
                    let res = modrinth::install_modpack_from_modrinth(
                        &client,
                        &storage,
                        &pid,
                        &title,
                        raw_mr,
                        concurrency,
                        prog_fn,
                    )
                    .await
                    .map_err(|e| e.to_string());
                    let _ = tx.send(AppMessage::ModpackInstallFinished {
                        cache_key,
                        blocked_count: 0,
                        result: res,
                    });
                }
                ContentProvider::CurseForge => match pid.parse::<u64>() {
                    Ok(mod_id) => {
                        let raw_cf = explicit_ver.and_then(|v| v.raw_curseforge);
                        match curseforge::install_modpack_from_curseforge(
                            &client,
                            &cf_key,
                            &storage,
                            mod_id,
                            &title,
                            raw_cf,
                            concurrency,
                            prog_fn,
                        )
                        .await
                        {
                            Ok((inst, blocked)) => {
                                let _ = tx.send(AppMessage::ModpackInstallFinished {
                                    cache_key,
                                    blocked_count: blocked,
                                    result: Ok(inst),
                                });
                            }
                            Err(e) => {
                                let _ = tx.send(AppMessage::ModpackInstallFinished {
                                    cache_key,
                                    blocked_count: 0,
                                    result: Err(e.to_string()),
                                });
                            }
                        }
                    }
                    Err(_) => {
                        let _ = tx.send(AppMessage::ModpackInstallFinished {
                            cache_key,
                            blocked_count: 0,
                            result: Err("Invalid CurseForge modpack ID".to_string()),
                        });
                    }
                },
            }
        });
    }

    pub fn import_local_mrpack_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Modrinth Modpack", &["mrpack"])
            .pick_file()
        else {
            return;
        };

        let file_label = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "modpack.mrpack".to_string());

        self.progress = ProgressState {
            active: true,
            title: format!("Importing {}", file_label),
            detail: "Reading modpack...".to_string(),
            fraction: 0.05,
        };

        let client = self.http.clone();
        let storage = self.storage.clone();
        let concurrency = self.settings.concurrent_downloads;
        let tx = self.tx.clone();

        self.runtime.spawn(async move {
            let tx_prog = tx.clone();
            let title_prog = format!("Importing {}", file_label);
            let prog_cb = Arc::new(move |detail: &str, frac: f32| {
                let _ = tx_prog.send(AppMessage::ModpackInstallProgress {
                    title: title_prog.clone(),
                    detail: detail.to_string(),
                    fraction: frac,
                });
            });
            let res = modrinth::install_local_mrpack(
                &client,
                &storage,
                &path,
                None,
                concurrency,
                prog_cb,
            )
            .await
            .map_err(|e| e.to_string());
            let _ = tx.send(AppMessage::ModpackInstallFinished {
                cache_key: "local-mrpack".to_string(),
                blocked_count: 0,
                result: res,
            });
        });
    }

    pub fn ensure_icon_requested(&mut self, url: &str) {
        if self.icon_textures.contains_key(url) || self.icon_in_flight.contains(url) {
            return;
        }
        self.icon_in_flight.insert(url.to_string());
        let url_owned = url.to_string();
        let client = self.http.clone();
        let tx = self.tx.clone();

        self.runtime.spawn(async move {
            if let Ok(resp) = client.get(&url_owned).send().await {
                if resp.status().is_success() {
                    if let Ok(bytes) = resp.bytes().await {
                        if let Ok(img) = image::load_from_memory(&bytes) {
                            let resized = img.resize_to_fill(
                                96,
                                96,
                                image::imageops::FilterType::Triangle,
                            );
                            let rgba = resized.to_rgba8();
                            let (w, h) = rgba.dimensions();
                            let _ = tx.send(AppMessage::IconLoaded {
                                url: url_owned,
                                rgba: rgba.into_raw(),
                                width: w as usize,
                                height: h as usize,
                            });
                        }
                    }
                }
            }
        });
    }

    pub fn add_offline_account(&mut self) {
        let name = self.new_offline_username.trim().to_string();
        if name.len() < 2 || name.len() > 24 {
            self.push_toast("Username must be 2–24 characters.", true);
            return;
        }
        let acc = Account::new_offline(name.clone());
        let id = acc.id.clone();
        self.accounts.push(acc);
        self.settings.active_account_id = Some(id);
        let _ = self.storage.save_accounts(&self.accounts);
        let _ = self.storage.save_settings(&self.settings);
        self.new_offline_username.clear();
        self.push_toast(format!("Added '{}'.", name), false);
    }

    pub fn remove_account(&mut self, id: &str) {
        self.accounts.retain(|a| a.id != id);
        if self.settings.active_account_id.as_deref() == Some(id) {
            self.settings.active_account_id = self.accounts.first().map(|a| a.id.clone());
        }
        let _ = self.storage.save_accounts(&self.accounts);
        let _ = self.storage.save_settings(&self.settings);
        self.push_toast("Account removed.", false);
    }

    pub fn start_microsoft_login(&mut self) {
        if self.ms_login_in_progress {
            return;
        }
        self.ms_login_in_progress = true;
        self.ms_device_code = None;
        let cancel = Arc::new(AtomicBool::new(false));
        self.ms_cancel_flag = Some(cancel.clone());

        let client = self.http.clone();
        let client_id = self.settings.azure_client_id.clone();
        let tx = self.tx.clone();

        self.runtime.spawn(async move {
            match auth::start_device_code_flow(&client, &client_id).await {
                Ok(prompt) => {
                    let _ = tx.send(AppMessage::MsDeviceCodeReady(Ok(prompt.clone())));
                    let res = auth::poll_and_complete_microsoft_login(
                        &client,
                        &client_id,
                        &prompt,
                        cancel,
                    )
                    .await
                    .map_err(|e| e.to_string());
                    let _ = tx.send(AppMessage::MsLoginFinished(res));
                }
                Err(e) => {
                    let _ = tx.send(AppMessage::MsDeviceCodeReady(Err(e.to_string())));
                }
            }
        });
    }

    pub fn cancel_microsoft_login(&mut self) {
        if let Some(ref flag) = self.ms_cancel_flag {
            flag.store(true, Ordering::Relaxed);
        }
        self.ms_device_code = None;
        self.ms_login_in_progress = false;
    }

    pub fn refresh_detected_javas(&mut self) {
        self.detected_javas = mojang::detect_java_installations(&self.storage);
        self.push_toast(
            format!("Found {} Java installation(s).", self.detected_javas.len()),
            false,
        );
    }

    pub fn launch_instance(&mut self, instance_id: &str) {
        if self.progress.active || self.running_instance_id.is_some() {
            return;
        }
        let Some(instance) = self.instances.iter().find(|i| i.id == instance_id).cloned() else {
            return;
        };
        let Some(account) = self.active_account().cloned() else {
            self.push_toast("Add an account first.", true);
            self.active_tab = ActiveTab::Accounts;
            return;
        };

        self.progress = ProgressState {
            active: true,
            title: format!("Launching {}", instance.name),
            detail: "Preparing files...".to_string(),
            fraction: 0.02,
        };
        self.push_log(
            LogLevel::System,
            format!(
                "Launching '{}' (MC {} · {}) as {}",
                instance.name,
                instance.mc_version,
                instance.loader.display_name(),
                account.username
            ),
        );

        let (kill_tx, kill_rx) = tokio::sync::oneshot::channel();
        self.kill_game_tx = Some(kill_tx);

        let client = self.http.clone();
        let storage = self.storage.clone();
        let settings = self.settings.clone();
        let tx = self.tx.clone();

        self.runtime.spawn(async move {
            let emit = Arc::new(move |ev: LaunchEvent| {
                let _ = tx.send(AppMessage::Launch(ev));
            });

            match launcher::prepare_launch(
                &client,
                &storage,
                &instance,
                &account,
                &settings,
                {
                    let emit = emit.clone();
                    move |ev| emit(ev)
                },
            )
            .await
            {
                Ok(prepared) => {
                    emit(LaunchEvent::Log {
                        level: LogLevel::System,
                        message: format!("Starting {}...", prepared.version_id),
                    });
                    match launcher::spawn_game_process(&prepared) {
                        Ok(child) => {
                            let pid = child.id().unwrap_or(0);
                            emit(LaunchEvent::ProcessStarted {
                                instance_id: instance.id.clone(),
                                pid,
                            });
                            launcher::monitor_game_process(
                                instance.id.clone(),
                                child,
                                std::time::Instant::now(),
                                emit,
                                kill_rx,
                            )
                            .await;
                        }
                        Err(e) => {
                            emit(LaunchEvent::Failed(format!("Failed to start game: {}", e)));
                        }
                    }
                }
                Err(e) => {
                    emit(LaunchEvent::Failed(format!("{:#}", e)));
                }
            }
        });
    }

    pub fn stop_running_game(&mut self) {
        if let Some(tx) = self.kill_game_tx.take() {
            let _ = tx.send(());
        }
    }

    fn process_messages(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                AppMessage::McVersionsLoaded(res) => {
                    self.mc_versions_loading = false;
                    match res {
                        Ok(list) => {
                            self.mc_versions = list;
                            if self.create_mc_version.is_empty() {
                                if let Some(rel) =
                                    self.mc_versions.iter().find(|v| v.version_type == "release")
                                {
                                    self.create_mc_version = rel.id.clone();
                                    if self.show_create_modal {
                                        self.refresh_create_loader_versions();
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            self.push_toast(format!("Failed to load versions: {}", e), true);
                        }
                    }
                }
                AppMessage::LoaderVersionsLoaded {
                    mc_version,
                    loader,
                    result,
                } => {
                    if mc_version == self.create_mc_version && loader == self.create_loader {
                        self.create_loader_versions_loading = false;
                        match result {
                            Ok(opts) => {
                                if let Some(first) = opts.first() {
                                    self.create_loader_version = first.version.clone();
                                }
                                self.create_loader_versions = opts;
                            }
                            Err(e) => {
                                self.push_toast(
                                    format!("Could not load {} versions: {}", loader.display_name(), e),
                                    true,
                                );
                            }
                        }
                    }
                }
                AppMessage::UnifiedSearchDone {
                    append,
                    hits,
                    total_hits,
                    next_modrinth_offset,
                    next_cf_offset,
                    error,
                } => {
                    self.modrinth_loading = false;
                    self.modrinth_total_hits = total_hits;
                    self.modrinth_offset = next_modrinth_offset;
                    self.cf_offset = next_cf_offset;
                    self.modrinth_error = error;
                    if append {
                        self.modrinth_hits.extend(hits);
                    } else {
                        self.modrinth_hits = hits;
                    }
                }
                AppMessage::UnifiedVersionsLoaded { cache_key, result } => {
                    if self
                        .modrinth_inspect_hit
                        .as_ref()
                        .map(|h| h.cache_key() == cache_key)
                        .unwrap_or(false)
                    {
                        self.modrinth_inspect_loading = false;
                        match result {
                            Ok(vers) => self.modrinth_inspect_versions = vers,
                            Err(e) => {
                                self.push_toast(format!("Failed loading versions: {}", e), true);
                            }
                        }
                    }
                }
                AppMessage::ModrinthInstallFinished {
                    cache_key,
                    instance_id,
                    title,
                    result,
                } => {
                    self.installing_modrinth_ids.remove(&cache_key);
                    match result {
                        Ok(files) => {
                            let extra = files.len().saturating_sub(1);
                            let note = if extra > 0 {
                                format!(
                                    "Installed '{}' (+{} dep{})",
                                    title,
                                    extra,
                                    if extra == 1 { "" } else { "s" }
                                )
                            } else {
                                format!("Installed '{}'", title)
                            };
                            self.push_toast(note.clone(), false);
                            self.push_log(LogLevel::System, format!("{} -> {:?}", note, files));
                            if self.active_tab == ActiveTab::InstanceDetail(instance_id.clone()) {
                                self.detail_mods = self.storage.scan_instance_mods(&instance_id);
                            }
                        }
                        Err(e) => {
                            self.push_toast(format!("Install failed: {}", e), true);
                            self.push_log(LogLevel::Error, format!("Install failed: {}", e));
                        }
                    }
                }
                AppMessage::ModpackInstallProgress {
                    title,
                    detail,
                    fraction,
                } => {
                    self.progress = ProgressState {
                        active: true,
                        title,
                        detail,
                        fraction,
                    };
                }
                AppMessage::ModpackInstallFinished {
                    cache_key,
                    blocked_count,
                    result,
                } => {
                    self.installing_modrinth_ids.remove(&cache_key);
                    self.progress.active = false;
                    match result {
                        Ok(inst) => {
                            let name = inst.name.clone();
                            self.instances.insert(0, inst);
                            let _ = self.storage.save_instances(&self.instances);
                            if blocked_count > 0 {
                                self.push_toast(
                                    format!(
                                        "Installed '{}' ({} mod(s) skipped — third-party downloads disabled).",
                                        name, blocked_count
                                    ),
                                    false,
                                );
                            } else {
                                self.push_toast(format!("Installed '{}'.", name), false);
                            }
                            self.active_tab = ActiveTab::Home;
                        }
                        Err(e) => {
                            self.push_toast(format!("Modpack failed: {}", e), true);
                            self.push_log(LogLevel::Error, format!("Modpack error: {}", e));
                        }
                    }
                }
                AppMessage::IconLoaded {
                    url,
                    rgba,
                    width,
                    height,
                } => {
                    self.icon_in_flight.remove(&url);
                    let color_img = egui::ColorImage::from_rgba_unmultiplied([width, height], &rgba);
                    let tex = ctx.load_texture(
                        format!("icon_{}", url),
                        color_img,
                        egui::TextureOptions::LINEAR,
                    );
                    self.icon_textures.insert(url, tex);
                }
                AppMessage::MsDeviceCodeReady(res) => match res {
                    Ok(prompt) => {
                        self.ms_device_code = Some(prompt);
                    }
                    Err(e) => {
                        self.ms_login_in_progress = false;
                        self.push_toast(e, true);
                    }
                },
                AppMessage::MsLoginFinished(res) => {
                    self.ms_login_in_progress = false;
                    self.ms_device_code = None;
                    self.ms_cancel_flag = None;
                    match res {
                        Ok(acc) => {
                            let name = acc.username.clone();
                            let id = acc.id.clone();
                            self.accounts.retain(|a| a.uuid != acc.uuid);
                            self.accounts.push(acc);
                            self.settings.active_account_id = Some(id);
                            let _ = self.storage.save_accounts(&self.accounts);
                            let _ = self.storage.save_settings(&self.settings);
                            self.push_toast(format!("Signed in as {}.", name), false);
                        }
                        Err(e) => {
                            self.push_toast(e, true);
                        }
                    }
                }
                AppMessage::Launch(ev) => match ev {
                    LaunchEvent::Progress {
                        title,
                        detail,
                        fraction,
                    } => {
                        self.progress = ProgressState {
                            active: true,
                            title,
                            detail,
                            fraction,
                        };
                    }
                    LaunchEvent::Log { level, message } => {
                        self.push_log(level, message);
                    }
                    LaunchEvent::AccountUpdated(acc) => {
                        if let Some(existing) = self.accounts.iter_mut().find(|a| a.id == acc.id) {
                            *existing = acc;
                            let _ = self.storage.save_accounts(&self.accounts);
                        }
                    }
                    LaunchEvent::VersionResolved {
                        instance_id,
                        version_id,
                    } => {
                        if let Some(inst) = self.instances.iter_mut().find(|i| i.id == instance_id)
                        {
                            inst.installed_version_id = Some(version_id);
                            let _ = self.storage.save_instances(&self.instances);
                        }
                    }
                    LaunchEvent::ProcessStarted { instance_id, pid } => {
                        self.progress.active = false;
                        self.running_instance_id = Some(instance_id.clone());
                        if let Some(inst) = self.instances.iter_mut().find(|i| i.id == instance_id)
                        {
                            inst.last_played = Some(Utc::now());
                            let _ = self.storage.save_instances(&self.instances);
                        }
                        self.push_log(LogLevel::System, format!("Minecraft running (PID {}).", pid));
                    }
                    LaunchEvent::ProcessExited {
                        instance_id,
                        code,
                        elapsed_secs,
                    } => {
                        self.running_instance_id = None;
                        self.kill_game_tx = None;
                        if let Some(inst) = self.instances.iter_mut().find(|i| i.id == instance_id)
                        {
                            inst.play_time_secs += elapsed_secs;
                            let _ = self.storage.save_instances(&self.instances);
                        }
                        let exit_desc = code
                            .map(|c| c.to_string())
                            .unwrap_or_else(|| "stopped".into());
                        let crashed = matches!(code, Some(c) if c != 0 && c != -1);
                        self.push_log(
                            if crashed {
                                LogLevel::Error
                            } else {
                                LogLevel::System
                            },
                            format!("Process exited ({}, {}s).", exit_desc, elapsed_secs),
                        );
                        if crashed {
                            self.push_toast(
                                format!("Minecraft exited with code {} — check Console.", exit_desc),
                                true,
                            );
                        }
                    }
                    LaunchEvent::Failed(err) => {
                        self.progress.active = false;
                        self.running_instance_id = None;
                        self.kill_game_tx = None;
                        self.push_log(LogLevel::Error, format!("Launch failed: {}", err));
                        self.push_toast(format!("Launch failed: {}", err), true);
                    }
                },
                AppMessage::UpdateCheckFinished { manual, result } => {
                    self.update_checking = false;
                    match result {
                        Ok(Some(info)) => {
                            self.push_log(
                                LogLevel::System,
                                format!("Update available: v{}", info.version),
                            );
                            self.available_update = Some(info);
                            self.update_dismissed = false;
                        }
                        Ok(None) => {
                            if manual {
                                self.update_status_text = Some("You are on the latest version.".to_string());
                                self.push_toast("Simple Launcher is up to date.", false);
                            }
                        }
                        Err(e) => {
                            if manual {
                                self.update_status_text = Some(format!("Update check failed: {}", e));
                                self.push_toast(format!("Update check failed: {}", e), true);
                            }
                        }
                    }
                }
                AppMessage::UpdateApplyProgress { detail, fraction } => {
                    self.progress.detail = detail;
                    self.progress.fraction = fraction;
                }
                AppMessage::UpdateApplyFinished(res) => {
                    self.progress.active = false;
                    match res {
                        Ok(()) => {
                            // Updater helper spawned — exit cleanly so exe can swap & relaunch
                            std::process::exit(0);
                        }
                        Err(e) => {
                            self.push_toast(format!("Update failed: {}", e), true);
                            self.push_log(LogLevel::Error, format!("Update failed: {}", e));
                        }
                    }
                }
            }
        }

        self.toasts
            .retain(|t| t.created_at.elapsed().as_secs() < 5);
    }
}

impl eframe::App for SimpleLauncherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process_messages(ctx);

        if self.progress.active
            || self.modrinth_loading
            || self.mc_versions_loading
            || self.create_loader_versions_loading
            || self.ms_login_in_progress
            || self.update_checking
            || !self.installing_modrinth_ids.is_empty()
            || !self.icon_in_flight.is_empty()
            || self.running_instance_id.is_some()
            || !self.toasts.is_empty()
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }

        ui::sidebar::render_sidebar(self, ctx);

        // Top update bar (only visible when a newer GitHub Release exists)
        if let Some(upd) = self.available_update.clone() {
            if !self.update_dismissed {
                egui::TopBottomPanel::top("update_banner")
                    .frame(
                        egui::Frame::none()
                            .fill(Palette::BLUE_BG)
                            .stroke(Stroke::new(1.0_f32, Palette::BLUE))
                            .inner_margin(Margin::symmetric(16.0, 8.0)),
                    )
                    .show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "Simple Launcher v{} is available.",
                                    upd.version
                                ))
                                .strong()
                                .color(Color32::WHITE),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.button("Dismiss").clicked() {
                                        self.update_dismissed = true;
                                    }
                                    if ui.button("Release Notes").clicked() {
                                        self.show_update_notes_modal = true;
                                    }
                                    if ui
                                        .add_enabled(
                                            !self.progress.active,
                                            egui::Button::new(
                                                egui::RichText::new("Update & Restart")
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            )
                                            .fill(Palette::GREEN)
                                            .stroke(Stroke::new(1.0_f32, Palette::GREEN_BRIGHT)),
                                        )
                                        .clicked()
                                    {
                                        self.start_apply_update(upd.clone());
                                    }
                                },
                            );
                        });
                    });
            }
        }

        // Bottom active download/launch progress strip
        if self.progress.active {
            egui::TopBottomPanel::bottom("progress_bar")
                .frame(
                    egui::Frame::none()
                        .fill(Palette::BG_SURFACE)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                        .inner_margin(Margin::symmetric(16.0, 9.0)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(&self.progress.title)
                                        .strong()
                                        .color(Palette::TEXT_PRIMARY),
                                );
                                ui.label(
                                    egui::RichText::new(&self.progress.detail)
                                        .size(12.0)
                                        .color(Palette::TEXT_SECONDARY),
                                );
                            });
                            ui.add(
                                egui::ProgressBar::new(self.progress.fraction.clamp(0.0, 1.0))
                                    .fill(Palette::GREEN)
                                    .rounding(Rounding::same(4.0))
                                    .desired_height(7.0),
                            );
                        });
                    });
                });
        }

        // Central content view
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(Palette::BG_CANVAS)
                    .inner_margin(Margin::symmetric(20.0, 16.0)),
            )
            .show(ctx, |ui| match self.active_tab.clone() {
                ActiveTab::Home => ui::home::render_home(self, ui),
                ActiveTab::InstanceDetail(id) => {
                    ui::instance_detail::render_instance_detail(self, ui, &id)
                }
                ActiveTab::Browse => ui::modrinth::render_browse(self, ui),
                ActiveTab::Console => ui::console::render_console(self, ui),
                ActiveTab::Accounts => ui::accounts::render_accounts(self, ui),
                ActiveTab::Settings => ui::settings::render_settings(self, ui),
            });

        // Release notes modal
        if self.show_update_notes_modal {
            if let Some(upd) = self.available_update.clone() {
                let mut open = true;
                egui::Window::new(format!("{} ({})", upd.title, upd.tag_name))
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(true)
                    .default_size(egui::vec2(500.0, 360.0))
                    .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                    .show(ctx, |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(260.0)
                            .show(ui, |ui| {
                                ui.label(if upd.notes.trim().is_empty() {
                                    "No release notes provided."
                                } else {
                                    &upd.notes
                                });
                            });
                        ui.separator();
                        ui.horizontal(|ui| {
                            if ui.button("Open on GitHub").clicked() {
                                let _ = open::that(&upd.html_url);
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if green_button(ui, "Update & Restart").clicked() {
                                        self.show_update_notes_modal = false;
                                        self.start_apply_update(upd.clone());
                                    }
                                },
                            );
                        });
                    });
                if !open {
                    self.show_update_notes_modal = false;
                }
            }
        }

        // Bottom-right toasts
        if !self.toasts.is_empty() {
            egui::Area::new(egui::Id::new("launcher_toasts"))
                .anchor(
                    egui::Align2::RIGHT_BOTTOM,
                    egui::vec2(-16.0, if self.progress.active { -64.0 } else { -16.0 }),
                )
                .show(ctx, |ui| {
                    ui.vertical(|ui| {
                        for toast in &self.toasts {
                            let border = if toast.is_error {
                                Palette::DANGER
                            } else {
                                Palette::GREEN
                            };
                            let bg = if toast.is_error {
                                Palette::DANGER_BG
                            } else {
                                Palette::BG_ELEVATED
                            };
                            egui::Frame::none()
                                .fill(bg)
                                .stroke(Stroke::new(1.0_f32, border))
                                .rounding(Rounding::same(6.0))
                                .inner_margin(Margin::symmetric(12.0, 8.0))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(&toast.message)
                                            .size(12.5)
                                            .color(Color32::WHITE),
                                    );
                                });
                            ui.add_space(5.0);
                        }
                    });
                });
        }
    }
}
