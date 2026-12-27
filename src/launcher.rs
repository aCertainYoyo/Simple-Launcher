use crate::api::{auth, loaders, mojang};
use crate::models::{Account, AccountKind, Instance, LauncherSettings, LoaderType, LogLevel};
use crate::storage::Storage;
use anyhow::{anyhow, Context, Result};
use reqwest::Client;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};

#[derive(Debug, Clone)]
pub enum LaunchEvent {
    Progress {
        title: String,
        detail: String,
        fraction: f32,
    },
    Log {
        level: LogLevel,
        message: String,
    },
    AccountUpdated(Account),
    VersionResolved {
        instance_id: String,
        version_id: String,
    },
    ProcessStarted {
        instance_id: String,
        pid: u32,
    },
    ProcessExited {
        instance_id: String,
        code: Option<i32>,
        elapsed_secs: u64,
    },
    Failed(String),
}

pub struct PreparedLaunch {
    pub java_exe: PathBuf,
    pub jvm_args: Vec<String>,
    pub main_class: String,
    pub game_args: Vec<String>,
    pub game_dir: PathBuf,
    pub version_id: String,
}

/// Resolves Java, installs vanilla + mod loader if needed, downloads libraries/natives/assets,
/// and returns a ready-to-spawn `PreparedLaunch`.
pub async fn prepare_launch<F>(
    client: &Client,
    storage: &Storage,
    instance: &Instance,
    account: &Account,
    settings: &LauncherSettings,
    emit: F,
) -> Result<PreparedLaunch>
where
    F: Fn(LaunchEvent) + Send + Sync + 'static,
{
    let emit = Arc::new(emit);
    let send_prog = {
        let emit = emit.clone();
        move |title: &str, detail: &str, fraction: f32| {
            emit(LaunchEvent::Progress {
                title: title.to_string(),
                detail: detail.to_string(),
                fraction,
            });
        }
    };
    let send_log = {
        let emit = emit.clone();
        move |level: LogLevel, msg: String| {
            emit(LaunchEvent::Log {
                level,
                message: msg,
            });
        }
    };

    // 1. Refresh Microsoft token if expired
    let active_account = if account.kind == AccountKind::Microsoft && account.is_token_expired() {
        send_prog("Authenticating", "Refreshing Microsoft session...", 0.03);
        send_log(
            LogLevel::System,
            format!("Refreshing Microsoft token for {}...", account.username),
        );
        match auth::refresh_microsoft_account(client, &settings.azure_client_id, account).await {
            Ok(refreshed) => {
                emit(LaunchEvent::AccountUpdated(refreshed.clone()));
                refreshed
            }
            Err(e) => {
                return Err(anyhow!(
                    "Microsoft token expired and could not be refreshed: {}. Please re-login in Accounts.",
                    e
                ));
            }
        }
    } else {
        account.clone()
    };

    // 2. Ensure vanilla version JSON so we know required Java component
    send_prog(
        "Preparing Version",
        &format!("Loading Minecraft {} metadata...", instance.mc_version),
        0.06,
    );
    let vanilla_json =
        mojang::ensure_vanilla_version_json(client, storage, &instance.mc_version).await?;
    let java_component = vanilla_json
        .java_version
        .as_ref()
        .map(|jv| jv.component.clone())
        .unwrap_or_else(|| "java-runtime-delta".to_string());

    // 3. Resolve Java executable (custom override -> auto-download Mojang JRE -> system Java)
    let java_exe = resolve_java_executable(
        client,
        storage,
        instance,
        settings,
        &java_component,
        emit.clone(),
    )
    .await?;
    send_log(
        LogLevel::System,
        format!("Using Java runtime: {}", java_exe.display()),
    );

    // 4. Ensure mod loader is installed (Vanilla / Fabric / Forge / NeoForge)
    send_prog(
        "Mod Loader",
        &format!(
            "Verifying {} for Minecraft {}...",
            instance.loader.display_name(),
            instance.mc_version
        ),
        0.22,
    );
    let log_cb = {
        let send_log = send_log.clone();
        move |msg: String| send_log(LogLevel::Info, msg)
    };
    let version_id = loaders::ensure_loader_installed(
        client,
        storage,
        instance.loader,
        &instance.mc_version,
        instance.loader_version.as_deref(),
        Some(&java_exe),
        log_cb,
    )
    .await?;

    emit(LaunchEvent::VersionResolved {
        instance_id: instance.id.clone(),
        version_id: version_id.clone(),
    });

    // 5. Load merged version JSON (child + parent inheritance)
    let merged = mojang::load_merged_version_json(client, storage, &version_id).await?;

    // 6. Download client JAR, libraries, natives, and assets
    let emit_dl = emit.clone();
    let (client_jar, classpath_jars) = mojang::download_game_files(
        client,
        storage,
        &merged,
        &instance.mc_version,
        settings.concurrent_downloads,
        move |detail, frac| {
            emit_dl(LaunchEvent::Progress {
                title: "Downloading Game Files".to_string(),
                detail: detail.to_string(),
                fraction: 0.28 + frac * 0.68,
            });
        },
    )
    .await?;

    // 7. Build classpath & argument placeholders
    let game_dir = storage.ensure_instance_dirs(&instance.id)?;
    let natives_dir = storage.natives_dir(&merged.id);
    let libraries_dir = storage.libraries_dir();
    let assets_dir = storage.assets_dir();
    let asset_index_id = merged
        .asset_index
        .as_ref()
        .map(|a| a.id.clone())
        .or_else(|| merged.assets.clone())
        .unwrap_or_else(|| "legacy".to_string());

    let cp_sep = if cfg!(target_os = "windows") { ";" } else { ":" };
    let mut cp_entries: Vec<String> = classpath_jars
        .iter()
        .filter(|p| p.is_file())
        .map(|p| p.to_string_lossy().to_string())
        .collect();
    if client_jar.is_file() {
        let cj = client_jar.to_string_lossy().to_string();
        if !cp_entries.contains(&cj) {
            cp_entries.push(cj);
        }
    }
    let classpath_str = cp_entries.join(cp_sep);

    let win_w = instance.window_width.unwrap_or(settings.window_width);
    let win_h = instance.window_height.unwrap_or(settings.window_height);
    let has_custom_res = win_w > 0 && win_h > 0;

    let access_token = active_account
        .access_token
        .clone()
        .unwrap_or_else(|| "0".to_string());
    let user_type = match active_account.kind {
        AccountKind::Microsoft => "msa",
        AccountKind::Offline => "legacy",
    };

    let mut vars: HashMap<&str, String> = HashMap::new();
    vars.insert("auth_player_name", active_account.username.clone());
    vars.insert("version_name", merged.id.clone());
    vars.insert("game_directory", game_dir.to_string_lossy().to_string());
    vars.insert("assets_root", assets_dir.to_string_lossy().to_string());
    vars.insert("game_assets", assets_dir.to_string_lossy().to_string());
    vars.insert("assets_index_name", asset_index_id);
    vars.insert("auth_uuid", active_account.uuid.replace('-', ""));
    vars.insert("auth_access_token", access_token.clone());
    vars.insert("auth_session", access_token);
    vars.insert("clientid", "SimpleLauncher".to_string());
    vars.insert(
        "auth_xuid",
        active_account.xuid.clone().unwrap_or_else(|| "0".to_string()),
    );
    vars.insert("user_type", user_type.to_string());
    vars.insert(
        "version_type",
        merged
            .version_type
            .clone()
            .unwrap_or_else(|| "release".to_string()),
    );
    vars.insert("natives_directory", natives_dir.to_string_lossy().to_string());
    vars.insert("launcher_name", "SimpleLauncher".to_string());
    vars.insert("launcher_version", env!("CARGO_PKG_VERSION").to_string());
    vars.insert("classpath", classpath_str);
    vars.insert(
        "library_directory",
        libraries_dir.to_string_lossy().to_string(),
    );
    vars.insert("classpath_separator", cp_sep.to_string());
    vars.insert("resolution_width", win_w.to_string());
    vars.insert("resolution_height", win_h.to_string());
    vars.insert("user_properties", "{}".to_string());

    // JVM args: RAM + custom JVM flags + version JSON jvm args
    let min_ram = instance.min_ram_mb.unwrap_or(settings.min_ram_mb).max(256);
    let max_ram = instance
        .max_ram_mb
        .unwrap_or(settings.max_ram_mb)
        .max(min_ram);

    let mut jvm_args = vec![format!("-Xms{}M", min_ram), format!("-Xmx{}M", max_ram)];
    let custom_jvm = instance
        .custom_jvm_args
        .as_deref()
        .unwrap_or(&settings.default_jvm_args);
    for token in custom_jvm.split_whitespace() {
        jvm_args.push(token.to_string());
    }

    let mut has_cp_flag = false;
    if let Some(ref arguments) = merged.arguments {
        for entry in &arguments.jvm {
            let expanded = expand_argument_entry(entry, has_custom_res, &vars);
            for arg in expanded {
                if arg == "-cp" || arg == "-classpath" {
                    has_cp_flag = true;
                }
                jvm_args.push(arg);
            }
        }
    }

    if !has_cp_flag {
        jvm_args.push(format!(
            "-Djava.library.path={}",
            natives_dir.to_string_lossy()
        ));
        jvm_args.push("-cp".to_string());
        jvm_args.push(vars.get("classpath").cloned().unwrap_or_default());
    }

    #[cfg(target_os = "macos")]
    if !jvm_args.iter().any(|a| a == "-XstartOnFirstThread") {
        jvm_args.insert(0, "-XstartOnFirstThread".to_string());
    }

    // Game args
    let mut game_args = Vec::new();
    if let Some(ref arguments) = merged.arguments {
        for entry in &arguments.game {
            game_args.extend(expand_argument_entry(entry, has_custom_res, &vars));
        }
    } else if let Some(ref legacy_args) = merged.minecraft_arguments {
        for token in legacy_args.split_whitespace() {
            game_args.push(substitute_vars(token, &vars));
        }
        if has_custom_res {
            game_args.push("--width".to_string());
            game_args.push(win_w.to_string());
            game_args.push("--height".to_string());
            game_args.push(win_h.to_string());
        }
    }

    let main_class = merged
        .main_class
        .clone()
        .ok_or_else(|| anyhow!("Version '{}' does not define a mainClass", merged.id))?;

    send_prog("Launching", &format!("Starting {}...", instance.name), 0.98);
    Ok(PreparedLaunch {
        java_exe,
        jvm_args,
        main_class,
        game_args,
        game_dir,
        version_id,
    })
}

