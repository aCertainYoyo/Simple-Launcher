# Changelog

## v1.2.11

### What's New
- **Major UI & Memory Performance Overhaul**:
  - **Zero Per-Frame Disk I/O**: Cached Home instance mod counts, Files tab subfolder counts, and negative texture-miss caches for avatars, icons, capes, and skins so the UI render loop never blocks on filesystem calls.
  - **Async `.jar` Scanning**: Opening an instance or refreshing content now parses `.jar` metadata and embedded icons on a background worker thread so clicking instances is instant with no UI freeze.
  - **Virtualized Lists & Zero Per-Frame Clones**: Virtualized the Content mods table, Browse Mods & inline Add Content lists, Console, and Instance Logs using `show_rows` (only laying out visible rows), eliminated per-frame cloning of `InstalledMod` PNG icon bytes / `ModrinthSearchHit` / `OfficialDefaultSkin`, freed raw mod icon PNG bytes right after GPU upload, and precomputed an O(1) installed-mod lookup set.
  - **Smooth 3D Skins & Zero Idle Spin**: Fixed an in-flight cache leak that could keep the launcher repainting every 60ms forever after a failed icon/avatar fetch, reduced repaint polling while Minecraft is running to 4 Hz (0% idle CPU when inactive), updated the 3D skin stage texture in-place while rotating, and progressively streams 3D skin thumbnails across frames so opening Skins never stalls.

## v1.2.10

### What's New
- **Full-Card Clickable Instance Cards**: Removed the separate **Open** button from Home instance cards — clicking anywhere on a card (with subtle hover highlight) now opens the instance directly, while the **Play** / **Stop** and `⋮` menu buttons work independently.

## v1.2.9

### What's New
- **Fixed Browse Mod Card Alignment & Download Icon**: Every Modrinth search card (both inline **+ Add content** and standalone **Browse Mods**) now uses a uniform full-width layout with fixed columns so `Install`, `Installed`, download counts, and `Versions` align straight down the right edge, and replaced the missing download-arrow glyph (`□`) with a crisp vector icon.
- **Real Mod & Pack Icons + Flush-Right Modrinth Content Table**: Installed mods, resource packs, and data packs now display their real icons extracted straight from each `.jar`/`.zip` (with automatic Modrinth SHA-1 icon lookup fallback and a clean neutral 3D cube placeholder for custom local files), and the Content table aligns **Project**, **Version**, and flush-right **Actions** (toggle switch, vector trash icon, and `⋮` menu) in fixed Modrinth-style columns.
- **Vector Back & Rotate Arrows**: Replaced unsupported Unicode arrow glyphs (`←`, `↓`, `↔`) across Instance Detail, Add Content, and Skins with crisp vector-drawn icons so no missing-glyph `□` boxes appear.

## v1.2.8

### What's New
- **Fixed Windows App & Taskbar Icon**: Updated the Windows build script to automatically locate Windows SDK `rc.exe` on both x64 and ARM64 so `SimpleLauncher.exe` and `SimpleLauncher-Setup.exe` always embed the full multi-resolution logo icon (`16×16` through `256×256`) and Windows version metadata, updated shortcuts to reference the embedded executable icon, and triggered an immediate Windows shell icon refresh on install.

## v1.2.7

### What's New
- **OS Keychain Token Storage**: Microsoft access and refresh tokens are now stored securely in your operating system's native keychain (**Windows Credential Manager**, **macOS Keychain**, or **Linux Secret Service**) via `keyring` instead of `accounts.json`, with automatic chunking for long JWTs to handle Windows Credential Manager size limits, automatic fallback to an authenticated `0600` encrypted local vault on Linux systems without a Secret Service daemon, and automatic one-time migration that scrubs any legacy plaintext tokens from `accounts.json`.
- **Mandatory Updater SHA-256 Verification**: The built-in updater now strictly aborts if a release is missing its `.sha256` checksum asset, has a malformed digest, or fails SHA-256 verification.

## v1.2.6

### What's New
- **Redesigned Edit Instance & Settings Layout**: Clicking **Edit** (from any `⋮` menu) or opening Instance **Settings** now displays the clean 2-column Modrinth-style editor with **Name**, **Duplicate**, **Delete instance**, and the large **96×96 Icon** preview alongside **Upload**, **Randomize**, and **Customize** controls (with no Update channel clutter).

## v1.2.5

### What's New
- **Fixed Instance Card Layout**: Restored proper vertical stacking on Home instance cards so the icon/title, mod count, and action row (`Play`, `Open`, and `⋮` menu) never squish horizontally or overlap.
- **Crisp Vector UI Icons**: Replaced unsupported Unicode symbols (`⋮`, `⚙`, `🔒`, `⌃`, `⌄`, `⊘`, `↻`, `✓`, `✕`) with native vector-drawn icons across Home, Instance Detail, Sidebar, and Skins so no missing-glyph `□` boxes ever appear on Windows, macOS, or Linux.

## v1.2.4

