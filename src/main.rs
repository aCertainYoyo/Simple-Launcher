#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod app;
mod launcher;
mod models;
mod storage;
mod token_store;
mod ui;
mod updater;

use app::{SimpleLauncherApp, LOGO_PNG_BYTES};
use eframe::egui;
use std::process::Command;

fn main() -> eframe::Result<()> {
    // Support Windows Add/Remove Programs uninstall hook: `SimpleLauncher.exe --uninstall`
    if std::env::args().any(|a| a == "--uninstall") {
        run_uninstaller();
        return Ok(());
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Simple Launcher")
        .with_inner_size([1120.0, 700.0])
        .with_min_inner_size([860.0, 560.0]);

    if let Some(icon) = load_embedded_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Simple Launcher",
        options,
        Box::new(|cc| Ok(Box::new(SimpleLauncherApp::new(cc)))),
    )
}

fn load_embedded_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(LOGO_PNG_BYTES).ok()?;
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    Some(egui::IconData {
        rgba: rgba.into_raw(),
        width,
        height,
    })
}

fn run_uninstaller() {
    let confirmed = rfd::MessageDialog::new()
        .set_title("Uninstall Simple Launcher")
        .set_description(
            "Remove Simple Launcher, its Start Menu/Desktop shortcuts, and app registration?\n\nYour Minecraft instances and worlds in AppData will be kept safe.",
        )
        .set_buttons(rfd::MessageButtons::YesNo)
        .show();

    if confirmed != rfd::MessageDialogResult::Yes {
        return;
    }

    // Remove shortcuts & Uninstall registry key via PowerShell
    let ps = r#"
$ErrorActionPreference = 'SilentlyContinue'
$desktop = [Environment]::GetFolderPath('Desktop')
$startMenu = Join-Path ([Environment]::GetFolderPath('Programs')) 'Simple Launcher.lnk'
Remove-Item (Join-Path $desktop 'Simple Launcher.lnk') -Force
Remove-Item $startMenu -Force
Remove-Item 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SimpleLauncher' -Recurse -Force
"#;
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let _ = cmd.status();

    // Schedule self-removal of the install directory after this process exits
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let pid = std::process::id();
            let dir_str = dir.to_string_lossy();
            let script_path = std::env::temp_dir().join(format!("simple-launcher-uninst-{}.cmd", pid));
            let script = format!(
                "@echo off\r\n\
                 :wait\r\n\
                 tasklist /FI \"PID eq {pid}\" 2>NUL | find /I \"{pid}\" >NUL\r\n\
                 if \"%ERRORLEVEL%\"==\"0\" (\r\n\
                   ping 127.0.0.1 -n 2 >NUL\r\n\
                   goto wait\r\n\
                 )\r\n\
                 rmdir /S /Q \"{dir_str}\" >NUL 2>&1\r\n\
                 del \"%~f0\" >NUL 2>&1\r\n"
            );
            if std::fs::write(&script_path, script).is_ok() {
                let mut c = Command::new("cmd.exe");
                c.args(["/C", &script_path.to_string_lossy()]);
                #[cfg(target_os = "windows")]
                {
                    use std::os::windows::process::CommandExt;
                    c.creation_flags(0x08000000);
                }
                let _ = c.spawn();
            }
        }
    }
}
