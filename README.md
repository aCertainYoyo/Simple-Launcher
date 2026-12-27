# Simple Launcher

A clean, fast Minecraft launcher written in Rust for Windows, macOS, and Linux.

**Website:** https://acertainyoyo.github.io/Simple-Launcher/

## Features

- **Isolated Instances** — Vanilla, Fabric, Forge, and NeoForge each get their own `mods/`, `saves/`, `config/`, `resourcepacks/`, and `shaderpacks/` folders.
- **Modrinth-Style Instance View** — Click any instance to manage `Mods`, `Resource Packs`, `Data Packs`, and `Shaders` with pill toggles, inline ad-free Modrinth browsing, `Files`, `Logs`, `Settings` (with custom icon uploads), and a three-dots (`⋮`) quick menu.
- **Modpack Import & Export** — Import and export both Modrinth `.mrpack` and CurseForge `.zip` modpacks with custom icons.
- **Automatic Java Runtimes** — Downloads and manages the exact official Mojang Java runtime required per Minecraft version (Java 8 / 17 / 21), with optional custom Java overrides.
- **3D Skin & Cape Selector, Editor & Stealer** — Drag to rotate your Minecraft skin and cape in 3D, choose from all 9 official Minecraft default skins (Steve, Alex, Ari, Efe, Kai, Makena, Noor, Sunny, Zuri), equip owned Mojang capes, upload custom capes with built-in one-click Capes / MinecraftCapes mod support, paint pixels, or steal any player's skin by username.
- **Accounts** — Built-in popout Microsoft Account sign-in (with Windows Hello passkeys), OS keychain token storage (Windows Credential Manager, macOS Keychain, Linux Secret Service with encrypted fallback), quick **Playing as** switcher with pixel-art head avatars, and offline local profiles.
- **Auto-Updates** — Checks GitHub Releases on startup and updates in place with mandatory SHA-256 verification.

## Download

Download directly from the [website](https://acertainyoyo.github.io/Simple-Launcher/) or [Releases](https://github.com/aCertainYoyo/Simple-Launcher/releases):

- **Windows x64**: `SimpleLauncher-Setup.exe` (installer) or `SimpleLauncher.exe` (portable)
- **Windows ARM64**: `SimpleLauncher-Setup-arm64.exe` (installer) or `SimpleLauncher-windows-arm64.exe` (portable)
- **macOS Apple Silicon**: `SimpleLauncher-macos-arm64.dmg`
- **Linux AppImage**: `SimpleLauncher-linux-x86_64.AppImage`
- **Linux .deb (Debian / Ubuntu)**: `simple-launcher_<version>_amd64.deb`
- **Linux .rpm (Fedora / RHEL / openSUSE)**: `simple-launcher-<version>.x86_64.rpm`

## Building from Source

```powershell
# 1. Build the launcher executable
cargo build --release --bin SimpleLauncher

# 2. Build the single-file Windows installer (embeds SimpleLauncher.exe)
cargo build --release --bin SimpleLauncher-Setup --features bundle-installer
```

## Releasing an Update

1. Bump `version` in `Cargo.toml` (and `FILEVERSION`/`ProductVersion` in `assets/app.rc`).
2. Commit and push a matching git tag:
   ```powershell
   git tag v1.0.1
   git push origin main --tags
   ```
3. GitHub Actions automatically builds both executables, publishes the GitHub Release, updates the website download buttons, and notifies installed launchers to auto-update.

## License

MIT License — see [LICENSE](LICENSE).
