#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{self, Color32, Margin, Rounding, Stroke, Vec2};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const LAUNCHER_EXE: &[u8] = include_bytes!("../../target/release/SimpleLauncher.exe");
const LOGO_PNG: &[u8] = include_bytes!("../../assets/logo.png");
const LOGO_ICO: &[u8] = include_bytes!("../../assets/logo.ico");
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

fn default_install_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local).join("Programs").join("SimpleLauncher")
    } else {
        PathBuf::from(r"C:\SimpleLauncher")
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let silent = args.iter().any(|a| a == "--silent" || a == "/S");
    let auto_launch = args.iter().any(|a| a == "--launch");

    if silent {
        let dir = default_install_dir();
        if perform_install(&dir, true, true).is_ok() && auto_launch {
            let _ = Command::new(dir.join("SimpleLauncher.exe")).spawn();
        }
        return Ok(());
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Simple Launcher Setup")
        .with_inner_size([500.0, 360.0])
        .with_resizable(false);

    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Simple Launcher Setup",
        options,
        Box::new(|cc| Ok(Box::new(SetupApp::new(cc)))),
    )
}

fn load_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(LOGO_PNG).ok()?;
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    Some(egui::IconData {
        rgba: rgba.into_raw(),
        width,
        height,
    })
}

enum SetupState {
    Ready,
    Done(PathBuf),
    Error(String),
}

struct SetupApp {
    logo: Option<egui::TextureHandle>,
    install_dir: String,
    create_desktop_shortcut: bool,
    create_start_menu_shortcut: bool,
    launch_after: bool,
    state: SetupState,
}

impl SetupApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = Color32::from_rgb(22, 24, 29);
        visuals.window_fill = Color32::from_rgb(28, 31, 38);
        visuals.extreme_bg_color = Color32::from_rgb(18, 20, 26);
        visuals.override_text_color = Some(Color32::from_rgb(230, 237, 243));
        cc.egui_ctx.set_visuals(visuals);

        let logo = image::load_from_memory(LOGO_PNG).ok().map(|img| {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            let color_img =
                egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba.into_raw());
            cc.egui_ctx
                .load_texture("setup_logo", color_img, egui::TextureOptions::LINEAR)
        });

        Self {
            logo,
            install_dir: default_install_dir().to_string_lossy().to_string(),
            create_desktop_shortcut: true,
            create_start_menu_shortcut: true,
            launch_after: true,
            state: SetupState::Ready,
        }
    }
}