async fn resolve_java_executable<F>(
    client: &Client,
    storage: &Storage,
    instance: &Instance,
    settings: &LauncherSettings,
    java_component: &str,
    emit: Arc<F>,
) -> Result<PathBuf>
where
    F: Fn(LaunchEvent) + Send + Sync + 'static,
{
    // 1. Per-instance custom Java
    if let Some(ref p) = instance.custom_java_path {
        let pb = PathBuf::from(p.trim());
        if !p.trim().is_empty() && pb.is_file() {
            return Ok(pb);
        }
    }

    // 2. Global custom Java
    if !settings.custom_java_path.trim().is_empty() {
        let pb = PathBuf::from(settings.custom_java_path.trim());
        if pb.is_file() {
            return Ok(pb);
        }
    }

    // 3. Auto-download official Mojang Java runtime matching the MC version
    if settings.auto_download_java {
        let emit_java = emit.clone();
        // Use console `java.exe` with CREATE_NO_WINDOW so Minecraft logs stream into our Console cleanly
        return mojang::ensure_mojang_java_runtime(
            client,
            storage,
            java_component,
            true,
            settings.concurrent_downloads,
            move |detail, frac| {
                emit_java(LaunchEvent::Progress {
                    title: "Java Runtime".to_string(),
                    detail: detail.to_string(),
                    fraction: 0.08 + frac * 0.14,
                });
            },
        )
        .await;
    }

    // 4. Fallback: detected system Java
    let detected = mojang::detect_java_installations(storage);
    if let Some((_, p)) = detected.into_iter().next() {
        // Prefer java.exe next to javaw.exe if available for piped console logs
        let console = p.with_file_name("java.exe");
        if console.is_file() {
            return Ok(console);
        }
        return Ok(p);
    }

    Err(anyhow!(
        "No Java runtime found. Enable 'Auto-download Mojang Java' in Settings or pick a java.exe path."
    ))
}