### What's New
- **Custom Cape Upload & 3D Preview**: Upload any `64×32` (or `128×64` HD, or plain PNG/JPG/WebP artwork automatically converted to a valid `64×32` Minecraft cape) right inside **Edit Skin & Cape**, save it to your custom capes library, preview it live on your 3D character, and export or sync it to MinecraftCapes.net.
- **Built-In Capes & MinecraftCapes Mod Support**: One-click **Install MinecraftCapes** (Fabric/Forge/NeoForge) and **Install Capes Mod** (auto-configured for MinecraftCapes, OptiFine, LabyMod, and Mojang capes) right inside the **In-Game Cape** panel, plus automatic syncing of your active MinecraftCapes.net custom cape onto the 3D preview.

## v1.2.3

### What's New
- **Real Official Minecraft Default Skins**: Replaced placeholder skins with all 9 real official Minecraft Java Edition default skins (**Steve, Alex, Ari, Efe, Kai, Makena, Noor, Sunny, and Zuri**) loaded directly from Mojang's official client assets and cached locally for instant offline access.
- **Official In-Game Cape Selector & 3D Cape Preview**: Added an **In-Game Cape** picker inside **Edit Skin & Cape** showing **No Cape** plus every official Minecraft cape owned by your Microsoft account. Selecting a cape equips it directly via Mojang's API so everyone in-game sees it immediately, and renders your cape live on the interactive 3D character model (with quick `Front` / `Back (Cape)` flip buttons).

## v1.2.2

### What's New
- **Cross-Platform Builds & Downloads**: Simple Launcher now builds and ships natively for **Windows x64**, **Windows ARM64**, **macOS Apple Silicon (`.dmg`)**, **Linux AppImage**, **Linux `.deb`**, and **Linux `.rpm`** with SHA-256 checksums for every package.
- **Website Platform Dropdown**: Added an OS-detecting download dropdown menu on the Simple Launcher website to quickly choose between Windows x64, Windows ARM64, macOS Apple Silicon, Linux AppImage, Linux `.deb`, and Linux `.rpm`.
- **macOS & Linux Launcher Improvements**: Added automatic executable permissions and symlink handling for Mojang Java runtimes on macOS/Linux, `-XstartOnFirstThread` on macOS, cross-platform Microsoft popout login, and architecture-aware update checks.

## v1.2.1

### What's New
- **Modrinth-Style Instance View (Zero Ads)**: Clicking an instance now opens a clean Modrinth-style management screen with `Content`, `Files`, `Logs`, and `Settings` tabs, `Mods | Resource Packs | Data Packs | Shaders` sub-tabs, pill toggle switches, and an inline **+ Add content** Modrinth browser with right-hand version/loader/environment/category filters and `✓ Installed` badges.
- **Three-Dots (`⋮`) Instance Menu & Settings Icon Picker**: Quickly **Edit / Rename**, open **Settings** (including **Change Icon** / **Reset to Default**), **Open folder**, **Duplicate**, **Export modpack**, or **Delete** any instance from its header or Home card.
- **Modpack Export (`.mrpack` & CurseForge `.zip`)**: Export any instance directly to a **Modrinth `.mrpack`** (with automatic Modrinth SHA-512 hash matching) or a **CurseForge `.zip`** modpack (`manifest.json`, `modlist.html`, and `overrides/`).
- **3D Skin Selector & "Playing as" Account Switcher**: Interactive drag-to-rotate 3D Minecraft character model on the Skin Selector with Saved & Default skin grids, plus a bottom-left **Playing as** account switcher popup showing crisp pixel-art player head avatars.

## v1.2.0

### What's New
- **Popout Microsoft Sign-In**: Clicking **Sign in with Microsoft** now opens a standalone Minecraft-themed popout window (with Windows Hello passkey support) instead of a regular browser tab, with your Azure Client ID built in out of the box.
- **Skin Editor**: Upload any 64×64 (or legacy 64×32) PNG skin, paint pixels per body part or full texture sheet (Pencil, Eraser, Fill, Eyedropper, Undo/Redo, overlay layer toggle, Classic/Slim toggle), and apply directly to your Minecraft account.
- **Skin Stealer**: Look up any Minecraft Java player by username, preview front & back, edit it in the Skin Editor, save to history, or equip it in one click.
- **Skin History**: Automatically saves every skin you upload, apply, edit, or steal so you can switch back to previous skins anytime.

## v1.1.0

### What's New
- Removed broken CurseForge search so **Browse Mods** is clean, instant **Modrinth** search.
- Added **Import Pack** supporting both Modrinth `.mrpack` and CurseForge `.zip` modpacks.
- Added custom icon uploads (`PNG`, `JPG`, `WebP`, `GIF`) for instances and modpacks.

## v1.0.0

### What's New
- Initial release of Simple Launcher for Windows 64-bit.
- Isolated instances for Vanilla, Fabric, Forge, and NeoForge with automatic Mojang Java runtime management.
- Modrinth browser for mods, modpacks, resource packs, and shaders.
- Windows Setup installer (`SimpleLauncher-Setup.exe`) and GitHub Releases auto-updater.