impl eframe::App for SetupApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(Color32::from_rgb(22, 24, 29))
                    .inner_margin(Margin::same(22.0)),
            )
            .show(ctx, |ui| {
                // Header
                ui.horizontal(|ui| {
                    if let Some(ref tex) = self.logo {
                        ui.add(
                            egui::Image::new(tex)
                                .fit_to_exact_size(Vec2::splat(46.0))
                                .rounding(Rounding::same(8.0)),
                        );
                        ui.add_space(6.0);
                    }
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("Simple Launcher Setup")
                                .size(20.0)
                                .strong()
                                .color(Color32::WHITE),
                        );
                        let arch_lbl = if cfg!(target_arch = "aarch64") {
                            "Windows ARM64"
                        } else {
                            "Windows x64"
                        };
                        ui.label(
                            egui::RichText::new(format!("Version {}  ·  {}", APP_VERSION, arch_lbl))
                                .size(12.0)
                                .color(Color32::from_rgb(139, 148, 158)),
                        );
                    });
                });

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(12.0);

                match &self.state {
                    SetupState::Ready => {
                        ui.label(
                            egui::RichText::new("Install Location")
                                .size(12.5)
                                .color(Color32::from_rgb(139, 148, 158)),
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [ui.available_width() - 86.0, 28.0],
                                egui::TextEdit::singleline(&mut self.install_dir),
                            );
                            if ui.button("Browse...").clicked() {
                                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                    self.install_dir = folder.to_string_lossy().to_string();
                                }
                            }
                        });

                        ui.add_space(14.0);
                        ui.checkbox(
                            &mut self.create_start_menu_shortcut,
                            "Add to Start Menu",
                        );
                        ui.checkbox(&mut self.create_desktop_shortcut, "Create Desktop shortcut");
                        ui.checkbox(&mut self.launch_after, "Launch Simple Launcher when finished");

                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "Space required: {:.1} MB  ·  No administrator privileges required.",
                                LAUNCHER_EXE.len() as f64 / (1024.0 * 1024.0)
                            ))
                            .size(11.5)
                            .color(Color32::from_rgb(101, 109, 118)),
                        );

                        ui.with_layout(egui::Layout::bottom_up(egui::Align::RIGHT), |ui| {
                            ui.horizontal(|ui| {
                                let install_btn = egui::Button::new(
                                    egui::RichText::new("Install")
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(Color32::from_rgb(46, 160, 67))
                                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(63, 185, 80)))
                                .min_size(Vec2::new(104.0, 32.0));

                                if ui.add(install_btn).clicked() {
                                    let target = PathBuf::from(self.install_dir.trim());
                                    match perform_install(
                                        &target,
                                        self.create_desktop_shortcut,
                                        self.create_start_menu_shortcut,
                                    ) {
                                        Ok(exe_path) => {
                                            if self.launch_after {
                                                let _ = Command::new(&exe_path).spawn();
                                                std::process::exit(0);
                                            }
                                            self.state = SetupState::Done(exe_path);
                                        }
                                        Err(e) => {
                                            self.state = SetupState::Error(e);
                                        }
                                    }
                                }

                                if ui.add_sized([82.0, 32.0], egui::Button::new("Cancel")).clicked()
                                {
                                    std::process::exit(0);
                                }
                            });
                        });
                    }
                    SetupState::Done(exe_path) => {
                        let exe_clone = exe_path.clone();
                        ui.label(
                            egui::RichText::new("Simple Launcher has been installed.")
                                .size(15.5)
                                .strong()
                                .color(Color32::from_rgb(63, 185, 80)),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "Installed to:\n{}",
                                exe_clone
                                    .parent()
                                    .map(|p| p.to_string_lossy().to_string())
                                    .unwrap_or_default()
                            ))
                            .size(12.5)
                            .color(Color32::from_rgb(139, 148, 158)),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(
                                "You can uninstall anytime from Windows Settings → Installed Apps.",
                            )
                            .size(11.5)
                            .color(Color32::from_rgb(101, 109, 118)),
                        );

                        ui.with_layout(egui::Layout::bottom_up(egui::Align::RIGHT), |ui| {
                            ui.horizontal(|ui| {
                                let launch_btn = egui::Button::new(
                                    egui::RichText::new("Launch")
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(Color32::from_rgb(46, 160, 67))
                                .min_size(Vec2::new(96.0, 32.0));
                                if ui.add(launch_btn).clicked() {
                                    let _ = Command::new(&exe_clone).spawn();
                                    std::process::exit(0);
                                }
                                if ui.add_sized([82.0, 32.0], egui::Button::new("Finish")).clicked()
                                {
                                    std::process::exit(0);
                                }
                            });
                        });
                    }
                    SetupState::Error(err) => {
                        let msg = err.clone();
                        ui.label(
                            egui::RichText::new("Installation Failed")
                                .size(15.5)
                                .strong()
                                .color(Color32::from_rgb(248, 81, 73)),
                        );
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new(msg).color(Color32::from_rgb(230, 237, 243)));

                        ui.with_layout(egui::Layout::bottom_up(egui::Align::RIGHT), |ui| {
                            ui.horizontal(|ui| {
                                if ui.button("Try Again").clicked() {
                                    self.state = SetupState::Ready;
                                }
                                if ui.button("Close").clicked() {
                                    std::process::exit(1);
                                }
                            });
                        });
                    }
                }
            });
    }
}