pub fn spawn_game_process(prepared: &PreparedLaunch) -> Result<Child> {
    let mut cmd = Command::new(&prepared.java_exe);
    cmd.current_dir(&prepared.game_dir)
        .args(&prepared.jvm_args)
        .arg(&prepared.main_class)
        .args(&prepared.game_args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(target_os = "windows")]
    {
        // Hide the black console window while keeping stdout/stderr piped into our launcher Console!
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    cmd.spawn().with_context(|| {
        format!(
            "Failed to start Minecraft using Java at {}",
            prepared.java_exe.display()
        )
    })
}

/// Streams stdout & stderr from a spawned Minecraft process into `emit` until exit.
pub async fn monitor_game_process<F>(
    instance_id: String,
    mut child: Child,
    started_at: std::time::Instant,
    emit: Arc<F>,
    kill_rx: tokio::sync::oneshot::Receiver<()>,
) where
    F: Fn(LaunchEvent) + Send + Sync + 'static,
{
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let emit_out = emit.clone();
    let out_task = tokio::spawn(async move {
        if let Some(out) = stdout {
            let mut lines = BufReader::new(out).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let level = classify_log_line(&line, false);
                emit_out(LaunchEvent::Log {
                    level,
                    message: line,
                });
            }
        }
    });

    let emit_err = emit.clone();
    let err_task = tokio::spawn(async move {
        if let Some(err) = stderr {
            let mut lines = BufReader::new(err).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let level = classify_log_line(&line, true);
                emit_err(LaunchEvent::Log {
                    level,
                    message: line,
                });
            }
        }
    });

    let exit_code = tokio::select! {
        status = child.wait() => {
            status.ok().and_then(|s| s.code())
        }
        _ = kill_rx => {
            emit(LaunchEvent::Log {
                level: LogLevel::Warn,
                message: "Termination requested — stopping Minecraft process...".to_string(),
            });
            let _ = child.kill().await;
            let _ = child.wait().await;
            Some(-1)
        }
    };

    let _ = out_task.await;
    let _ = err_task.await;

    emit(LaunchEvent::ProcessExited {
        instance_id,
        code: exit_code,
        elapsed_secs: started_at.elapsed().as_secs(),
    });
}

