# Simple Launcher

A clean, fast Minecraft launcher written in Rust for Windows.

**Website:** https://acertainyoyo.github.io/Simple-Launcher/

## Features

- **Isolated Instances** — Vanilla, Fabric, Forge, and NeoForge each get their own `mods/`, `saves/`, `config/`, `resourcepacks/`, and `shaderpacks/` folders.
- **Modrinth Browser** — Search Modrinth for mods, modpacks, resource packs, and shaders with one-click installation and automatic dependency resolution.
- **Modpack Import & Custom Icons** — Import local Modrinth `.mrpack` and CurseForge `.zip` modpacks, and upload custom PNG/JPG/WebP/GIF icons for any instance or modpack.
- **Automatic Java Runtimes** — Downloads and manages the exact official Mojang Java runtime required per Minecraft version (Java 8 / 17 / 21), with optional custom Java overrides.
- **Skins (Editor, Stealer & History)** — Upload or paint 64×64 skins with live front/back previews, steal any player's skin by username, apply directly to your Minecraft account, and switch back anytime via Skin History.
- **Accounts** — Built-in popout Microsoft Account sign-in (with Windows Hello passkeys) and offline local profiles.
- **Auto-Updates** — Checks GitHub Releases on startup and updates in place with SHA-256 verification.

## Download

Grab the latest **`SimpleLauncher-Setup.exe`** (installer with Start Menu & Desktop shortcuts) or standalone **`SimpleLauncher.exe`** from [Releases](https://github.com/aCertainYoyo/Simple-Launcher/releases).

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
