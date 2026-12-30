use crate::api::cf_import::{self, CurseForgeImportReport, LocalPackKind};
use crate::api::export::{self, ExportFormat, ExportOptions, ExportSummary};
use crate::api::loaders::{self, LoaderVersionOption};
use crate::api::modrinth::{self, ModrinthSearchQuery};
use crate::api::skins::{self, OfficialDefaultSkin, StolenSkin};
use crate::api::{auth, build_http_client, mojang};
use crate::launcher::{self, LaunchEvent};
use crate::models::{
    Account, AccountKind, CustomCapeEntry, DeviceCodePrompt, InstalledMod, Instance,
    LauncherSettings, LoaderType, LogEntry, LogLevel, MinecraftCape, MinecraftVersionSummary,
    ModrinthProjectType, ModrinthSearchHit, ModrinthSearchResponse, ModrinthSort, ModrinthVersion,
    ProgressState, SkinHistoryEntry, SkinVariant,
};
use crate::storage::Storage;
use crate::ui;
use crate::ui::theme::{apply_launcher_theme, green_button, Palette};
use crate::updater::{self, UpdateInfo};
use chrono::Utc;
use eframe::egui::{self, Color32, Margin, Rounding, Stroke};
use reqwest::Client;
use std::collections::{HashMap, HashSet, VecDeque};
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
    Skins,
    Console,
    Accounts,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceDetailTab {
    Content,
    Files,
    Logs,
    Settings,
    AddContent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentSort {
    Name,
    Size,
    Status,
}

impl ContentSort {
    pub fn label(&self) -> &'static str {
        match self {
            ContentSort::Name => "Name",
            ContentSort::Size => "Size",
            ContentSort::Status => "Status",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkinTab {
    Selector,
    Editor,
    Stealer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkinTool {
    Pencil,
    Eraser,
    Fill,
    Eyedropper,
}

impl SkinTool {
    pub fn label(&self) -> &'static str {
        match self {
            SkinTool::Pencil => "Pencil",
            SkinTool::Eraser => "Eraser",
            SkinTool::Fill => "Fill",
            SkinTool::Eyedropper => "Picker",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkinRegion {
    HeadFront,
    HatOverlay,
    TorsoFront,
    JacketOverlay,
    RightArm,
    LeftArm,
    RightLeg,
    LeftLeg,
    FullSheet,
}

impl SkinRegion {
    pub fn all() -> [SkinRegion; 9] {
        [
            SkinRegion::HeadFront,
            SkinRegion::HatOverlay,
            SkinRegion::TorsoFront,
            SkinRegion::JacketOverlay,
            SkinRegion::RightArm,
            SkinRegion::LeftArm,
            SkinRegion::RightLeg,
            SkinRegion::LeftLeg,
            SkinRegion::FullSheet,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            SkinRegion::HeadFront => "Head Front (8×8)",
            SkinRegion::HatOverlay => "Hat Overlay (8×8)",
            SkinRegion::TorsoFront => "Torso Front (8×12)",
            SkinRegion::JacketOverlay => "Jacket Overlay (8×12)",
            SkinRegion::RightArm => "Right Arm (4×12)",
            SkinRegion::LeftArm => "Left Arm (4×12)",
            SkinRegion::RightLeg => "Right Leg (4×12)",
            SkinRegion::LeftLeg => "Left Leg (4×12)",
            SkinRegion::FullSheet => "Full Texture (64×64)",
        }
    }

    /// `(x, y, width, height)` in 64×64 Minecraft skin texture coordinates.
    pub fn rect(&self) -> (usize, usize, usize, usize) {
        match self {
            SkinRegion::HeadFront => (8, 8, 8, 8),
            SkinRegion::HatOverlay => (40, 8, 8, 8),
            SkinRegion::TorsoFront => (20, 20, 8, 12),
            SkinRegion::JacketOverlay => (20, 36, 8, 12),
            SkinRegion::RightArm => (44, 20, 4, 12),
            SkinRegion::LeftArm => (36, 52, 4, 12),
            SkinRegion::RightLeg => (4, 20, 4, 12),
            SkinRegion::LeftLeg => (20, 52, 4, 12),
            SkinRegion::FullSheet => (0, 0, 64, 64),
        }
    }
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
    ModrinthSearchDone {
        append: bool,
        result: Result<ModrinthSearchResponse, String>,
    },
    ModrinthVersionsLoaded {
        project_id: String,
        result: Result<Vec<ModrinthVersion>, String>,
    },
    ModrinthInstallFinished {
        project_id: String,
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
        project_id: String,
        result: Result<Instance, String>,
    },
    CurseForgeZipFinished(Result<CurseForgeImportReport, String>),
    ExportFinished(Result<ExportSummary, String>),
    AccountAvatarFetched {
        account_id: String,
        png_bytes: Vec<u8>,
    },
    AccountAvatarFailed(String),
    IconLoaded {
        url: String,
        rgba: Vec<u8>,
        width: usize,
        height: usize,
    },
    IconFailed(String),
    ModIconsResolved(Vec<(String, String)>),
    DetailContentScanned {
        instance_id: String,
        content_type: ModrinthProjectType,
        mods: Vec<InstalledMod>,
    },
    DetailFolderCountsScanned {
        instance_id: String,
        counts: HashMap<String, usize>,
    },
    InstanceModCountsScanned(HashMap<String, usize>),
    MsDeviceCodeReady(Result<DeviceCodePrompt, String>),
    MsLoginFinished(Result<Account, String>),
    SkinStolen {
        load_into_editor: bool,
        result: Result<StolenSkin, String>,
    },
    SkinApplied {
        name: String,
        variant: SkinVariant,
        source: String,
        png_bytes: Vec<u8>,
        result: Result<Account, String>,
    },
    OfficialDefaultSkinsLoaded(Result<Vec<OfficialDefaultSkin>, String>),
    AccountCapesLoaded(Result<Account, String>),
    CapeTextureLoaded {
        cape_id: String,
        png_bytes: Vec<u8>,
    },
    CapeTextureFailed(String),
    CapeApplied {
        cape_name: Option<String>,
        result: Result<Account, String>,
    },
    MinecraftCapesRemoteFetched {
        png_bytes: Option<Vec<u8>>,
    },
    CapeModInstallFinished {
        instance_id: String,
        mod_name: String,
        instance_name: String,
        result: Result<Vec<String>, String>,
    },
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
    pub instance_icon_textures: HashMap<String, egui::TextureHandle>,
    pub instance_icon_failed: HashSet<String>,
    pub instance_mod_counts: HashMap<String, usize>,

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
    pub create_custom_icon_path: Option<PathBuf>,

    // CurseForge zip import summary modal
    pub cf_import_modal: Option<CurseForgeImportReport>,

    // Mojang manifest cache
    pub mc_versions: Vec<MinecraftVersionSummary>,
    pub mc_versions_loading: bool,

    // Instance detail UI (Modrinth-style)
    pub detail_tab: InstanceDetailTab,
    pub detail_content_type: ModrinthProjectType,
    pub detail_content_sort: ContentSort,
    pub detail_filter_disabled_only: bool,
    pub detail_mods: Vec<InstalledMod>,
    pub detail_scanning: bool,
    pub detail_installed_norm_keys: HashSet<String>,
    pub detail_installed_norm_stems: Vec<String>,
    pub detail_folder_counts: HashMap<String, usize>,
    pub detail_folder_counts_inst: Option<String>,
    pub detail_mod_search: String,
    pub confirm_delete_instance_id: Option<String>,

    // Inline Modrinth "Installing content" filter panel (zero ads)
    pub inline_hide_installed: bool,
    pub inline_unlock_version: bool,
    pub inline_unlock_loader: bool,
    pub inline_env_client: bool,
    pub inline_env_server: bool,
    pub inline_categories: Vec<String>,

    // Export Modpack (.mrpack / .zip) & Quick Rename modals
    pub export_modal_instance_id: Option<String>,
    pub export_options: ExportOptions,
    pub rename_modal_instance_id: Option<String>,
    pub icon_customize_open: bool,

    // Sidebar "Playing as" account switcher & real 8x8 pixel avatars
    pub account_switcher_open: bool,
    pub account_avatar_textures: HashMap<String, egui::TextureHandle>,
    pub account_avatar_in_flight: HashSet<String>,
    pub account_avatar_missing: HashSet<String>,

    // Modrinth Browse UI
    pub modrinth_type: ModrinthProjectType,
    pub modrinth_query: String,
    pub modrinth_sort: ModrinthSort,
    pub modrinth_loader_filter: Option<LoaderType>,
    pub modrinth_mc_version_filter: String,
    pub modrinth_target_instance_id: Option<String>,
    pub modrinth_hits: Vec<ModrinthSearchHit>,
    pub modrinth_total_hits: u32,
    pub modrinth_offset: u32,
    pub modrinth_loading: bool,
    pub modrinth_error: Option<String>,
    pub installing_modrinth_ids: HashSet<String>,

    pub modrinth_inspect_hit: Option<ModrinthSearchHit>,
    pub modrinth_inspect_versions: Vec<ModrinthVersion>,
    pub modrinth_inspect_loading: bool,

    // Remote Modrinth thumbnail cache & installed mod/pack icon cache
    pub icon_textures: HashMap<String, egui::TextureHandle>,
    pub icon_in_flight: HashSet<String>,
    pub icon_failed: HashSet<String>,
    pub mod_icon_textures: HashMap<String, egui::TextureHandle>,
    pub mod_icon_failed: HashSet<String>,
    pub mod_icon_urls: HashMap<String, String>,
    pub mod_icon_lookup_attempted: HashSet<String>,

    // Skins (Modrinth 3D Selector + Editor + Stealer + History)
    pub skin_tab: SkinTab,
    pub skin_editor_rgba: Vec<u8>,
    pub skin_editor_variant: SkinVariant,
    pub skin_editor_name: String,
    pub skin_editor_region: SkinRegion,
    pub skin_editor_tool: SkinTool,
    pub skin_editor_color: Color32,
    pub skin_show_overlay: bool,
    pub skin_show_grid: bool,
    pub skin_undo_stack: Vec<Vec<u8>>,
    pub skin_redo_stack: Vec<Vec<u8>>,
    pub skin_editor_stroke_snapshot_taken: bool,
    pub skin_preview_dirty: bool,
    pub skin_3d_yaw: f32,
    pub skin_3d_pitch: f32,
    pub skin_3d_dirty: bool,
    pub skin_3d_texture: Option<egui::TextureHandle>,
    pub skin_search_query: String,
    pub active_skin_sha256: Option<String>,
    pub official_default_skins: Vec<OfficialDefaultSkin>,
    pub default_skins_loading: bool,
    pub default_skins_error: Option<String>,
    pub default_skin_textures: HashMap<String, egui::TextureHandle>,
    pub capes_loading: bool,
    pub cape_applying: bool,
    pub capes_synced_account_id: Option<String>,
    pub selected_cape_id: Option<String>,
    pub cape_rgba_cache: HashMap<String, Vec<u8>>,
    pub cape_preview_textures: HashMap<String, egui::TextureHandle>,
    pub cape_in_flight: HashSet<String>,
    pub cape_failed: HashSet<String>,
    pub history_skin_failed: HashSet<String>,
    pub skin_thumbs_budget_remaining: u8,
    pub custom_capes: Vec<CustomCapeEntry>,
    pub cape_mod_target_instance_id: Option<String>,
    pub installing_cape_mod_key: Option<String>,
    pub skin_uploading: bool,

    pub skin_stealer_query: String,
    pub skin_stealer_loading: bool,
    pub skin_stealer_error: Option<String>,
    pub skin_stealer_result: Option<StolenSkin>,
    pub stolen_preview_key: Option<String>,
    pub stolen_preview_front: Option<egui::TextureHandle>,
    pub stolen_preview_back: Option<egui::TextureHandle>,

    pub skin_history: Vec<SkinHistoryEntry>,
    pub history_skin_textures: HashMap<String, egui::TextureHandle>,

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
        if settings.azure_client_id.trim().is_empty() {
            settings.azure_client_id = auth::DEFAULT_AZURE_CLIENT_ID.to_string();
        }
        let skin_history = storage.load_skin_history();
        let custom_capes = storage.load_custom_capes();
        let default_cape_mod_inst = instances
            .iter()
            .find(|i| i.loader != LoaderType::Vanilla)
            .or_else(|| instances.first())
            .map(|i| i.id.clone());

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

        let cached_default_skins =
            skins::load_cached_official_default_skins(&storage).unwrap_or_default();

        // Pre-populate editor with most recent history skin if available, otherwise real Steve or fallback
        let (initial_skin_rgba, initial_skin_variant, initial_skin_name, initial_skin_sha) =
            skin_history
                .first()
                .and_then(|e| {
                    let bytes = std::fs::read(storage.skin_file_path(&e.id)).ok()?;
                    let rgba = skins::decode_skin_to_64x64_rgba(&bytes).ok()?;
                    Some((rgba, e.variant, e.name.clone(), Some(e.sha256.clone())))
                })
                .or_else(|| {
                    cached_default_skins.first().map(|s| {
                        (s.rgba.clone(), s.variant, s.name.clone(), None)
                    })
                })
                .unwrap_or_else(|| {
                    (
                        skins::make_default_skin_rgba(),
                        SkinVariant::Classic,
                        "Steve".to_string(),
                        None,
                    )
                });

        let initial_cape_id = settings
            .active_account_id
            .as_ref()
            .and_then(|id| accounts.iter().find(|a| &a.id == id))
            .or_else(|| accounts.first())
            .and_then(|a| a.active_cape())
            .map(|c| c.id.clone());

        let default_export_opts = ExportOptions {
            format: ExportFormat::ModrinthMrpack,
            pack_name: String::new(),
            pack_version: "1.0.0".to_string(),
            author: accounts
                .first()
                .map(|a| a.username.clone())
                .unwrap_or_else(|| "Player".to_string()),
            summary: String::new(),
            include_mods: true,
            include_configs: true,
            include_resourcepacks: true,
            include_shaderpacks: true,
            include_options_txt: false,
            include_saves: false,
        };

        let mut app = Self {
            runtime,
            http,
            storage,
            tx,
            rx,
            logo_texture,
            instance_icon_textures: HashMap::new(),
            instance_icon_failed: HashSet::new(),
            instance_mod_counts: HashMap::new(),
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
            create_custom_icon_path: None,
            cf_import_modal: None,
            mc_versions: Vec::new(),
            mc_versions_loading: false,
            detail_tab: InstanceDetailTab::Content,
            detail_content_type: ModrinthProjectType::Mod,
            detail_content_sort: ContentSort::Name,
            detail_filter_disabled_only: false,
            detail_mods: Vec::new(),
            detail_scanning: false,
            detail_installed_norm_keys: HashSet::new(),
            detail_installed_norm_stems: Vec::new(),
            detail_folder_counts: HashMap::new(),
            detail_folder_counts_inst: None,
            detail_mod_search: String::new(),
            confirm_delete_instance_id: None,
            inline_hide_installed: false,
            inline_unlock_version: false,
            inline_unlock_loader: false,
            inline_env_client: false,
            inline_env_server: false,
            inline_categories: Vec::new(),
            export_modal_instance_id: None,
            export_options: default_export_opts,
            rename_modal_instance_id: None,
            icon_customize_open: false,
            account_switcher_open: false,
            account_avatar_textures: HashMap::new(),
            account_avatar_in_flight: HashSet::new(),
            account_avatar_missing: HashSet::new(),
            modrinth_type: ModrinthProjectType::Mod,
            modrinth_query: String::new(),
            modrinth_sort: ModrinthSort::Downloads,
            modrinth_loader_filter: first_inst_loader,
            modrinth_mc_version_filter: first_inst_mc,
            modrinth_target_instance_id: first_inst_id,
            modrinth_hits: Vec::new(),
            modrinth_total_hits: 0,
            modrinth_offset: 0,
            modrinth_loading: false,
            modrinth_error: None,
            installing_modrinth_ids: HashSet::new(),
            modrinth_inspect_hit: None,
            modrinth_inspect_versions: Vec::new(),
            modrinth_inspect_loading: false,
            icon_textures: HashMap::new(),
            icon_in_flight: HashSet::new(),
            icon_failed: HashSet::new(),
            mod_icon_textures: HashMap::new(),
            mod_icon_failed: HashSet::new(),
            mod_icon_urls: HashMap::new(),
            mod_icon_lookup_attempted: HashSet::new(),
            skin_tab: SkinTab::Selector,
            skin_editor_rgba: initial_skin_rgba,
            skin_editor_variant: initial_skin_variant,
            skin_editor_name: initial_skin_name,
            skin_editor_region: SkinRegion::HeadFront,
            skin_editor_tool: SkinTool::Pencil,
            skin_editor_color: Color32::from_rgb(46, 160, 67),
            skin_show_overlay: true,
            skin_show_grid: true,
            skin_undo_stack: Vec::new(),
            skin_redo_stack: Vec::new(),
            skin_editor_stroke_snapshot_taken: false,
            skin_preview_dirty: true,
            skin_3d_yaw: -0.42,
            skin_3d_pitch: 0.14,
            skin_3d_dirty: true,
            skin_3d_texture: None,
            skin_search_query: String::new(),
            active_skin_sha256: initial_skin_sha,
            official_default_skins: cached_default_skins,
            default_skins_loading: false,
            default_skins_error: None,
            default_skin_textures: HashMap::new(),
            capes_loading: false,
            cape_applying: false,
            capes_synced_account_id: None,
            selected_cape_id: initial_cape_id,
            cape_rgba_cache: HashMap::new(),
            cape_preview_textures: HashMap::new(),
            cape_in_flight: HashSet::new(),
            cape_failed: HashSet::new(),
            history_skin_failed: HashSet::new(),
            skin_thumbs_budget_remaining: 1,
            custom_capes,
            cape_mod_target_instance_id: default_cape_mod_inst,
            installing_cape_mod_key: None,
            skin_uploading: false,
            skin_stealer_query: String::new(),
            skin_stealer_loading: false,
            skin_stealer_error: None,
            skin_stealer_result: None,
            stolen_preview_key: None,
            stolen_preview_front: None,
            stolen_preview_back: None,
            skin_history,
            history_skin_textures: HashMap::new(),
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

        app.refresh_all_instance_mod_counts();
        app.fetch_mc_versions();
        if should_auto_check {
            app.check_for_updates(false);
        }
        app
    }

    /// Scans mod counts for all instances off the UI thread so Home cards never do disk I/O per frame.
    pub fn refresh_all_instance_mod_counts(&mut self) {
        let storage = self.storage.clone();
        let ids: Vec<String> = self.instances.iter().map(|i| i.id.clone()).collect();
        let tx = self.tx.clone();
        self.runtime.spawn_blocking(move || {
            let mut counts = HashMap::with_capacity(ids.len());
            for id in ids {
                let c = storage.count_instance_mods(&id);
                counts.insert(id, c);
            }
            let _ = tx.send(AppMessage::InstanceModCountsScanned(counts));
        });
    }

    /// Scans the 7 subfolder item counts for the Files tab off the UI thread.
    pub fn refresh_detail_folder_counts(&mut self, instance_id: &str) {
        let storage = self.storage.clone();
        let inst_id = instance_id.to_string();
        let tx = self.tx.clone();
        self.detail_folder_counts_inst = Some(inst_id.clone());
        self.runtime.spawn_blocking(move || {
            let mut counts = HashMap::new();
            if let Ok(inst_dir) = storage.ensure_instance_dirs(&inst_id) {
                for sub in [
                    "mods",
                    "config",
                    "resourcepacks",
                    "datapacks",
                    "shaderpacks",
                    "saves",
                    "logs",
                ] {
                    let c = std::fs::read_dir(inst_dir.join(sub))
                        .map(|rd| rd.count())
                        .unwrap_or(0);
                    counts.insert(sub.to_string(), c);
                }
            }
            let _ = tx.send(AppMessage::DetailFolderCountsScanned {
                instance_id: inst_id,
                counts,
            });
        });
    }

    // ---- Skin Selector, 3D Renderer, Editor, Stealer & History helpers ----

    pub fn ensure_editor_3d_texture(&mut self, ctx: &egui::Context) {
        if !self.skin_3d_dirty && !self.skin_preview_dirty && self.skin_3d_texture.is_some() {
            return;
        }
        let (w, h) = (220usize, 300usize);
        let cape_rgba = self
            .selected_cape_id
            .as_ref()
            .and_then(|cid| self.cape_rgba_cache.get(cid))
            .map(|v| v.as_slice());
        let rgba = skins::render_3d_character_rgba(
            &self.skin_editor_rgba,
            self.skin_editor_variant,
            self.skin_3d_yaw,
            self.skin_3d_pitch,
            self.skin_show_overlay,
            cape_rgba,
            w,
            h,
        );
        let img = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
        if let Some(ref mut tex) = self.skin_3d_texture {
            tex.set(img, egui::TextureOptions::LINEAR);
        } else {
            self.skin_3d_texture =
                Some(ctx.load_texture("skin_3d_stage", img, egui::TextureOptions::LINEAR));
        }
        self.skin_3d_dirty = false;
        self.skin_preview_dirty = false;
    }

    pub fn fetch_official_default_skins(&mut self) {
        if self.default_skins_loading {
            return;
        }
        self.default_skins_loading = true;
        self.default_skins_error = None;
        let client = self.http.clone();
        let storage = self.storage.clone();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let res = skins::ensure_official_default_skins(&client, &storage)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(AppMessage::OfficialDefaultSkinsLoaded(res));
        });
    }

    pub fn ensure_default_skin_texture(
        &mut self,
        ctx: &egui::Context,
        idx: usize,
    ) -> Option<egui::TextureHandle> {
        let slug = self.official_default_skins.get(idx)?.slug.clone();
        if let Some(tex) = self.default_skin_textures.get(&slug) {
            return Some(tex.clone());
        }
        if self.skin_thumbs_budget_remaining == 0 {
            ctx.request_repaint();
            return None;
        }
        self.skin_thumbs_budget_remaining -= 1;
        let ds = &self.official_default_skins[idx];
        let (w, h) = (112usize, 136usize);
        let rendered =
            skins::render_3d_character_rgba(&ds.rgba, ds.variant, -0.38, 0.14, true, None, w, h);
        let tex = ctx.load_texture(
            format!("official_default_skin_{}", slug),
            egui::ColorImage::from_rgba_unmultiplied([w, h], &rendered),
            egui::TextureOptions::LINEAR,
        );
        self.default_skin_textures.insert(slug, tex.clone());
        ctx.request_repaint();
        Some(tex)
    }

    pub fn refresh_account_capes(&mut self) {
        let Some(acc) = self.active_account().cloned() else {
            return;
        };
        if acc.kind != AccountKind::Microsoft || self.capes_loading {
            return;
        }
        self.capes_loading = true;
        self.capes_synced_account_id = Some(acc.id.clone());
        let client = self.http.clone();
        let client_id = self.settings.azure_client_id.clone();
        let tx = self.tx.clone();
        let acc_clone = acc.clone();
        self.runtime.spawn(async move {
            let res = skins::fetch_account_profile_capes(&client, &client_id, &acc)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(AppMessage::AccountCapesLoaded(res));
            // Also check if user has a live custom cape on MinecraftCapes.net
            if let Ok(maybe_png) =
                skins::fetch_minecraftcapes_custom_cape(&client, &acc_clone.uuid).await
            {
                let _ = tx.send(AppMessage::MinecraftCapesRemoteFetched {
                    png_bytes: maybe_png,
                });
            }
        });
    }

    pub fn ensure_custom_cape_texture(
        &mut self,
        ctx: &egui::Context,
        entry: &CustomCapeEntry,
    ) -> Option<egui::TextureHandle> {
        if let Some(tex) = self.cape_preview_textures.get(&entry.id) {
            return Some(tex.clone());
        }
        if self.cape_failed.contains(&entry.id) {
            return None;
        }
        let path = self.storage.custom_cape_file_path(&entry.id);
        let Ok(bytes) = std::fs::read(&path) else {
            self.cape_failed.insert(entry.id.clone());
            return None;
        };
        if let Some(rgba64) = skins::decode_cape_to_64x32_rgba(&bytes) {
            self.cape_rgba_cache.insert(entry.id.clone(), rgba64);
            if self.selected_cape_id.as_deref() == Some(entry.id.as_str()) {
                self.skin_3d_dirty = true;
            }
        }
        let Some((w, h, prev)) = skins::render_cape_preview_10x16(&bytes) else {
            self.cape_failed.insert(entry.id.clone());
            return None;
        };
        let tex = ctx.load_texture(
            format!("custom_cape_prev_{}", entry.id),
            egui::ColorImage::from_rgba_unmultiplied([w, h], &prev),
            egui::TextureOptions::NEAREST,
        );
        self.cape_preview_textures
            .insert(entry.id.clone(), tex.clone());
        Some(tex)
    }

    pub fn upload_custom_cape_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Cape Image (PNG, JPG, WebP)", &["png", "jpg", "jpeg", "webp"])
            .pick_file()
        else {
            return;
        };

        let raw = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                self.push_toast(format!("Could not read file: {}", e), true);
                return;
            }
        };

        let normalized = match skins::normalize_cape_to_64x32_png(&raw) {
            Ok(n) => n,
            Err(e) => {
                self.push_toast(format!("{}", e), true);
                return;
            }
        };

        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Custom Cape".to_string());

        match self.storage.record_custom_cape(stem, &normalized) {
            Ok((entry, updated)) => {
                self.custom_capes = updated;
                if let Some(rgba64) = skins::decode_cape_to_64x32_rgba(&normalized) {
                    self.cape_rgba_cache.insert(entry.id.clone(), rgba64);
                }
                self.cape_preview_textures.remove(&entry.id);
                self.selected_cape_id = Some(entry.id.clone());
                // Turn 3D character around so user immediately sees their uploaded custom cape!
                self.skin_3d_yaw = std::f32::consts::PI - 0.35;
                self.skin_3d_pitch = 0.12;
                self.skin_3d_dirty = true;
                self.push_toast(
                    format!(
                        "Uploaded custom cape '{}'! Install Capes / MinecraftCapes mod below to wear it in-game.",
                        entry.name
                    ),
                    false,
                );
            }
            Err(e) => {
                self.push_toast(format!("Failed saving custom cape: {}", e), true);
            }
        }
    }

    pub fn delete_custom_cape(&mut self, id: &str) {
        if let Ok(updated) = self.storage.delete_custom_cape(id) {
            self.custom_capes = updated;
            self.cape_rgba_cache.remove(id);
            self.cape_preview_textures.remove(id);
            if self.selected_cape_id.as_deref() == Some(id) {
                self.selected_cape_id = self
                    .active_account()
                    .and_then(|a| a.active_cape())
                    .map(|c| c.id.clone());
                self.skin_3d_dirty = true;
            }
            self.push_toast("Removed custom cape.", false);
        }
    }

    pub fn export_custom_cape_png(&mut self, entry: &CustomCapeEntry) {
        let src = self.storage.custom_cape_file_path(&entry.id);
        let Ok(bytes) = std::fs::read(&src) else {
            self.push_toast("Could not find custom cape file.", true);
            return;
        };
        if let Some(dest) = rfd::FileDialog::new()
            .set_file_name(format!("{}_cape_64x32.png", entry.name.replace(' ', "_")))
            .add_filter("Minecraft Cape PNG", &["png"])
            .save_file()
        {
            if std::fs::write(&dest, &bytes).is_ok() {
                self.push_toast("Saved 64×32 Minecraft cape PNG.", false);
            }
        }
    }

    pub fn instance_has_cape_mod(&self, instance_id: &str, needle: &str) -> bool {
        let mods_dir = self.storage.instance_mods_dir(instance_id);
        let Ok(rd) = std::fs::read_dir(mods_dir) else {
            return false;
        };
        let n_low = needle.to_ascii_lowercase();
        rd.filter_map(|e| e.ok()).any(|e| {
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            name.ends_with(".jar") && name.contains(&n_low)
        })
    }

    pub fn install_cape_mod_to_instance(
        &mut self,
        instance_id: &str,
        project_id: &'static str,
        mod_name: &'static str,
    ) {
        if self.installing_cape_mod_key.is_some() {
            return;
        }
        let Some(inst) = self.instances.iter().find(|i| i.id == instance_id).cloned() else {
            self.push_toast("Create a Fabric, Forge, or NeoForge instance first.", true);
            return;
        };
        if inst.loader == LoaderType::Vanilla {
            self.push_toast(
                "Vanilla instances can't load mods. Pick a Fabric, Forge, or NeoForge instance.",
                true,
            );
            return;
        }

        let key = format!("{}:{}", instance_id, project_id);
        self.installing_cape_mod_key = Some(key);
        let client = self.http.clone();
        let storage = self.storage.clone();
        let tx = self.tx.clone();
        let inst_id = inst.id.clone();
        let inst_name = inst.name.clone();

        self.runtime.spawn(async move {
            let res = modrinth::install_project_to_instance(
                &client,
                &storage,
                &inst,
                project_id,
                ModrinthProjectType::Mod,
                None,
            )
            .await
            .map_err(|e| e.to_string());

            // Pre-configure Capes mod config so MinecraftCapes + OptiFine + LabyMod capes work immediately
            if res.is_ok() && project_id == skins::MODRINTH_CAPES_MOD_ID {
                if let Ok(dir) = storage.ensure_instance_dirs(&inst_id) {
                    let cfg = dir.join("config").join("capes.json5");
                    if !cfg.exists() {
                        let _ = std::fs::write(
                            cfg,
                            "{\n  \"clientCapeType\": \"MINECRAFTCAPES\",\n  \"enableOptifine\": true,\n  \"enableLabyMod\": true,\n  \"enableWynntils\": true,\n  \"enableMinecraftCapesMod\": true,\n  \"enableElytraTexture\": true\n}\n",
                        );
                    }
                }
            }

            let _ = tx.send(AppMessage::CapeModInstallFinished {
                instance_id: inst_id,
                mod_name: mod_name.to_string(),
                instance_name: inst_name,
                result: res,
            });
        });
    }

    pub fn ensure_cape_texture(
        &mut self,
        ctx: &egui::Context,
        cape: &MinecraftCape,
    ) -> Option<egui::TextureHandle> {
        if let Some(tex) = self.cape_preview_textures.get(&cape.id) {
            return Some(tex.clone());
        }
        if self.cape_failed.contains(&cape.id) || self.cape_in_flight.contains(&cape.id) {
            return None;
        }
        // Check local cache first
        let path = self.storage.cape_file_path(&cape.id);
        if let Ok(bytes) = std::fs::read(&path) {
            if let Some(rgba64) = skins::decode_cape_to_64x32_rgba(&bytes) {
                self.cape_rgba_cache.insert(cape.id.clone(), rgba64);
                if self.selected_cape_id.as_deref() == Some(cape.id.as_str()) {
                    self.skin_3d_dirty = true;
                }
            }
            if let Some((w, h, prev)) = skins::render_cape_preview_10x16(&bytes) {
                let tex = ctx.load_texture(
                    format!("cape_prev_{}", cape.id),
                    egui::ColorImage::from_rgba_unmultiplied([w, h], &prev),
                    egui::TextureOptions::NEAREST,
                );
                self.cape_preview_textures
                    .insert(cape.id.clone(), tex.clone());
                return Some(tex);
            }
        }
        // Background fetch from Mojang cape CDN
        if !cape.url.is_empty() {
            self.cape_in_flight.insert(cape.id.clone());
            let client = self.http.clone();
            let storage = self.storage.clone();
            let cape_clone = cape.clone();
            let tx = self.tx.clone();
            self.runtime.spawn(async move {
                match skins::ensure_cape_png_cached(&client, &storage, &cape_clone).await {
                    Ok(png_bytes) => {
                        let _ = tx.send(AppMessage::CapeTextureLoaded {
                            cape_id: cape_clone.id,
                            png_bytes,
                        });
                    }
                    Err(_) => {
                        let _ = tx.send(AppMessage::CapeTextureFailed(cape_clone.id));
                    }
                }
            });
        } else {
            self.cape_failed.insert(cape.id.clone());
        }
        None
    }

    pub fn apply_cape_to_minecraft(
        &mut self,
        cape_id: Option<String>,
        cape_name: Option<String>,
    ) {
        if self.cape_applying {
            return;
        }
        let Some(acc) = self.active_account().cloned() else {
            self.push_toast("Sign in with a Microsoft account first.", true);
            return;
        };
        if acc.kind != AccountKind::Microsoft {
            self.push_toast("Equipping in-game capes requires a Microsoft account.", true);
            return;
        }

        // Immediately preview the chosen cape on the 3D character
        self.selected_cape_id = cape_id.clone();
        self.skin_3d_dirty = true;
        self.cape_applying = true;

        let client = self.http.clone();
        let client_id = self.settings.azure_client_id.clone();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let res =
                skins::set_active_cape_on_minecraft(&client, &client_id, &acc, cape_id.as_deref())
                    .await
                    .map_err(|e| e.to_string());
            let _ = tx.send(AppMessage::CapeApplied {
                cape_name,
                result: res,
            });
        });
    }

    pub fn ensure_stolen_preview_textures(&mut self, ctx: &egui::Context, stolen: &StolenSkin) {
        let key = format!("{}:{:?}", stolen.uuid, stolen.variant);
        if self.stolen_preview_key.as_deref() == Some(&key)
            && self.stolen_preview_front.is_some()
            && self.stolen_preview_back.is_some()
        {
            return;
        }
        if let Ok(rgba) = skins::decode_skin_to_64x64_rgba(&stolen.png_bytes) {
            let (w, h) = (150usize, 240usize);
            let frgba =
                skins::render_3d_character_rgba(&rgba, stolen.variant, -0.38, 0.12, true, None, w, h);
            let brgba = skins::render_3d_character_rgba(
                &rgba,
                stolen.variant,
                std::f32::consts::PI - 0.38,
                0.12,
                true,
                None,
                w,
                h,
            );
            self.stolen_preview_front = Some(ctx.load_texture(
                "stolen_front",
                egui::ColorImage::from_rgba_unmultiplied([w, h], &frgba),
                egui::TextureOptions::LINEAR,
            ));
            self.stolen_preview_back = Some(ctx.load_texture(
                "stolen_back",
                egui::ColorImage::from_rgba_unmultiplied([w, h], &brgba),
                egui::TextureOptions::LINEAR,
            ));
            self.stolen_preview_key = Some(key);
        }
    }

    pub fn ensure_history_skin_texture(
        &mut self,
        ctx: &egui::Context,
        idx: usize,
    ) -> Option<egui::TextureHandle> {
        let (entry_id, variant) = {
            let e = self.skin_history.get(idx)?;
            (e.id.clone(), e.variant)
        };
        if let Some(tex) = self.history_skin_textures.get(&entry_id) {
            return Some(tex.clone());
        }
        if self.history_skin_failed.contains(&entry_id) {
            return None;
        }
        if self.skin_thumbs_budget_remaining == 0 {
            ctx.request_repaint();
            return None;
        }
        self.skin_thumbs_budget_remaining -= 1;
        let Ok(bytes) = std::fs::read(self.storage.skin_file_path(&entry_id)) else {
            self.history_skin_failed.insert(entry_id);
            return None;
        };
        let Ok(rgba) = skins::decode_skin_to_64x64_rgba(&bytes) else {
            self.history_skin_failed.insert(entry_id);
            return None;
        };
        let (w, h) = (112usize, 136usize);
        let prev = skins::render_3d_character_rgba(&rgba, variant, -0.38, 0.14, true, None, w, h);
        let tex = ctx.load_texture(
            format!("skin_hist_{}", entry_id),
            egui::ColorImage::from_rgba_unmultiplied([w, h], &prev),
            egui::TextureOptions::LINEAR,
        );
        self.history_skin_textures.insert(entry_id, tex.clone());
        ctx.request_repaint();
        Some(tex)
    }

    pub fn ensure_account_avatar(
        &mut self,
        ctx: &egui::Context,
        acc: &Account,
    ) -> Option<egui::TextureHandle> {
        if let Some(tex) = self.account_avatar_textures.get(&acc.id) {
            return Some(tex.clone());
        }
        if self.account_avatar_missing.contains(&acc.id)
            || self.account_avatar_in_flight.contains(&acc.id)
        {
            return None;
        }
        let avatar_path = self.storage.account_avatar_path(&acc.id);
        if let Ok(bytes) = std::fs::read(&avatar_path) {
            if let Ok(img) = image::load_from_memory(&bytes) {
                let rgba = img.to_rgba8();
                let (w, h) = rgba.dimensions();
                let tex = ctx.load_texture(
                    format!("acc_avatar_{}", acc.id),
                    egui::ColorImage::from_rgba_unmultiplied(
                        [w as usize, h as usize],
                        &rgba.into_raw(),
                    ),
                    egui::TextureOptions::NEAREST,
                );
                self.account_avatar_textures
                    .insert(acc.id.clone(), tex.clone());
                return Some(tex);
            }
        }
        // Background fetch real Minecraft player skin head for Microsoft accounts
        if acc.kind == AccountKind::Microsoft {
            self.account_avatar_in_flight.insert(acc.id.clone());
            let client = self.http.clone();
            let tx = self.tx.clone();
            let acc_id = acc.id.clone();
            let uuid = acc.uuid.clone();
            let uname = acc.username.clone();
            self.runtime.spawn(async move {
                match skins::fetch_skin_by_uuid(&client, &uuid, Some(&uname)).await {
                    Ok(s) => {
                        let _ = tx.send(AppMessage::AccountAvatarFetched {
                            account_id: acc_id,
                            png_bytes: s.png_bytes,
                        });
                    }
                    Err(_) => {
                        let _ = tx.send(AppMessage::AccountAvatarFailed(acc_id));
                    }
                }
            });
        } else {
            self.account_avatar_missing.insert(acc.id.clone());
        }
        None
    }

    pub fn switch_active_account(&mut self, account_id: &str) {
        self.settings.active_account_id = Some(account_id.to_string());
        let _ = self.storage.save_settings(&self.settings);
        self.capes_synced_account_id = None;
        self.selected_cape_id = self
            .active_account()
            .and_then(|a| a.active_cape())
            .map(|c| c.id.clone());
        self.skin_3d_dirty = true;
    }

    pub fn skin_editor_set_pixel(&mut self, x: usize, y: usize, rgba: [u8; 4]) {
        if x >= 64 || y >= 64 {
            return;
        }
        let idx = (y * 64 + x) * 4;
        if self.skin_editor_rgba[idx..idx + 4] == rgba {
            return;
        }
        if !self.skin_editor_stroke_snapshot_taken {
            self.push_skin_undo_snapshot();
            self.skin_editor_stroke_snapshot_taken = true;
        }
        self.skin_editor_rgba[idx..idx + 4].copy_from_slice(&rgba);
        self.skin_preview_dirty = true;
        self.skin_3d_dirty = true;
    }

    pub fn skin_editor_flood_fill(
        &mut self,
        start_x: usize,
        start_y: usize,
        bounds: (usize, usize, usize, usize),
        replacement: [u8; 4],
    ) {
        let (bx, by, bw, bh) = bounds;
        let idx0 = (start_y * 64 + start_x) * 4;
        let target: [u8; 4] = self.skin_editor_rgba[idx0..idx0 + 4]
            .try_into()
            .unwrap_or([0, 0, 0, 0]);
        if target == replacement {
            return;
        }
        self.push_skin_undo_snapshot();

        let mut q = VecDeque::new();
        let mut visited = HashSet::new();
        q.push_back((start_x, start_y));
        visited.insert((start_x, start_y));

        while let Some((x, y)) = q.pop_front() {
            let i = (y * 64 + x) * 4;
            if self.skin_editor_rgba[i..i + 4] != target {
                continue;
            }
            self.skin_editor_rgba[i..i + 4].copy_from_slice(&replacement);
            for (nx, ny) in [
                (x.wrapping_sub(1), y),
                (x + 1, y),
                (x, y.wrapping_sub(1)),
                (x, y + 1),
            ] {
                if nx >= bx && nx < bx + bw && ny >= by && ny < by + bh && visited.insert((nx, ny))
                {
                    q.push_back((nx, ny));
                }
            }
        }
        self.skin_preview_dirty = true;
        self.skin_3d_dirty = true;
    }

    fn push_skin_undo_snapshot(&mut self) {
        self.skin_undo_stack.push(self.skin_editor_rgba.clone());
        if self.skin_undo_stack.len() > 50 {
            self.skin_undo_stack.remove(0);
        }
        self.skin_redo_stack.clear();
    }

    pub fn skin_editor_undo(&mut self) {
        if let Some(prev) = self.skin_undo_stack.pop() {
            self.skin_redo_stack.push(self.skin_editor_rgba.clone());
            self.skin_editor_rgba = prev;
            self.skin_preview_dirty = true;
            self.skin_3d_dirty = true;
        }
    }

    pub fn skin_editor_redo(&mut self) {
        if let Some(next) = self.skin_redo_stack.pop() {
            self.skin_undo_stack.push(self.skin_editor_rgba.clone());
            self.skin_editor_rgba = next;
            self.skin_preview_dirty = true;
            self.skin_3d_dirty = true;
        }
    }

    pub fn load_skin_into_editor(&mut self, name: String, variant: SkinVariant, png_bytes: &[u8]) {
        match skins::decode_skin_to_64x64_rgba(png_bytes) {
            Ok(rgba) => {
                self.push_skin_undo_snapshot();
                self.skin_editor_rgba = rgba;
                self.skin_editor_variant = variant;
                self.skin_editor_name = name;
                self.skin_preview_dirty = true;
                self.skin_3d_dirty = true;
            }
            Err(e) => {
                self.push_toast(format!("Could not load skin: {}", e), true);
            }
        }
    }

    pub fn upload_skin_png_dialog(&mut self, apply_immediately: bool) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Minecraft Skin PNG", &["png"])
            .pick_file()
        else {
            return;
        };

        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                self.push_toast(format!("Failed reading file: {}", e), true);
                return;
            }
        };

        let normalized = match skins::normalize_skin_to_64x64_png(&bytes) {
            Ok(n) => n,
            Err(e) => {
                self.push_toast(format!("{}", e), true);
                return;
            }
        };

        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Uploaded Skin".to_string());

        self.load_skin_into_editor(stem.clone(), self.skin_editor_variant, &normalized);
        self.save_skin_bytes_to_history(
            stem.clone(),
            self.skin_editor_variant,
            "Uploaded".to_string(),
            &normalized,
        );
        self.active_skin_sha256 = Some(skins::sha256_hex(&normalized));

        if apply_immediately {
            self.equip_skin_bytes(stem, self.skin_editor_variant, "Uploaded".to_string(), normalized);
        } else {
            self.push_toast(format!("Added '{}' to Saved Skins.", stem), false);
        }
    }

    pub fn apply_editor_skin_to_minecraft(&mut self) {
        match skins::encode_64x64_rgba_to_png(&self.skin_editor_rgba) {
            Ok(png_bytes) => {
                let name = if self.skin_editor_name.trim().is_empty() {
                    "Custom Skin".to_string()
                } else {
                    self.skin_editor_name.trim().to_string()
                };
                self.equip_skin_bytes(
                    name,
                    self.skin_editor_variant,
                    "Editor".to_string(),
                    png_bytes,
                );
            }
            Err(e) => {
                self.push_toast(format!("Failed encoding skin PNG: {}", e), true);
            }
        }
    }

    pub fn equip_skin_bytes(
        &mut self,
        name: String,
        variant: SkinVariant,
        source: String,
        png_bytes: Vec<u8>,
    ) {
        if self.skin_uploading {
            return;
        }
        let Some(acc) = self.active_account().cloned() else {
            self.push_toast("Sign in with a Microsoft account first.", true);
            return;
        };
        if acc.kind != AccountKind::Microsoft {
            self.push_toast("Applying skins requires a Microsoft account.", true);
            return;
        }

        self.skin_uploading = true;
        let client = self.http.clone();
        let client_id = self.settings.azure_client_id.clone();
        let tx = self.tx.clone();

        self.runtime.spawn(async move {
            let res =
                skins::upload_skin_to_minecraft(&client, &client_id, &acc, &png_bytes, variant)
                    .await
                    .map_err(|e| e.to_string());
            let _ = tx.send(AppMessage::SkinApplied {
                name,
                variant,
                source,
                png_bytes,
                result: res,
            });
        });
    }

    pub fn save_editor_skin_to_history(&mut self, source: &str) {
        match skins::encode_64x64_rgba_to_png(&self.skin_editor_rgba) {
            Ok(png) => {
                let name = if self.skin_editor_name.trim().is_empty() {
                    "Custom Skin".to_string()
                } else {
                    self.skin_editor_name.trim().to_string()
                };
                self.save_skin_bytes_to_history(
                    name,
                    self.skin_editor_variant,
                    source.to_string(),
                    &png,
                );
            }
            Err(e) => self.push_toast(format!("Save failed: {}", e), true),
        }
    }

    pub fn save_skin_bytes_to_history(
        &mut self,
        name: String,
        variant: SkinVariant,
        source: String,
        png_bytes: &[u8],
    ) {
        match self
            .storage
            .record_skin_in_history(name.clone(), variant, source, png_bytes)
        {
            Ok(updated) => {
                self.skin_history = updated;
                self.history_skin_textures.clear();
                self.push_toast(format!("Saved '{}' to Skin History.", name), false);
            }
            Err(e) => {
                self.push_toast(format!("Failed saving history: {}", e), true);
            }
        }
    }

    pub fn export_editor_skin_png(&mut self) {
        let filename = format!(
            "{}.png",
            if self.skin_editor_name.trim().is_empty() {
                "skin".to_string()
            } else {
                self.skin_editor_name.trim().replace(' ', "_")
            }
        );
        if let Some(dest) = rfd::FileDialog::new()
            .set_file_name(filename)
            .add_filter("PNG Skin", &["png"])
            .save_file()
        {
            match skins::encode_64x64_rgba_to_png(&self.skin_editor_rgba) {
                Ok(png) => {
                    if std::fs::write(&dest, png).is_ok() {
                        self.push_toast("Exported skin PNG.", false);
                    }
                }
                Err(e) => self.push_toast(format!("Export failed: {}", e), true),
            }
        }
    }

    pub fn steal_skin_by_username(&mut self) {
        let query = self.skin_stealer_query.trim().to_string();
        if query.is_empty() || self.skin_stealer_loading {
            return;
        }
        self.skin_stealer_loading = true;
        self.skin_stealer_error = None;
        let client = self.http.clone();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let res = skins::steal_skin_by_username(&client, &query)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(AppMessage::SkinStolen {
                load_into_editor: false,
                result: res,
            });
        });
    }

    pub fn load_my_current_skin(&mut self) {
        let Some(acc) = self.active_account().cloned() else {
            return;
        };
        if acc.kind != AccountKind::Microsoft || self.skin_stealer_loading {
            return;
        }
        self.skin_stealer_loading = true;
        let client = self.http.clone();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let res = skins::fetch_skin_by_uuid(&client, &acc.uuid, Some(&acc.username))
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(AppMessage::SkinStolen {
                load_into_editor: true,
                result: res,
            });
        });
    }

    // ---- Instance Custom Icon helpers ----

    pub fn ensure_instance_icon(
        &mut self,
        ctx: &egui::Context,
        inst: &Instance,
    ) -> Option<egui::TextureHandle> {
        let rel = inst.custom_icon.as_deref()?;
        if let Some(tex) = self.instance_icon_textures.get(&inst.id) {
            return Some(tex.clone());
        }
        if self.instance_icon_failed.contains(&inst.id) {
            return None;
        }
        let path = self.storage.instance_custom_icon_path(&inst.id, rel);
        let Ok(bytes) = std::fs::read(&path) else {
            self.instance_icon_failed.insert(inst.id.clone());
            return None;
        };
        let Ok(img) = image::load_from_memory(&bytes) else {
            self.instance_icon_failed.insert(inst.id.clone());
            return None;
        };
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        let color_img =
            egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba.into_raw());
        let tex = ctx.load_texture(
            format!("inst_icon_{}", inst.id),
            color_img,
            egui::TextureOptions::LINEAR,
        );
        self.instance_icon_textures
            .insert(inst.id.clone(), tex.clone());
        Some(tex)
    }

    pub fn pick_custom_icon_for_instance(&mut self, instance_id: &str) {
        let Some(src) = rfd::FileDialog::new()
            .add_filter("Image", &["png", "jpg", "jpeg", "webp", "gif"])
            .pick_file()
        else {
            return;
        };

        match self.storage.set_instance_custom_icon(instance_id, &src) {
            Ok(rel) => {
                if let Some(inst) = self.instances.iter_mut().find(|i| i.id == instance_id) {
                    inst.custom_icon = Some(rel);
                }
                self.instance_icon_textures.remove(instance_id);
                self.instance_icon_failed.remove(instance_id);
                let _ = self.storage.save_instances(&self.instances);
                self.push_toast("Custom icon updated.", false);
            }
            Err(e) => {
                self.push_toast(format!("Could not load icon: {}", e), true);
            }
        }
    }

    pub fn reset_custom_icon_for_instance(&mut self, instance_id: &str) {
        if let Some(inst) = self.instances.iter_mut().find(|i| i.id == instance_id) {
            if let Some(rel) = inst.custom_icon.take() {
                self.storage.clear_instance_custom_icon(instance_id, &rel);
            }
        }
        self.instance_icon_textures.remove(instance_id);
        let _ = self.storage.save_instances(&self.instances);
        self.push_toast("Icon reset to default.", false);
    }

    pub fn randomize_instance_icon(&mut self, instance_id: &str) {
        let len = Palette::INSTANCE_COLORS.len();
        if let Some(inst) = self.instances.iter_mut().find(|i| i.id == instance_id) {
            if let Some(rel) = inst.custom_icon.take() {
                self.storage.clear_instance_custom_icon(instance_id, &rel);
            }
            let rand_step = (uuid::Uuid::new_v4().as_bytes()[0] as usize % (len - 1)) + 1;
            inst.icon_color_idx = (inst.icon_color_idx + rand_step) % len;
        }
        self.instance_icon_textures.remove(instance_id);
        let _ = self.storage.save_instances(&self.instances);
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
            let _ = tx.send(AppMessage::UpdateCheckFinished {
                manual,
                result: res,
            });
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
        self.create_custom_icon_path = None;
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
        let mut inst = Instance::new(
            name.clone(),
            self.create_mc_version.clone(),
            self.create_loader,
            loader_ver,
            self.create_color_idx,
        );
        let _ = self.storage.ensure_instance_dirs(&inst.id);

        if let Some(ref icon_src) = self.create_custom_icon_path {
            if let Ok(rel) = self.storage.set_instance_custom_icon(&inst.id, icon_src) {
                inst.custom_icon = Some(rel);
            }
        }

        let new_id = inst.id.clone();
        self.instances.insert(0, inst);
        self.instance_mod_counts.insert(new_id.clone(), 0);
        let _ = self.storage.save_instances(&self.instances);
        if self.modrinth_target_instance_id.is_none() {
            self.select_modrinth_target_instance(&new_id);
        }
        self.create_custom_icon_path = None;
        self.show_create_modal = false;
        self.push_toast(format!("Created '{}'.", name), false);
    }

    pub fn open_instance_detail(&mut self, instance_id: &str) {
        self.detail_tab = InstanceDetailTab::Content;
        self.detail_content_type = ModrinthProjectType::Mod;
        self.detail_mod_search.clear();
        self.detail_filter_disabled_only = false;
        self.confirm_delete_instance_id = None;
        self.detail_mods.clear();
        self.detail_installed_norm_keys.clear();
        self.detail_installed_norm_stems.clear();
        self.detail_folder_counts.clear();
        self.detail_folder_counts_inst = None;
        self.active_tab = ActiveTab::InstanceDetail(instance_id.to_string());
        self.scan_current_detail_content(instance_id);
    }

    pub fn scan_current_detail_content(&mut self, instance_id: &str) {
        self.detail_scanning = true;
        let storage = self.storage.clone();
        let inst_id = instance_id.to_string();
        let content_type = self.detail_content_type;
        let tx = self.tx.clone();
        self.runtime.spawn_blocking(move || {
            let mods = match content_type {
                ModrinthProjectType::Mod => storage.scan_instance_mods(&inst_id),
                other => storage.scan_instance_pack_files(&inst_id, other.instance_subdir()),
            };
            let _ = tx.send(AppMessage::DetailContentScanned {
                instance_id: inst_id,
                content_type,
                mods,
            });
        });
    }

    fn rebuild_installed_lookup_cache(&mut self) {
        self.detail_installed_norm_keys.clear();
        self.detail_installed_norm_stems.clear();
        for m in &self.detail_mods {
            if let Some(ref mid) = m.mod_id {
                let nm = norm_mod_key(mid);
                if !nm.is_empty() {
                    self.detail_installed_norm_keys.insert(nm);
                }
            }
            let dn = norm_mod_key(&m.display_name);
            if !dn.is_empty() {
                self.detail_installed_norm_keys.insert(dn);
            }
            let stem = norm_mod_key(
                m.file_name
                    .trim_end_matches(".disabled")
                    .trim_end_matches(".jar")
                    .trim_end_matches(".zip"),
            );
            if !stem.is_empty() {
                self.detail_installed_norm_stems.push(stem);
            }
        }
    }

    /// Returns the cached texture for `self.detail_mods[idx]` (decoding embedded `.jar`/`.zip`
    /// icon bytes once and immediately releasing raw PNG bytes, or falling back to Modrinth icon URL).
    pub fn ensure_installed_mod_icon_at(
        &mut self,
        ctx: &egui::Context,
        idx: usize,
    ) -> Option<egui::TextureHandle> {
        let key = self.detail_mods.get(idx)?.path.to_string_lossy().to_string();
        if let Some(tex) = self.mod_icon_textures.get(&key) {
            return Some(tex.clone());
        }
        if !self.mod_icon_failed.contains(&key) {
            if let Some(bytes) = self.detail_mods[idx].icon_bytes.take() {
                if let Ok(img) = image::load_from_memory(&bytes) {
                    let (orig_w, orig_h) = (img.width(), img.height());
                    let filter = if orig_w <= 64 && orig_h <= 64 {
                        image::imageops::FilterType::Nearest
                    } else {
                        image::imageops::FilterType::Triangle
                    };
                    let resized = img.resize_to_fill(64, 64, filter);
                    let rgba = resized.to_rgba8();
                    let (w, h) = rgba.dimensions();
                    let color_img = egui::ColorImage::from_rgba_unmultiplied(
                        [w as usize, h as usize],
                        &rgba.into_raw(),
                    );
                    let tex_opts = if orig_w <= 64 && orig_h <= 64 {
                        egui::TextureOptions::NEAREST
                    } else {
                        egui::TextureOptions::LINEAR
                    };
                    let tex = ctx.load_texture(format!("mod_icon_{}", key), color_img, tex_opts);
                    self.mod_icon_textures.insert(key, tex.clone());
                    return Some(tex);
                } else {
                    self.mod_icon_failed.insert(key.clone());
                }
            }
        }
        if let Some(url) = self.mod_icon_urls.get(&key).cloned() {
            if let Some(tex) = self.icon_textures.get(&url) {
                return Some(tex.clone());
            }
            self.ensure_icon_requested(&url);
        }
        None
    }

    pub fn open_inline_add_content(&mut self, instance_id: &str, ptype: ModrinthProjectType) {
        self.select_modrinth_target_instance(instance_id);
        self.modrinth_type = ptype;
        self.detail_content_type = ptype;
        self.modrinth_query.clear();
        self.inline_unlock_version = false;
        self.inline_unlock_loader = false;
        self.inline_env_client = false;
        self.inline_env_server = false;
        self.inline_categories.clear();
        self.scan_current_detail_content(instance_id);
        self.detail_tab = InstanceDetailTab::AddContent;
        self.trigger_inline_content_search(true);
    }

    pub fn trigger_inline_content_search(&mut self, reset: bool) {
        if reset {
            self.modrinth_offset = 0;
            self.modrinth_hits.clear();
            self.modrinth_loading = true;
        }
        self.modrinth_error = None;

        let q = ModrinthSearchQuery {
            query: self.modrinth_query.clone(),
            project_type: self.modrinth_type,
            loader: if self.modrinth_type == ModrinthProjectType::Mod {
                self.modrinth_loader_filter
            } else {
                None
            },
            mc_version: (!self.modrinth_mc_version_filter.trim().is_empty())
                .then(|| self.modrinth_mc_version_filter.clone()),
            categories: self.inline_categories.clone(),
            client_env: self.inline_env_client,
            server_env: self.inline_env_server,
            sort: self.modrinth_sort,
            offset: self.modrinth_offset,
            limit: 20,
        };
        let client = self.http.clone();
        let tx = self.tx.clone();
        let append = !reset;

        self.runtime.spawn(async move {
            let res = modrinth::search_projects(&client, &q)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(AppMessage::ModrinthSearchDone {
                append,
                result: res,
            });
        });
    }

    pub fn is_modrinth_hit_installed(&self, hit: &ModrinthSearchHit) -> bool {
        let hit_slug = norm_mod_key(&hit.slug);
        let hit_title = norm_mod_key(&hit.title);
        if hit_slug.is_empty() && hit_title.is_empty() {
            return false;
        }
        if (!hit_slug.is_empty() && self.detail_installed_norm_keys.contains(&hit_slug))
            || (!hit_title.is_empty() && self.detail_installed_norm_keys.contains(&hit_title))
        {
            return true;
        }
        if !hit_slug.is_empty() {
            return self
                .detail_installed_norm_stems
                .iter()
                .any(|stem| stem.starts_with(&hit_slug));
        }
        false
    }

    pub fn open_export_modal(&mut self, instance_id: &str, fmt: ExportFormat) {
        let Some(inst) = self.instances.iter().find(|i| i.id == instance_id).cloned() else {
            return;
        };
        let author = self
            .active_account()
            .map(|a| a.username.clone())
            .unwrap_or_else(|| "Player".to_string());
        let mut opts = ExportOptions::from_instance(&inst, author);
        opts.format = fmt;
        self.export_options = opts;
        self.export_modal_instance_id = Some(instance_id.to_string());
    }

    pub fn start_export_modpack(&mut self, instance_id: &str, opts: ExportOptions) {
        let Some(inst) = self.instances.iter().find(|i| i.id == instance_id).cloned() else {
            return;
        };
        let safe_name = opts
            .pack_name
            .trim()
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect::<String>();
        let default_file = format!(
            "{}-{}.{}",
            if safe_name.is_empty() { "modpack" } else { &safe_name },
            opts.pack_version.trim(),
            opts.format.extension()
        );
        let filter_label = match opts.format {
            ExportFormat::ModrinthMrpack => "Modrinth Modpack (.mrpack)",
            ExportFormat::CurseForgeZip => "CurseForge Modpack (.zip)",
        };
        let Some(dest) = rfd::FileDialog::new()
            .set_file_name(default_file)
            .add_filter(filter_label, &[opts.format.extension()])
            .save_file()
        else {
            return;
        };

        self.export_modal_instance_id = None;
        self.progress = ProgressState {
            active: true,
            title: format!("Exporting {}", inst.name),
            detail: "Starting export...".to_string(),
            fraction: 0.05,
        };

        let client = self.http.clone();
        let storage = self.storage.clone();
        let tx = self.tx.clone();
        let title_p = format!("Exporting {}", inst.name);

        self.runtime.spawn(async move {
            let tx_p = tx.clone();
            let res = export::export_instance_modpack(
                &client,
                &storage,
                &inst,
                &opts,
                &dest,
                move |detail, frac| {
                    let _ = tx_p.send(AppMessage::ModpackInstallProgress {
                        title: title_p.clone(),
                        detail: detail.to_string(),
                        fraction: frac,
                    });
                },
            )
            .await
            .map_err(|e| e.to_string());
            let _ = tx.send(AppMessage::ExportFinished(res));
        });
    }

    pub fn open_rename_modal(&mut self, instance_id: &str) {
        if self.instances.iter().any(|i| i.id == instance_id) {
            self.rename_modal_instance_id = Some(instance_id.to_string());
            self.icon_customize_open = false;
            self.confirm_delete_instance_id = None;
        }
    }

    pub fn duplicate_instance(&mut self, instance_id: &str) {
        let Some(src) = self.instances.iter().find(|i| i.id == instance_id).cloned() else {
            return;
        };
        let mut copy = src.clone();
        copy.id = uuid::Uuid::new_v4().to_string();
        copy.name = format!("{} (Copy)", src.name);
        copy.created_at = Utc::now();
        copy.last_played = None;
        copy.play_time_secs = 0;

        if let Err(e) = self.storage.duplicate_instance_files(&src.id, &copy.id) {
            self.push_toast(format!("Duplicate failed: {}", e), true);
            return;
        }
        let copy_name = copy.name.clone();
        self.instances.insert(0, copy);
        let _ = self.storage.save_instances(&self.instances);
        self.refresh_all_instance_mod_counts();
        self.push_toast(format!("Duplicated as '{}'.", copy_name), false);
    }

    pub fn delete_instance(&mut self, instance_id: &str) {
        self.instances.retain(|i| i.id != instance_id);
        self.instance_icon_textures.remove(instance_id);
        self.instance_icon_failed.remove(instance_id);
        self.instance_mod_counts.remove(instance_id);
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
            self.modrinth_loader_filter =
                (inst.loader != LoaderType::Vanilla).then_some(inst.loader);
        }
    }

    pub fn trigger_modrinth_search(&mut self, reset: bool) {
        if reset {
            self.modrinth_offset = 0;
            self.modrinth_hits.clear();
            self.modrinth_loading = true;
        }
        self.modrinth_error = None;

        let q = ModrinthSearchQuery {
            query: self.modrinth_query.clone(),
            project_type: self.modrinth_type,
            loader: self.modrinth_loader_filter,
            mc_version: (!self.modrinth_mc_version_filter.trim().is_empty())
                .then(|| self.modrinth_mc_version_filter.clone()),
            categories: Vec::new(),
            client_env: false,
            server_env: false,
            sort: self.modrinth_sort,
            offset: self.modrinth_offset,
            limit: 20,
        };
        let client = self.http.clone();
        let tx = self.tx.clone();
        let append = !reset;

        self.runtime.spawn(async move {
            let res = modrinth::search_projects(&client, &q)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(AppMessage::ModrinthSearchDone {
                append,
                result: res,
            });
        });
    }

    pub fn open_versions_modal(&mut self, hit: ModrinthSearchHit) {
        let project_id = hit.project_id.clone();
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
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let res =
                modrinth::get_project_versions(&client, &project_id, loader, mc_ver.as_deref())
                    .await
                    .map_err(|e| e.to_string());
            let _ = tx.send(AppMessage::ModrinthVersionsLoaded {
                project_id,
                result: res,
            });
        });
    }

    pub fn quick_install_hit(&mut self, hit: ModrinthSearchHit) {
        if self.modrinth_type == ModrinthProjectType::Modpack {
            self.start_modpack_install(hit, None);
        } else {
            self.start_project_install(hit, None);
        }
    }

    pub fn install_specific_version(&mut self, hit: ModrinthSearchHit, ver: ModrinthVersion) {
        if self.modrinth_type == ModrinthProjectType::Modpack {
            self.start_modpack_install(hit, Some(ver));
        } else {
            self.start_project_install(hit, Some(ver));
        }
    }

    fn start_project_install(
        &mut self,
        hit: ModrinthSearchHit,
        explicit_ver: Option<ModrinthVersion>,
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

        let pid = hit.project_id.clone();
        let title = hit.title.clone();
        let ptype = self.modrinth_type;
        self.installing_modrinth_ids.insert(pid.clone());
        self.push_log(
            LogLevel::System,
            format!("Installing '{}' into '{}'...", title, inst.name),
        );

        let client = self.http.clone();
        let storage = self.storage.clone();
        let tx = self.tx.clone();
        let inst_id = inst.id.clone();

        self.runtime.spawn(async move {
            let res = modrinth::install_project_to_instance(
                &client,
                &storage,
                &inst,
                &pid,
                ptype,
                explicit_ver,
            )
            .await
            .map_err(|e| e.to_string());
            let _ = tx.send(AppMessage::ModrinthInstallFinished {
                project_id: pid,
                instance_id: inst_id,
                title,
                result: res,
            });
        });
    }

    fn start_modpack_install(
        &mut self,
        hit: ModrinthSearchHit,
        explicit_ver: Option<ModrinthVersion>,
    ) {
        let pid = hit.project_id.clone();
        let title = hit.title.clone();
        let icon_url = hit.icon_url.clone();
        self.installing_modrinth_ids.insert(pid.clone());
        self.progress = ProgressState {
            active: true,
            title: format!("Installing {}", title),
            detail: "Starting download...".to_string(),
            fraction: 0.05,
        };
        self.push_log(
            LogLevel::System,
            format!("Downloading Modrinth modpack '{}'...", title),
        );

        let client = self.http.clone();
        let storage = self.storage.clone();
        let concurrency = self.settings.concurrent_downloads;
        let tx = self.tx.clone();

        self.runtime.spawn(async move {
            let tx_prog = tx.clone();
            let title_prog = format!("Installing {}", title);
            let res = modrinth::install_modpack_from_modrinth(
                &client,
                &storage,
                &pid,
                &title,
                icon_url.as_deref(),
                explicit_ver,
                concurrency,
                move |detail, frac| {
                    let _ = tx_prog.send(AppMessage::ModpackInstallProgress {
                        title: title_prog.clone(),
                        detail: detail.to_string(),
                        fraction: frac,
                    });
                },
            )
            .await
            .map_err(|e| e.to_string());
            let _ = tx.send(AppMessage::ModpackInstallFinished {
                project_id: pid,
                result: res,
            });
        });
    }

    pub fn import_local_pack_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Modpacks (.mrpack, CurseForge .zip)", &["mrpack", "zip"])
            .pick_file()
        else {
            return;
        };

        let kind = match cf_import::detect_local_pack_kind(&path) {
            Ok(k) => k,
            Err(e) => {
                self.push_toast(format!("{}", e), true);
                return;
            }
        };

        let file_label = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "modpack".to_string());

        self.progress = ProgressState {
            active: true,
            title: format!("Importing {}", file_label),
            detail: "Reading archive...".to_string(),
            fraction: 0.05,
        };

        let client = self.http.clone();
        let storage = self.storage.clone();
        let concurrency = self.settings.concurrent_downloads;
        let cf_key = self.settings.curseforge_api_key.clone();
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

            match kind {
                LocalPackKind::ModrinthMrpack => {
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
                        project_id: "local-mrpack".to_string(),
                        result: res,
                    });
                }
                LocalPackKind::CurseForgeZip => {
                    let res = cf_import::import_curseforge_zip(
                        &client,
                        &storage,
                        &path,
                        &cf_key,
                        concurrency,
                        prog_cb,
                    )
                    .await
                    .map_err(|e| e.to_string());
                    let _ = tx.send(AppMessage::CurseForgeZipFinished(res));
                }
            }
        });
    }

    pub fn ensure_icon_requested(&mut self, url: &str) {
        if self.icon_textures.contains_key(url)
            || self.icon_in_flight.contains(url)
            || self.icon_failed.contains(url)
        {
            return;
        }
        self.icon_in_flight.insert(url.to_string());
        let url_owned = url.to_string();
        let client = self.http.clone();
        let tx = self.tx.clone();

        self.runtime.spawn(async move {
            let mut decoded = None;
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
                            decoded = Some((rgba.into_raw(), w as usize, h as usize));
                        }
                    }
                }
            }
            if let Some((rgba, width, height)) = decoded {
                let _ = tx.send(AppMessage::IconLoaded {
                    url: url_owned,
                    rgba,
                    width,
                    height,
                });
            } else {
                let _ = tx.send(AppMessage::IconFailed(url_owned));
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
        self.storage.delete_account_tokens(id);
        self.accounts.retain(|a| a.id != id);
        if self.settings.active_account_id.as_deref() == Some(id) {
            self.settings.active_account_id = self.accounts.first().map(|a| a.id.clone());
        }
        let _ = self.storage.save_accounts(&self.accounts);
        let _ = self.storage.save_settings(&self.settings);
        self.push_toast("Account removed.", false);
    }

    /// Opens the Modrinth-style standalone Microsoft Sign-In popout window.
    pub fn start_microsoft_popout_login(&mut self) {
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
            let res = auth::login_with_popout_window(&client, &client_id, cancel)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(AppMessage::MsLoginFinished(res));
        });
    }

    /// Fallback Microsoft device-code login.
    pub fn start_microsoft_device_code_login(&mut self) {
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
                                    format!(
                                        "Could not load {} versions: {}",
                                        loader.display_name(),
                                        e
                                    ),
                                    true,
                                );
                            }
                        }
                    }
                }
                AppMessage::ModrinthSearchDone { append, result } => {
                    self.modrinth_loading = false;
                    match result {
                        Ok(resp) => {
                            self.modrinth_total_hits = resp.total_hits;
                            self.modrinth_offset = resp.offset + resp.hits.len() as u32;
                            if append {
                                self.modrinth_hits.extend(resp.hits);
                            } else {
                                self.modrinth_hits = resp.hits;
                            }
                        }
                        Err(e) => {
                            self.modrinth_error = Some(e);
                        }
                    }
                }
                AppMessage::ModrinthVersionsLoaded { project_id, result } => {
                    if self
                        .modrinth_inspect_hit
                        .as_ref()
                        .map(|h| h.project_id == project_id)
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
                    project_id,
                    instance_id,
                    title,
                    result,
                } => {
                    self.installing_modrinth_ids.remove(&project_id);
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
                                self.scan_current_detail_content(&instance_id);
                            } else {
                                self.refresh_all_instance_mod_counts();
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
                AppMessage::ModpackInstallFinished { project_id, result } => {
                    self.installing_modrinth_ids.remove(&project_id);
                    self.progress.active = false;
                    match result {
                        Ok(inst) => {
                            let name = inst.name.clone();
                            self.instances.insert(0, inst);
                            let _ = self.storage.save_instances(&self.instances);
                            self.refresh_all_instance_mod_counts();
                            self.push_toast(format!("Installed '{}'.", name), false);
                            self.active_tab = ActiveTab::Home;
                        }
                        Err(e) => {
                            self.push_toast(format!("Modpack failed: {}", e), true);
                            self.push_log(LogLevel::Error, format!("Modpack error: {}", e));
                        }
                    }
                }
                AppMessage::CurseForgeZipFinished(res) => {
                    self.progress.active = false;
                    match res {
                        Ok(report) => {
                            let name = report.instance.name.clone();
                            self.instances.insert(0, report.instance.clone());
                            let _ = self.storage.save_instances(&self.instances);
                            self.refresh_all_instance_mod_counts();
                            self.push_log(
                                LogLevel::System,
                                format!(
                                    "Imported CurseForge zip '{}': {} override file(s), {} mod(s) downloaded, {} remaining.",
                                    name,
                                    report.extracted_overrides,
                                    report.downloaded_mods,
                                    report.missing_mods.len()
                                ),
                            );
                            if !report.missing_mods.is_empty() {
                                self.cf_import_modal = Some(report);
                            } else {
                                self.push_toast(format!("Imported '{}'.", name), false);
                            }
                            self.active_tab = ActiveTab::Home;
                        }
                        Err(e) => {
                            self.push_toast(format!("CurseForge import failed: {}", e), true);
                            self.push_log(LogLevel::Error, format!("CF zip import failed: {}", e));
                        }
                    }
                }
                AppMessage::ExportFinished(res) => {
                    self.progress.active = false;
                    match res {
                        Ok(sum) => {
                            let fname = sum
                                .output_path
                                .file_name()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_else(|| "modpack".to_string());
                            self.push_toast(format!("Exported {}!", fname), false);
                            self.push_log(
                                LogLevel::System,
                                format!(
                                    "Exported {} ({:?}): {} Modrinth ref(s), {} override file(s).",
                                    sum.output_path.display(),
                                    sum.format,
                                    sum.modrinth_referenced_count,
                                    sum.override_files_count
                                ),
                            );
                        }
                        Err(e) => {
                            self.push_toast(format!("Export failed: {}", e), true);
                            self.push_log(LogLevel::Error, format!("Export failed: {}", e));
                        }
                    }
                }
                AppMessage::AccountAvatarFetched {
                    account_id,
                    png_bytes,
                } => {
                    self.account_avatar_in_flight.remove(&account_id);
                    self.account_avatar_missing.remove(&account_id);
                    if self.storage.save_account_avatar(&account_id, &png_bytes).is_ok() {
                        self.account_avatar_textures.remove(&account_id);
                    }
                }
                AppMessage::AccountAvatarFailed(account_id) => {
                    self.account_avatar_in_flight.remove(&account_id);
                    self.account_avatar_missing.insert(account_id);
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
                AppMessage::IconFailed(url) => {
                    self.icon_in_flight.remove(&url);
                    self.icon_failed.insert(url);
                }
                AppMessage::ModIconsResolved(items) => {
                    for (path_key, url) in items {
                        self.mod_icon_urls.insert(path_key, url.clone());
                        self.ensure_icon_requested(&url);
                    }
                }
                AppMessage::DetailContentScanned {
                    instance_id,
                    content_type,
                    mods,
                } => {
                    self.detail_scanning = false;
                    if content_type == ModrinthProjectType::Mod {
                        self.instance_mod_counts
                            .insert(instance_id.clone(), mods.len());
                    }
                    if self.active_tab == ActiveTab::InstanceDetail(instance_id)
                        && self.detail_content_type == content_type
                    {
                        self.detail_mods = mods;
                        self.rebuild_installed_lookup_cache();

                        let mut to_lookup: Vec<(String, PathBuf)> = Vec::new();
                        for m in &self.detail_mods {
                            if m.icon_bytes.is_some() {
                                continue;
                            }
                            let key = m.path.to_string_lossy().to_string();
                            if self.mod_icon_textures.contains_key(&key)
                                || self.mod_icon_urls.contains_key(&key)
                                || self.mod_icon_lookup_attempted.contains(&key)
                            {
                                continue;
                            }
                            self.mod_icon_lookup_attempted.insert(key.clone());
                            to_lookup.push((key, m.path.clone()));
                        }

                        if !to_lookup.is_empty() {
                            let client = self.http.clone();
                            let tx = self.tx.clone();
                            self.runtime.spawn(async move {
                                use sha1::Digest as _;
                                let mut hash_to_keys: HashMap<String, Vec<String>> = HashMap::new();
                                for (key, path) in to_lookup {
                                    if let Ok(bytes) = tokio::fs::read(&path).await {
                                        let mut h = sha1::Sha1::new();
                                        h.update(&bytes);
                                        let sha1_hex = hex::encode(h.finalize());
                                        hash_to_keys.entry(sha1_hex).or_default().push(key);
                                    }
                                }
                                if hash_to_keys.is_empty() {
                                    return;
                                }
                                let hashes: Vec<String> = hash_to_keys.keys().cloned().collect();
                                let mut resolved = Vec::new();
                                for chunk in hashes.chunks(100) {
                                    if let Ok(found) =
                                        modrinth::lookup_icons_by_sha1(&client, chunk).await
                                    {
                                        for (sha1_hex, icon_url) in found {
                                            if let Some(keys) = hash_to_keys.get(&sha1_hex) {
                                                for k in keys {
                                                    resolved.push((k.clone(), icon_url.clone()));
                                                }
                                            }
                                        }
                                    }
                                }
                                if !resolved.is_empty() {
                                    let _ = tx.send(AppMessage::ModIconsResolved(resolved));
                                }
                            });
                        }
                    }
                }
                AppMessage::DetailFolderCountsScanned {
                    instance_id,
                    counts,
                } => {
                    if self.active_tab == ActiveTab::InstanceDetail(instance_id) {
                        self.detail_folder_counts = counts;
                    }
                }
                AppMessage::InstanceModCountsScanned(counts) => {
                    self.instance_mod_counts = counts;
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
                            let uuid = acc.uuid.clone();
                            let active_cape = acc.active_cape().map(|c| c.id.clone());
                            let replaced_ids: Vec<String> = self
                                .accounts
                                .iter()
                                .filter(|a| a.uuid == acc.uuid && a.id != acc.id)
                                .map(|a| a.id.clone())
                                .collect();
                            for old_id in replaced_ids {
                                self.storage.delete_account_tokens(&old_id);
                            }
                            self.accounts.retain(|a| a.uuid != acc.uuid);
                            self.accounts.push(acc);
                            self.settings.active_account_id = Some(id.clone());
                            self.selected_cape_id = active_cape;
                            self.capes_synced_account_id = Some(id.clone());
                            self.skin_3d_dirty = true;
                            let _ = self.storage.save_accounts(&self.accounts);
                            let _ = self.storage.save_settings(&self.settings);
                            self.push_toast(format!("Signed in as {}.", name), false);

                            // Silently pull current account skin into editor, history & sidebar head avatar
                            let client = self.http.clone();
                            let tx = self.tx.clone();
                            let uname = name.clone();
                            let acc_id_clone = id.clone();
                            self.runtime.spawn(async move {
                                if let Ok(s) =
                                    skins::fetch_skin_by_uuid(&client, &uuid, Some(&uname)).await
                                {
                                    let _ = tx.send(AppMessage::AccountAvatarFetched {
                                        account_id: acc_id_clone,
                                        png_bytes: s.png_bytes.clone(),
                                    });
                                    let _ = tx.send(AppMessage::SkinStolen {
                                        load_into_editor: true,
                                        result: Ok(s),
                                    });
                                }
                            });
                        }
                        Err(e) => {
                            self.push_toast(e, true);
                        }
                    }
                }
                AppMessage::SkinStolen {
                    load_into_editor,
                    result,
                } => {
                    self.skin_stealer_loading = false;
                    match result {
                        Ok(stolen) => {
                            if load_into_editor {
                                self.load_skin_into_editor(
                                    stolen.username.clone(),
                                    stolen.variant,
                                    &stolen.png_bytes,
                                );
                                if let Ok(updated) = self.storage.record_skin_in_history(
                                    stolen.username.clone(),
                                    stolen.variant,
                                    "Account".to_string(),
                                    &stolen.png_bytes,
                                ) {
                                    self.skin_history = updated;
                                    self.history_skin_textures.clear();
                                    self.active_skin_sha256 =
                                        Some(skins::sha256_hex(&stolen.png_bytes));
                                }
                                if let Some(acc) = self.active_account().cloned() {
                                    if self
                                        .storage
                                        .save_account_avatar(&acc.id, &stolen.png_bytes)
                                        .is_ok()
                                    {
                                        self.account_avatar_textures.remove(&acc.id);
                                    }
                                }
                            } else {
                                self.skin_stealer_result = Some(stolen);
                                self.stolen_preview_key = None;
                            }
                        }
                        Err(e) => {
                            if !load_into_editor {
                                self.skin_stealer_error = Some(e);
                            } else {
                                self.push_toast(format!("Could not load skin: {}", e), true);
                            }
                        }
                    }
                }
                AppMessage::SkinApplied {
                    name,
                    variant,
                    source,
                    png_bytes,
                    result,
                } => {
                    self.skin_uploading = false;
                    match result {
                        Ok(updated_acc) => {
                            let acc_id = updated_acc.id.clone();
                            if let Some(existing) =
                                self.accounts.iter_mut().find(|a| a.id == acc_id)
                            {
                                *existing = updated_acc;
                                let _ = self.storage.save_accounts(&self.accounts);
                            }
                            if self.storage.save_account_avatar(&acc_id, &png_bytes).is_ok() {
                                self.account_avatar_textures.remove(&acc_id);
                            }
                            if let Ok(updated_hist) = self.storage.record_skin_in_history(
                                name.clone(),
                                variant,
                                source,
                                &png_bytes,
                            ) {
                                self.skin_history = updated_hist;
                                self.history_skin_textures.clear();
                                self.active_skin_sha256 = Some(skins::sha256_hex(&png_bytes));
                            }
                            self.push_toast(
                                format!("Applied '{}' to your Minecraft account!", name),
                                false,
                            );
                        }
                        Err(e) => {
                            self.push_toast(format!("Skin upload failed: {}", e), true);
                            self.push_log(LogLevel::Error, format!("Skin upload failed: {}", e));
                        }
                    }
                }
                AppMessage::OfficialDefaultSkinsLoaded(res) => {
                    self.default_skins_loading = false;
                    match res {
                        Ok(list) => {
                            self.default_skin_textures.clear();
                            if self.skin_history.is_empty() && self.active_skin_sha256.is_none() {
                                if let Some(steve) = list.first() {
                                    self.skin_editor_rgba = steve.rgba.clone();
                                    self.skin_editor_variant = steve.variant;
                                    self.skin_editor_name = steve.name.clone();
                                    self.skin_3d_dirty = true;
                                }
                            }
                            self.official_default_skins = list;
                        }
                        Err(e) => {
                            self.default_skins_error = Some(e);
                        }
                    }
                }
                AppMessage::AccountCapesLoaded(res) => {
                    self.capes_loading = false;
                    match res {
                        Ok(updated_acc) => {
                            let active_cape = updated_acc.active_cape().map(|c| c.id.clone());
                            if let Some(existing) =
                                self.accounts.iter_mut().find(|a| a.id == updated_acc.id)
                            {
                                *existing = updated_acc;
                                let _ = self.storage.save_accounts(&self.accounts);
                            }
                            self.selected_cape_id = active_cape;
                            self.skin_3d_dirty = true;
                        }
                        Err(e) => {
                            self.push_log(LogLevel::Warn, format!("Could not load capes: {}", e));
                        }
                    }
                }
                AppMessage::CapeTextureLoaded { cape_id, png_bytes } => {
                    self.cape_in_flight.remove(&cape_id);
                    self.cape_failed.remove(&cape_id);
                    if let Some(rgba64) = skins::decode_cape_to_64x32_rgba(&png_bytes) {
                        self.cape_rgba_cache.insert(cape_id.clone(), rgba64);
                        if self.selected_cape_id.as_deref() == Some(cape_id.as_str()) {
                            self.skin_3d_dirty = true;
                        }
                    }
                    if let Some((w, h, prev)) = skins::render_cape_preview_10x16(&png_bytes) {
                        let tex = ctx.load_texture(
                            format!("cape_prev_{}", cape_id),
                            egui::ColorImage::from_rgba_unmultiplied([w, h], &prev),
                            egui::TextureOptions::NEAREST,
                        );
                        self.cape_preview_textures.insert(cape_id, tex);
                    }
                }
                AppMessage::CapeTextureFailed(cape_id) => {
                    self.cape_in_flight.remove(&cape_id);
                    self.cape_failed.insert(cape_id);
                }
                AppMessage::CapeApplied { cape_name, result } => {
                    self.cape_applying = false;
                    match result {
                        Ok(updated_acc) => {
                            let active_cape = updated_acc.active_cape().map(|c| c.id.clone());
                            if let Some(existing) =
                                self.accounts.iter_mut().find(|a| a.id == updated_acc.id)
                            {
                                *existing = updated_acc;
                                let _ = self.storage.save_accounts(&self.accounts);
                            }
                            self.selected_cape_id = active_cape;
                            self.skin_3d_dirty = true;
                            if let Some(name) = cape_name {
                                self.push_toast(
                                    format!("Equipped '{}' cape — visible to everyone in-game!", name),
                                    false,
                                );
                            } else {
                                self.push_toast("Cape hidden in-game.", false);
                            }
                        }
                        Err(e) => {
                            // Revert preview to actual account active cape
                            self.selected_cape_id = self
                                .active_account()
                                .and_then(|a| a.active_cape())
                                .map(|c| c.id.clone());
                            self.skin_3d_dirty = true;
                            self.push_toast(format!("Cape change failed: {}", e), true);
                        }
                    }
                }
                AppMessage::MinecraftCapesRemoteFetched { png_bytes } => {
                    if let Some(bytes) = png_bytes {
                        if let Ok((entry, updated)) = self
                            .storage
                            .record_custom_cape("MinecraftCapes (Live)".to_string(), &bytes)
                        {
                            self.custom_capes = updated;
                            if let Some(rgba64) = skins::decode_cape_to_64x32_rgba(&bytes) {
                                self.cape_rgba_cache.insert(entry.id.clone(), rgba64);
                            }
                            self.cape_preview_textures.remove(&entry.id);
                            if self.selected_cape_id.is_none() {
                                self.selected_cape_id = Some(entry.id);
                                self.skin_3d_dirty = true;
                            }
                        }
                    }
                }
                AppMessage::CapeModInstallFinished {
                    instance_id,
                    mod_name,
                    instance_name,
                    result,
                } => {
                    self.installing_cape_mod_key = None;
                    match result {
                        Ok(files) => {
                            self.push_toast(
                                format!("Installed {} into '{}'!", mod_name, instance_name),
                                false,
                            );
                            self.push_log(
                                LogLevel::System,
                                format!("Installed {} into '{}': {:?}", mod_name, instance_name, files),
                            );
                            if self.active_tab == ActiveTab::InstanceDetail(instance_id.clone()) {
                                self.scan_current_detail_content(&instance_id);
                            } else {
                                self.refresh_all_instance_mod_counts();
                            }
                        }
                        Err(e) => {
                            self.push_toast(format!("Could not install {}: {}", mod_name, e), true);
                            self.push_log(LogLevel::Error, format!("Cape mod install failed: {}", e));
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
                                self.update_status_text =
                                    Some("You are on the latest version.".to_string());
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
                            #[cfg(target_os = "windows")]
                            std::process::exit(0);
                            #[cfg(not(target_os = "windows"))]
                            self.push_toast("Opened update download in your browser.", false);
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
        self.skin_thumbs_budget_remaining = 1;
        self.process_messages(ctx);

        let has_fast_bg_work = self.progress.active
            || self.modrinth_loading
            || self.mc_versions_loading
            || self.create_loader_versions_loading
            || self.ms_login_in_progress
            || self.update_checking
            || self.skin_stealer_loading
            || self.skin_uploading
            || self.default_skins_loading
            || self.capes_loading
            || self.cape_applying
            || self.detail_scanning
            || self.installing_cape_mod_key.is_some()
            || !self.installing_modrinth_ids.is_empty()
            || !self.icon_in_flight.is_empty()
            || !self.account_avatar_in_flight.is_empty()
            || !self.cape_in_flight.is_empty();

        if has_fast_bg_work {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        } else if self.running_instance_id.is_some() {
            // Gentle 4 Hz poll while Minecraft runs so the launcher uses near-zero CPU/GPU
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        } else if !self.toasts.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }

        ui::sidebar::render_sidebar(self, ctx);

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
                ActiveTab::Skins => ui::skins::render_skins(self, ui),
                ActiveTab::Console => ui::console::render_console(self, ui),
                ActiveTab::Accounts => ui::accounts::render_accounts(self, ui),
                ActiveTab::Settings => ui::settings::render_settings(self, ui),
            });

        if let Some(report) = self.cf_import_modal.clone() {
            let mut open = true;
            egui::Window::new(format!("Imported '{}'", report.instance.name))
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_size(egui::vec2(540.0, 420.0))
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "Instance created ({} {}) with {} override file(s) extracted.",
                            report.instance.loader.display_name(),
                            report.instance.mc_version,
                            report.extracted_overrides
                        ))
                        .strong(),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "{} external CurseForge mod(s) were referenced in manifest.json and require either a CurseForge API key in Settings or manual download into this instance's mods folder:",
                            report.missing_mods.len()
                        ))
                        .size(12.5)
                        .color(Palette::TEXT_SECONDARY),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if green_button(ui, "Open Mods Folder").clicked() {
                            let _ = open::that(self.storage.instance_mods_dir(&report.instance.id));
                        }
                        if let Some(ref html_p) = report.modlist_html_path {
                            if ui.button("Open Modlist HTML").clicked() {
                                let _ = open::that(html_p);
                            }
                        }
                        if ui.button("Open Instance").clicked() {
                            self.open_instance_detail(&report.instance.id);
                            self.cf_import_modal = None;
                        }
                    });
                    ui.add_space(8.0);
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .max_height(220.0)
                        .show(ui, |ui| {
                            for m in &report.missing_mods {
                                ui.horizontal(|ui| {
                                    let label = m.display_name.clone().unwrap_or_else(|| {
                                        format!("Project {} (File {})", m.project_id, m.file_id)
                                    });
                                    ui.label(label);
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.small_button("Open Link").clicked() {
                                                let _ = open::that(&m.url);
                                            }
                                        },
                                    );
                                });
                            }
                        });
                });
            if !open {
                self.cf_import_modal = None;
            }
        }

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

fn norm_mod_key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}