fn classify_log_line(line: &str, is_stderr: bool) -> LogLevel {
    if line.contains("/ERROR]") || line.contains("[ERROR]") || line.contains("Exception") {
        LogLevel::Error
    } else if line.contains("/WARN]") || line.contains("[WARN]") {
        LogLevel::Warn
    } else if is_stderr {
        LogLevel::Warn
    } else {
        LogLevel::Info
    }
}

fn expand_argument_entry(
    entry: &mojang::ArgumentEntry,
    has_custom_res: bool,
    vars: &HashMap<&str, String>,
) -> Vec<String> {
    match entry {
        mojang::ArgumentEntry::Simple(s) => vec![substitute_vars(s, vars)],
        mojang::ArgumentEntry::Conditional { rules, value } => {
            if mojang::rules_match(rules, has_custom_res) {
                value
                    .clone()
                    .into_vec()
                    .into_iter()
                    .map(|s| substitute_vars(&s, vars))
                    .collect()
            } else {
                Vec::new()
            }
        }
    }
}

pub fn substitute_vars(template: &str, vars: &HashMap<&str, String>) -> String {
    let mut out = template.to_string();
    for (k, v) in vars {
        let needle = format!("${{{}}}", k);
        if out.contains(&needle) {
            out = out.replace(&needle, v);
        }
    }
    out
}

#[allow(dead_code)]
pub fn loader_requires_java_installer(loader: LoaderType) -> bool {
    matches!(loader, LoaderType::Forge | LoaderType::NeoForge)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_substitute_vars() {
        let mut vars = HashMap::new();
        vars.insert("auth_player_name", "Alex".to_string());
        vars.insert("version_name", "1.21.1".to_string());
        assert_eq!(
            substitute_vars("--username ${auth_player_name} --version ${version_name}", &vars),
            "--username Alex --version 1.21.1"
        );
    }
}