fn perform_install(
    install_dir: &Path,
    desktop_shortcut: bool,
    start_menu_shortcut: bool,
) -> Result<PathBuf, String> {
    fs::create_dir_all(install_dir)
        .map_err(|e| format!("Could not create install folder {}: {}", install_dir.display(), e))?;

    let exe_path = install_dir.join("SimpleLauncher.exe");
    let ico_path = install_dir.join("logo.ico");

    fs::write(&exe_path, LAUNCHER_EXE)
        .map_err(|e| format!("Failed writing SimpleLauncher.exe (close it if running): {}", e))?;
    fs::write(&ico_path, LOGO_ICO)
        .map_err(|e| format!("Failed writing logo.ico: {}", e))?;

    let size_kb = (LAUNCHER_EXE.len() / 1024).max(1);
    let exe_ps = escape_ps(&exe_path.to_string_lossy());
    let ico_ps = escape_ps(&ico_path.to_string_lossy());
    let dir_ps = escape_ps(&install_dir.to_string_lossy());

    let mut ps = format!(
        "$ErrorActionPreference = 'Stop'\n\
         $ws = New-Object -ComObject WScript.Shell\n\
         $exe = '{exe_ps}'\n\
         $ico = '{ico_ps}'\n\
         $dir = '{dir_ps}'\n"
    );

    if desktop_shortcut {
        ps.push_str(
            "$d = [Environment]::GetFolderPath('Desktop')\n\
             $lnk = $ws.CreateShortcut((Join-Path $d 'Simple Launcher.lnk'))\n\
             $lnk.TargetPath = $exe\n\
             $lnk.WorkingDirectory = $dir\n\
             $lnk.IconLocation = \"$exe,0\"\n\
             $lnk.Description = 'Simple Launcher for Minecraft'\n\
             $lnk.Save()\n",
        );
    }

    if start_menu_shortcut {
        ps.push_str(
            "$p = [Environment]::GetFolderPath('Programs')\n\
             $lnk2 = $ws.CreateShortcut((Join-Path $p 'Simple Launcher.lnk'))\n\
             $lnk2.TargetPath = $exe\n\
             $lnk2.WorkingDirectory = $dir\n\
             $lnk2.IconLocation = \"$exe,0\"\n\
             $lnk2.Description = 'Simple Launcher for Minecraft'\n\
             $lnk2.Save()\n",
        );
    }

    // Refresh any existing pinned Taskbar shortcut so Windows picks up the embedded icon
    ps.push_str(
        "$tb = Join-Path $env:APPDATA 'Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar\\Simple Launcher.lnk'\n\
         if (Test-Path $tb) {\n\
           try {\n\
             $lnk3 = $ws.CreateShortcut($tb)\n\
             $lnk3.TargetPath = $exe\n\
             $lnk3.WorkingDirectory = $dir\n\
             $lnk3.IconLocation = \"$exe,0\"\n\
             $lnk3.Save()\n\
           } catch {}\n\
         }\n",
    );

    // Register in Windows Installed Apps (per-user HKCU — requires zero elevation)
    ps.push_str(&format!(
        "$reg = 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\SimpleLauncher'\n\
         New-Item -Path $reg -Force | Out-Null\n\
         Set-ItemProperty -Path $reg -Name 'DisplayName' -Value 'Simple Launcher'\n\
         Set-ItemProperty -Path $reg -Name 'DisplayVersion' -Value '{APP_VERSION}'\n\
         Set-ItemProperty -Path $reg -Name 'Publisher' -Value 'aCertainYoyo'\n\
         Set-ItemProperty -Path $reg -Name 'DisplayIcon' -Value \"$exe,0\"\n\
         Set-ItemProperty -Path $reg -Name 'InstallLocation' -Value $dir\n\
         Set-ItemProperty -Path $reg -Name 'UninstallString' -Value \"`\"$exe`\" --uninstall\"\n\
         Set-ItemProperty -Path $reg -Name 'NoModify' -Type DWord -Value 1\n\
         Set-ItemProperty -Path $reg -Name 'NoRepair' -Type DWord -Value 1\n\
         Set-ItemProperty -Path $reg -Name 'EstimatedSize' -Type DWord -Value {size_kb}\n\
         try {{\n\
           Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class ShIcon {{ [DllImport(\"shell32.dll\")] public static extern void SHChangeNotify(int e, uint f, IntPtr d1, IntPtr d2); }}'\n\
           [ShIcon]::SHChangeNotify(0x08000000, 0x0000, [IntPtr]::Zero, [IntPtr]::Zero)\n\
         }} catch {{}}\n"
    ));

    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-Command", &ps]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }

    let out = cmd
        .output()
        .map_err(|e| format!("Failed creating Windows shortcuts: {}", e))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Shortcut registration failed: {}", stderr.trim()));
    }

    Ok(exe_path)
}

fn escape_ps(s: &str) -> String {
    s.replace('\'', "''")
}
