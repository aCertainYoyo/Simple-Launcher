use crate::api::auth;
use crate::api::mojang;
use crate::models::{Account, AccountKind, MinecraftCape, SkinVariant};
use crate::storage::Storage;
use anyhow::{anyhow, Context, Result};
use base64::Engine as _;
use reqwest::Client;
use serde::Deserialize;
use sha2::Digest as _;
use std::collections::HashMap;
use std::fs;
use std::io::{Cursor, Read};
use uuid::Uuid;

const MOJANG_NAME_TO_UUID_URL: &str = "https://api.mojang.com/users/profiles/minecraft";
const MOJANG_SESSION_PROFILE_URL: &str =
    "https://sessionserver.mojang.com/session/minecraft/profile";
const MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";
const MC_SKINS_UPLOAD_URL: &str = "https://api.minecraftservices.com/minecraft/profile/skins";
const MC_CAPES_ACTIVE_URL: &str =
    "https://api.minecraftservices.com/minecraft/profile/capes/active";

/// All 9 official Minecraft Java Edition default skins (exact Mojang client JAR paths & variants).
pub const OFFICIAL_DEFAULT_SKINS: &[(&str, &str, SkinVariant, &str)] = &[
    (
        "Steve",
        "steve",
        SkinVariant::Classic,
        "assets/minecraft/textures/entity/player/wide/steve.png",
    ),
    (
        "Alex",
        "alex",
        SkinVariant::Slim,
        "assets/minecraft/textures/entity/player/slim/alex.png",
    ),
    (
        "Ari",
        "ari",
        SkinVariant::Classic,
        "assets/minecraft/textures/entity/player/wide/ari.png",
    ),
    (
        "Efe",
        "efe",
        SkinVariant::Slim,
        "assets/minecraft/textures/entity/player/slim/efe.png",
    ),
    (
        "Kai",
        "kai",
        SkinVariant::Classic,
        "assets/minecraft/textures/entity/player/wide/kai.png",
    ),
    (
        "Makena",
        "makena",
        SkinVariant::Slim,
        "assets/minecraft/textures/entity/player/slim/makena.png",
    ),
    (
        "Noor",
        "noor",
        SkinVariant::Slim,
        "assets/minecraft/textures/entity/player/slim/noor.png",
    ),
    (
        "Sunny",
        "sunny",
        SkinVariant::Classic,
        "assets/minecraft/textures/entity/player/wide/sunny.png",
    ),
    (
        "Zuri",
        "zuri",
        SkinVariant::Classic,
        "assets/minecraft/textures/entity/player/wide/zuri.png",
    ),
];

#[derive(Debug, Clone)]
pub struct OfficialDefaultSkin {
    pub name: String,
    pub slug: String,
    pub variant: SkinVariant,
    pub png_bytes: Vec<u8>,
    pub rgba: Vec<u8>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct StolenSkin {
    pub username: String,
    pub uuid: String,
    pub variant: SkinVariant,
    pub skin_url: String,
    pub png_bytes: Vec<u8>,
}

#[derive(Debug, Deserialize)]
struct NameToUuidResp {
    id: String,
    name: String,
}

#[derive(Debug, Deserialize)]
struct SessionProfileResp {
    #[allow(dead_code)]
    id: String,
    name: String,
    #[serde(default)]
    properties: Vec<SessionProperty>,
}

#[derive(Debug, Deserialize)]
struct SessionProperty {
    name: String,
    value: String,
}

#[derive(Debug, Deserialize)]
struct DecodedTexturesPayload {
    #[serde(default)]
    textures: DecodedTexturesMap,
}

#[derive(Debug, Default, Deserialize)]
struct DecodedTexturesMap {
    #[serde(rename = "SKIN")]
    skin: Option<DecodedSkinEntry>,
}

#[derive(Debug, Deserialize)]
struct DecodedSkinEntry {
    url: String,
    #[serde(default)]
    metadata: Option<DecodedSkinMetadata>,
}

#[derive(Debug, Deserialize)]
struct DecodedSkinMetadata {
    model: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UpdatedProfileResp {
    #[serde(default)]
    skins: Vec<UpdatedProfileSkin>,
    #[serde(default)]
    capes: Vec<MinecraftCape>,
}

#[derive(Debug, Deserialize)]
struct UpdatedProfileSkin {
    url: String,
    #[serde(default)]
    state: String,
}

/// Looks up a Minecraft Java player by username via Mojang's official API and downloads their skin PNG.
pub async fn steal_skin_by_username(client: &Client, username: &str) -> Result<StolenSkin> {
    let trimmed = username.trim();
    if trimmed.is_empty() || trimmed.len() > 20 {
        return Err(anyhow!("Enter a valid Minecraft username (1–16 characters)."));
    }

    let lookup_url = format!("{}/{}", MOJANG_NAME_TO_UUID_URL, urlencoding::encode(trimmed));
    let lookup_resp = client
        .get(&lookup_url)
        .send()
        .await
        .context("Failed contacting Mojang username lookup API")?;

    if lookup_resp.status() == reqwest::StatusCode::NOT_FOUND
        || lookup_resp.status() == reqwest::StatusCode::NO_CONTENT
    {
        return Err(anyhow!("Player '{}' was not found.", trimmed));
    }
    if !lookup_resp.status().is_success() {
        return Err(anyhow!(
            "Mojang username lookup failed (HTTP {}).",
            lookup_resp.status()
        ));
    }

    let name_info: NameToUuidResp = lookup_resp.json().await?;
    fetch_skin_by_uuid(client, &name_info.id, Some(&name_info.name)).await
}

/// Fetches a player's current skin directly by UUID via Mojang's sessionserver.
pub async fn fetch_skin_by_uuid(
    client: &Client,
    uuid: &str,
    fallback_name: Option<&str>,
) -> Result<StolenSkin> {
    let clean_uuid: String = uuid.chars().filter(|c| *c != '-').collect();
    let prof_url = format!("{}/{}", MOJANG_SESSION_PROFILE_URL, clean_uuid);
    let resp = client
        .get(&prof_url)
        .send()
        .await
        .context("Failed contacting Mojang sessionserver")?;

    if !resp.status().is_success() {
        return Err(anyhow!(
            "Failed loading skin profile (HTTP {}).",
            resp.status()
        ));
    }

    let profile: SessionProfileResp = resp.json().await?;
    let textures_prop = profile
        .properties
        .iter()
        .find(|p| p.name == "textures")
        .ok_or_else(|| anyhow!("Profile has no textures property."))?;

    let decoded_bytes = base64::engine::general_purpose::STANDARD
        .decode(textures_prop.value.trim())
        .context("Failed decoding textures base64")?;
    let decoded: DecodedTexturesPayload =
        serde_json::from_slice(&decoded_bytes).context("Invalid textures JSON")?;

    let skin_entry = decoded
        .textures
        .skin
        .ok_or_else(|| anyhow!("{} is using a default skin (no custom texture).", profile.name))?;

    let variant = match skin_entry
        .metadata
        .as_ref()
        .and_then(|m| m.model.as_deref())
    {
        Some(m) if m.eq_ignore_ascii_case("slim") => SkinVariant::Slim,
        _ => SkinVariant::Classic,
    };

    // Upgrade http://textures.minecraft.net to https://
    let skin_url = skin_entry.url.replace("http://", "https://");
    let png_raw = client
        .get(&skin_url)
        .send()
        .await
        .context("Failed downloading skin texture")?
        .error_for_status()?
        .bytes()
        .await?
        .to_vec();

    let normalized_png = normalize_skin_to_64x64_png(&png_raw)?;

    Ok(StolenSkin {
        username: if profile.name.is_empty() {
            fallback_name.unwrap_or("Player").to_string()
        } else {
            profile.name
        },
        uuid: clean_uuid,
        variant,
        skin_url,
        png_bytes: normalized_png,
    })
}

/// Uploads a 64×64 PNG skin directly to the active Microsoft Minecraft account.
/// Refreshes the account token automatically if expired. Returns the updated `Account`.
pub async fn upload_skin_to_minecraft(
    client: &Client,
    azure_client_id: &str,
    account: &Account,
    png_bytes: &[u8],
    variant: SkinVariant,
) -> Result<Account> {
    if account.kind != AccountKind::Microsoft {
        return Err(anyhow!(
            "Uploading skins to Minecraft requires a Microsoft account (sign in under Accounts)."
        ));
    }

    let mut active_acc = account.clone();
    if active_acc.is_token_expired() {
        active_acc = auth::refresh_microsoft_account(client, azure_client_id, &active_acc).await?;
    }

    let token = active_acc
        .access_token
        .as_deref()
        .ok_or_else(|| anyhow!("Missing Minecraft access token — please sign in again."))?;

    let normalized = normalize_skin_to_64x64_png(png_bytes)?;
    let (content_type, body) = build_skin_multipart_body(variant.api_value(), &normalized);

    let resp = client
        .post(MC_SKINS_UPLOAD_URL)
        .bearer_auth(token)
        .header("Content-Type", content_type)
        .body(body)
        .send()
        .await
        .context("Failed contacting Minecraft skin upload API")?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(anyhow!(
            "Minecraft rejected skin upload (HTTP {}): {}",
            status,
            text
        ));
    }

    if let Ok(updated) = resp.json::<UpdatedProfileResp>().await {
        let active_url = updated
            .skins
            .iter()
            .find(|s| s.state.eq_ignore_ascii_case("ACTIVE"))
            .or_else(|| updated.skins.first())
            .map(|s| s.url.clone());
        if active_url.is_some() {
            active_acc.skin_url = active_url;
        }
        if !updated.capes.is_empty() {
            active_acc.capes = updated.capes;
        }
    }

    Ok(active_acc)
}

/// Fetches the signed-in Microsoft account's full Minecraft Java profile (including all owned in-game capes).
pub async fn fetch_account_profile_capes(
    client: &Client,
    azure_client_id: &str,
    account: &Account,
) -> Result<Account> {
    if account.kind != AccountKind::Microsoft {
        return Err(anyhow!(
            "Viewing and equipping capes requires a Microsoft account."
        ));
    }

    let mut active_acc = account.clone();
    if active_acc.is_token_expired() {
        active_acc = auth::refresh_microsoft_account(client, azure_client_id, &active_acc).await?;
    }

    let token = active_acc
        .access_token
        .as_deref()
        .ok_or_else(|| anyhow!("Missing Minecraft access token — please sign in again."))?;

    let resp = client
        .get(MC_PROFILE_URL)
        .bearer_auth(token)
        .send()
        .await
        .context("Failed loading Minecraft profile capes")?;

    if !resp.status().is_success() {
        return Err(anyhow!(
            "Minecraft profile request failed (HTTP {}).",
            resp.status()
        ));
    }

    let prof: UpdatedProfileResp = resp.json().await?;
    if let Some(url) = prof
        .skins
        .iter()
        .find(|s| s.state.eq_ignore_ascii_case("ACTIVE"))
        .or_else(|| prof.skins.first())
        .map(|s| s.url.clone())
    {
        active_acc.skin_url = Some(url);
    }
    active_acc.capes = prof.capes;
    Ok(active_acc)
}

/// Equips (`Some(cape_id)`) or hides (`None`) an official Minecraft cape on the player's Mojang profile
/// so every player in-game sees the change immediately.
pub async fn set_active_cape_on_minecraft(
    client: &Client,
    azure_client_id: &str,
    account: &Account,
    cape_id: Option<&str>,
) -> Result<Account> {
    if account.kind != AccountKind::Microsoft {
        return Err(anyhow!(
            "Changing your in-game cape requires a Microsoft account."
        ));
    }

    let mut active_acc = account.clone();
    if active_acc.is_token_expired() {
        active_acc = auth::refresh_microsoft_account(client, azure_client_id, &active_acc).await?;
    }

    let token = active_acc
        .access_token
        .as_deref()
        .ok_or_else(|| anyhow!("Missing Minecraft access token — please sign in again."))?;

    let resp = if let Some(cid) = cape_id {
        client
            .put(MC_CAPES_ACTIVE_URL)
            .bearer_auth(token)
            .json(&serde_json::json!({ "capeId": cid }))
            .send()
            .await
            .context("Failed contacting Minecraft capes API")?
    } else {
        client
            .delete(MC_CAPES_ACTIVE_URL)
            .bearer_auth(token)
            .send()
            .await
            .context("Failed contacting Minecraft capes API")?
    };

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(anyhow!(
            "Minecraft rejected cape change (HTTP {}): {}",
            status,
            text
        ));
    }

    if let Ok(updated) = resp.json::<UpdatedProfileResp>().await {
        active_acc.capes = updated.capes;
    } else {
        // Update local state optimistically if response body was empty
        for c in &mut active_acc.capes {
            c.state = if cape_id == Some(c.id.as_str()) {
                "ACTIVE".to_string()
            } else {
                "INACTIVE".to_string()
            };
        }
    }

    Ok(active_acc)
}

/// Downloads (or loads from local cache) a Mojang cape texture PNG by cape metadata.
pub async fn ensure_cape_png_cached(
    client: &Client,
    storage: &Storage,
    cape: &MinecraftCape,
) -> Result<Vec<u8>> {
    let cache_path = storage.cape_file_path(&cape.id);
    if let Ok(bytes) = fs::read(&cache_path) {
        if !bytes.is_empty() {
            return Ok(bytes);
        }
    }
    let url = cape.url.replace("http://", "https://");
    let bytes = client
        .get(&url)
        .send()
        .await
        .context("Failed downloading cape texture")?
        .error_for_status()?
        .bytes()
        .await?
        .to_vec();
    let _ = fs::create_dir_all(storage.capes_dir());
    let _ = fs::write(&cache_path, &bytes);
    Ok(bytes)
}

/// Modrinth project IDs for built-in in-game custom cape mod support.
pub const MODRINTH_CAPES_MOD_ID: &str = "89Wsn8GD"; // Capes (OptiFine, LabyMod, MinecraftCapes, Mojang)
pub const MODRINTH_MINECRAFTCAPES_MOD_ID: &str = "9gNVPfzw"; // MinecraftCapes (Fabric/Forge/NeoForge)
pub const MINECRAFTCAPES_PROFILE_API: &str = "https://api.minecraftcapes.net/profile";

/// Normalizes any uploaded cape image (`64×32` standard cape, `128×64` HD cape, or any custom PNG/JPG/WebP artwork)
/// into a valid `64×32` Minecraft cape PNG ready for 3D preview and MinecraftCapes upload.
pub fn normalize_cape_to_64x32_png(raw: &[u8]) -> Result<Vec<u8>> {
    let img = image::load_from_memory(raw)
        .context("Unsupported image format (use PNG, JPG, or WebP)")?;
    let (w, h) = (img.width(), img.height());

    // Standard 2:1 Minecraft cape sheet (64x32, 128x64, 256x128, etc.)
    let out_img: image::RgbaImage = if w == 64 && h == 32 {
        img.to_rgba8()
    } else if w >= 64 && w == h * 2 {
        img.resize_exact(64, 32, image::imageops::FilterType::Nearest)
            .to_rgba8()
    } else {
        // Plain custom artwork image -> fit onto standard 10x16 cape front & back UV regions of a 64x32 sheet!
        let art = img
            .resize_to_fill(10, 16, image::imageops::FilterType::Triangle)
            .to_rgba8();
        let mut sheet = image::RgbaImage::from_pixel(64, 32, image::Rgba([0, 0, 0, 0]));
        // Pick edge trim color from top-left pixel for sides/top/bottom edges
        let edge = *art.get_pixel(0, 0);
        // Back visible artwork (x=1..11, y=1..17) & Inner side (x=12..22, y=1..17)
        for y in 0..16u32 {
            for x in 0..10u32 {
                let px = *art.get_pixel(x, y);
                sheet.put_pixel(1 + x, 1 + y, px);
                sheet.put_pixel(12 + x, 1 + y, px);
            }
            // Left edge (x=0) and Right edge (x=11)
            sheet.put_pixel(0, 1 + y, *art.get_pixel(0, y));
            sheet.put_pixel(11, 1 + y, *art.get_pixel(9, y));
        }
        // Top edge (y=0, x=1..11) and Bottom edge (y=0, x=11..21)
        for x in 0..10u32 {
            sheet.put_pixel(1 + x, 0, *art.get_pixel(x, 0));
            sheet.put_pixel(11 + x, 0, edge);
        }
        sheet
    };

    let mut out = Cursor::new(Vec::new());
    out_img
        .write_to(&mut out, image::ImageFormat::Png)
        .context("Failed encoding normalized cape PNG")?;
    Ok(out.into_inner())
}

#[derive(Debug, Deserialize)]
struct MinecraftCapesApiResp {
    #[serde(default)]
    cape_url: Option<String>,
}

/// Checks the public MinecraftCapes API for a player's active custom cape (if they uploaded one on minecraftcapes.net).
pub async fn fetch_minecraftcapes_custom_cape(
    client: &Client,
    uuid: &str,
) -> Result<Option<Vec<u8>>> {
    let clean_uuid: String = uuid.chars().filter(|c| *c != '-').collect();
    if clean_uuid.is_empty() {
        return Ok(None);
    }
    let url = format!("{}/{}", MINECRAFTCAPES_PROFILE_API, clean_uuid);
    let resp = client.get(&url).send().await?;
    if !resp.status().is_success() {
        return Ok(None);
    }
    let parsed: MinecraftCapesApiResp = resp.json().await?;
    let Some(cape_url) = parsed.cape_url.filter(|u| !u.trim().is_empty()) else {
        return Ok(None);
    };
    let bytes = client
        .get(&cape_url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?
        .to_vec();
    let normalized = normalize_cape_to_64x32_png(&bytes)?;
    Ok(Some(normalized))
}

/// Decodes any Mojang cape PNG (64×32 standard or 128×64 HD) into a 64×32 RGBA buffer for 3D rendering.
pub fn decode_cape_to_64x32_rgba(cape_png: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory(cape_png).ok()?;
    let resized = if img.width() == 64 && img.height() == 32 {
        img.to_rgba8()
    } else {
        img.resize_exact(64, 32, image::imageops::FilterType::Nearest)
            .to_rgba8()
    };
    Some(resized.into_raw())
}

/// Extracts the crisp `10×16` back artwork of a cape PNG for display in the Cape selector cards.
pub fn render_cape_preview_10x16(cape_png: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let rgba = decode_cape_to_64x32_rgba(cape_png)?;
    let mut out = vec![0u8; 10 * 16 * 4];
    for py in 0..16 {
        for px in 0..10 {
            let si = ((1 + py) * 64 + (1 + px)) * 4;
            let di = (py * 10 + px) * 4;
            out[di..di + 4].copy_from_slice(&rgba[si..si + 4]);
        }
    }
    Some((10, 16, out))
}

/// Loads all 9 official Mojang default skins (Steve, Alex, Ari, Efe, Kai, Makena, Noor, Sunny, Zuri).
/// 1) Checks `<AppData>/SimpleLauncher/skins/default_skins/` cache first (instant offline).
/// 2) Checks any already-downloaded Minecraft client JAR in `storage.versions_dir()`.
/// 3) Extracts the 9 exact PNGs directly from Mojang's official client JAR via HTTP Range requests (~3.7 MB, <1s)
///    and caches them permanently on disk.
pub async fn ensure_official_default_skins(
    client: &Client,
    storage: &Storage,
) -> Result<Vec<OfficialDefaultSkin>> {
    let dir = storage.default_skins_dir();
    fs::create_dir_all(&dir)?;

    if let Some(cached) = load_cached_official_default_skins(storage) {
        return Ok(cached);
    }

    // Try extracting from any locally downloaded Minecraft client JAR first
    let mut extracted: HashMap<&'static str, Vec<u8>> = HashMap::new();
    if let Ok(rd) = fs::read_dir(storage.versions_dir()) {
        for entry in rd.filter_map(|e| e.ok()) {
            let ver_name = entry.file_name().to_string_lossy().to_string();
            let jar_path = entry.path().join(format!("{}.jar", ver_name));
            if jar_path.is_file() {
                if let Ok(file) = fs::File::open(&jar_path) {
                    if let Ok(mut archive) = zip::ZipArchive::new(file) {
                        for &(_, slug, _, zip_path) in OFFICIAL_DEFAULT_SKINS {
                            if extracted.contains_key(slug) {
                                continue;
                            }
                            if let Ok(mut ze) = archive.by_name(zip_path) {
                                let mut buf = Vec::new();
                                if ze.read_to_end(&mut buf).is_ok() && !buf.is_empty() {
                                    extracted.insert(slug, buf);
                                }
                            }
                        }
                    }
                }
            }
            if extracted.len() == OFFICIAL_DEFAULT_SKINS.len() {
                break;
            }
        }
    }

    // If any are still missing, extract straight from Mojang's official latest release client JAR via HTTP Range
    if extracted.len() < OFFICIAL_DEFAULT_SKINS.len() {
        let range_map = fetch_default_skins_from_mojang_jar(client).await?;
        for (slug, bytes) in range_map {
            extracted.entry(slug).or_insert(bytes);
        }
    }

    let mut out = Vec::new();
    for &(name, slug, variant, _) in OFFICIAL_DEFAULT_SKINS {
        if let Some(png_bytes) = extracted.remove(slug) {
            if let Ok(rgba) = decode_skin_to_64x64_rgba(&png_bytes) {
                let _ = fs::write(dir.join(format!("{}.png", slug)), &png_bytes);
                out.push(OfficialDefaultSkin {
                    name: name.to_string(),
                    slug: slug.to_string(),
                    variant,
                    png_bytes,
                    rgba,
                });
            }
        }
    }

    if out.is_empty() {
        return Err(anyhow!("Could not load official Minecraft default skins."));
    }
    Ok(out)
}

/// Synchronously loads all 9 official default skins if already cached on disk.
pub fn load_cached_official_default_skins(storage: &Storage) -> Option<Vec<OfficialDefaultSkin>> {
    let dir = storage.default_skins_dir();
    let mut out = Vec::with_capacity(OFFICIAL_DEFAULT_SKINS.len());
    for &(name, slug, variant, _) in OFFICIAL_DEFAULT_SKINS {
        let bytes = fs::read(dir.join(format!("{}.png", slug))).ok()?;
        let rgba = decode_skin_to_64x64_rgba(&bytes).ok()?;
        out.push(OfficialDefaultSkin {
            name: name.to_string(),
            slug: slug.to_string(),
            variant,
            png_bytes: bytes,
            rgba,
        });
    }
    Some(out)
}

/// Uses HTTP `Range` requests against Mojang's official latest release client JAR to extract only the
/// 9 default skin PNGs without downloading the entire 42 MB JAR.
async fn fetch_default_skins_from_mojang_jar(
    client: &Client,
) -> Result<HashMap<&'static str, Vec<u8>>> {
    let versions = mojang::fetch_version_manifest(client).await?;
    let latest_rel = versions
        .into_iter()
        .find(|v| v.version_type == "release")
        .ok_or_else(|| anyhow!("No release found in Mojang manifest"))?;

    let ver_json: mojang::VersionJson = client
        .get(&latest_rel.url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let client_dl = ver_json
        .downloads
        .and_then(|d| d.client)
        .ok_or_else(|| anyhow!("Missing client JAR metadata"))?;

    let jar_size = client_dl
        .size
        .ok_or_else(|| anyhow!("Missing client JAR size"))?;

    // 1. Fetch last 64 KiB to locate ZIP End of Central Directory (EOCD)
    let tail_start = jar_size.saturating_sub(65_536);
    let tail = client
        .get(&client_dl.url)
        .header("Range", format!("bytes={}-{}", tail_start, jar_size - 1))
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;

    let eocd_pos = (0..=tail.len().saturating_sub(22))
        .rev()
        .find(|&i| tail[i..i + 4] == [0x50, 0x4b, 0x05, 0x06])
        .ok_or_else(|| anyhow!("ZIP EOCD signature not found"))?;

    let cd_size = u32::from_le_bytes(tail[eocd_pos + 12..eocd_pos + 16].try_into().unwrap()) as u64;
    let cd_offset =
        u32::from_le_bytes(tail[eocd_pos + 16..eocd_pos + 20].try_into().unwrap()) as u64;

    // 2. Fetch Central Directory
    let cd = client
        .get(&client_dl.url)
        .header("Range", format!("bytes={}-{}", cd_offset, cd_offset + cd_size - 1))
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;

    let wanted: HashMap<&str, &'static str> = OFFICIAL_DEFAULT_SKINS
        .iter()
        .map(|&(_, slug, _, path)| (path, slug))
        .collect();

    struct CdHit {
        slug: &'static str,
        local_offset: u64,
        comp_size: u64,
        name_len: u64,
        cd_entry: Vec<u8>,
    }

    let mut hits = Vec::new();
    let mut pos = 0usize;
    while pos + 46 <= cd.len() {
        if cd[pos..pos + 4] != [0x50, 0x4b, 0x01, 0x02] {
            break;
        }
        let comp_size = u32::from_le_bytes(cd[pos + 20..pos + 24].try_into().unwrap()) as u64;
        let name_len = u16::from_le_bytes(cd[pos + 28..pos + 30].try_into().unwrap()) as usize;
        let extra_len = u16::from_le_bytes(cd[pos + 30..pos + 32].try_into().unwrap()) as usize;
        let cmt_len = u16::from_le_bytes(cd[pos + 32..pos + 34].try_into().unwrap()) as usize;
        let local_offset = u32::from_le_bytes(cd[pos + 42..pos + 46].try_into().unwrap()) as u64;
        let total_entry_len = 46 + name_len + extra_len + cmt_len;
        if pos + total_entry_len > cd.len() {
            break;
        }
        if let Ok(entry_name) = std::str::from_utf8(&cd[pos + 46..pos + 46 + name_len]) {
            if let Some(&slug) = wanted.get(entry_name) {
                hits.push(CdHit {
                    slug,
                    local_offset,
                    comp_size,
                    name_len: name_len as u64,
                    cd_entry: cd[pos..pos + total_entry_len].to_vec(),
                });
            }
        }
        pos += total_entry_len;
    }

    // 3. Fetch each of the 9 tiny entries (~1-2 KB each) and inflate via single-entry ZipArchive
    let mut out = HashMap::new();
    for hit in hits {
        let fetch_len = 30 + hit.name_len + hit.comp_size + 512;
        let end = (hit.local_offset + fetch_len - 1).min(jar_size - 1);
        let local_chunk = client
            .get(&client_dl.url)
            .header("Range", format!("bytes={}-{}", hit.local_offset, end))
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        if let Ok(png) = inflate_single_zip_entry(&local_chunk, &hit.cd_entry) {
            out.insert(hit.slug, png);
        }
    }

    Ok(out)
}

/// Decompresses a single ZIP entry from its raw Local File Header chunk + Central Directory entry
/// by assembling a valid minimal 1-entry ZIP in memory for `zip::ZipArchive`.
pub fn inflate_single_zip_entry(local_chunk: &[u8], cd_entry: &[u8]) -> Result<Vec<u8>> {
    if local_chunk.len() < 30 || local_chunk[0..4] != [0x50, 0x4b, 0x03, 0x04] {
        return Err(anyhow!("Invalid ZIP local file header"));
    }
    if cd_entry.len() < 46 || cd_entry[0..4] != [0x50, 0x4b, 0x01, 0x02] {
        return Err(anyhow!("Invalid ZIP central directory entry"));
    }

    let comp_size = u32::from_le_bytes(cd_entry[20..24].try_into().unwrap()) as usize;
    let lfh_name_len = u16::from_le_bytes(local_chunk[26..28].try_into().unwrap()) as usize;
    let lfh_extra_len = u16::from_le_bytes(local_chunk[28..30].try_into().unwrap()) as usize;
    let local_total = 30 + lfh_name_len + lfh_extra_len + comp_size;
    if local_chunk.len() < local_total {
        return Err(anyhow!("Truncated ZIP local entry chunk"));
    }

    let mut mini_zip = Vec::with_capacity(local_total + cd_entry.len() + 22);
    mini_zip.extend_from_slice(&local_chunk[..local_total]);

    let cd_offset = mini_zip.len() as u32;
    let mut patched_cd = cd_entry.to_vec();
    patched_cd[42..46].copy_from_slice(&0u32.to_le_bytes()); // local_header_offset = 0
    let cd_len = patched_cd.len() as u32;
    mini_zip.extend_from_slice(&patched_cd);

    // 22-byte EOCD
    mini_zip.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
    mini_zip.extend_from_slice(&0u16.to_le_bytes()); // disk number
    mini_zip.extend_from_slice(&0u16.to_le_bytes()); // cd start disk
    mini_zip.extend_from_slice(&1u16.to_le_bytes()); // entries on disk
    mini_zip.extend_from_slice(&1u16.to_le_bytes()); // total entries
    mini_zip.extend_from_slice(&cd_len.to_le_bytes());
    mini_zip.extend_from_slice(&cd_offset.to_le_bytes());
    mini_zip.extend_from_slice(&0u16.to_le_bytes()); // comment len

    let mut archive = zip::ZipArchive::new(Cursor::new(mini_zip))?;
    let mut entry = archive.by_index(0)?;
    let mut out = Vec::new();
    entry.read_to_end(&mut out)?;
    Ok(out)
}

/// Builds a spec-compliant `multipart/form-data` payload for Mojang's `/minecraft/profile/skins` endpoint.
pub fn build_skin_multipart_body(variant: &str, png_bytes: &[u8]) -> (String, Vec<u8>) {
    let boundary = format!("----SimpleLauncherSkin{}", Uuid::new_v4().simple());
    let mut body = Vec::with_capacity(png_bytes.len() + 256);

    body.extend_from_slice(format!("--{}\r\n", boundary).as_bytes());
    body.extend_from_slice(b"Content-Disposition: form-data; name=\"variant\"\r\n\r\n");
    body.extend_from_slice(variant.as_bytes());
    body.extend_from_slice(b"\r\n");

    body.extend_from_slice(format!("--{}\r\n", boundary).as_bytes());
    body.extend_from_slice(
        b"Content-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\n",
    );
    body.extend_from_slice(b"Content-Type: image/png\r\n\r\n");
    body.extend_from_slice(png_bytes);
    body.extend_from_slice(format!("\r\n--{}--\r\n", boundary).as_bytes());

    (format!("multipart/form-data; boundary={}", boundary), body)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = sha2::Sha256::new();
    h.update(bytes);
    hex::encode(h.finalize())
}

/// Validates and converts any `64×64` or legacy `64×32` image into a clean `64×64` RGBA buffer.
pub fn decode_skin_to_64x64_rgba(raw_bytes: &[u8]) -> Result<Vec<u8>> {
    let img = image::load_from_memory(raw_bytes).context("Not a valid PNG/image skin file")?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();

    if w == 64 && h == 64 {
        return Ok(rgba.into_raw());
    }
    if w == 64 && h == 32 {
        // Convert legacy 64x32 format to modern 64x64 by mirroring right leg/arm to left leg/arm
        let mut out = image::RgbaImage::new(64, 64);
        for y in 0..32 {
            for x in 0..64 {
                out.put_pixel(x, y, *rgba.get_pixel(x, y));
            }
        }
        // Copy right leg (0..16, 16..32) -> left leg (16..32, 48..64)
        for y in 0..16 {
            for x in 0..16 {
                out.put_pixel(16 + x, 48 + y, *rgba.get_pixel(x, 16 + y));
            }
        }
        // Copy right arm (40..56, 16..32) -> left arm (32..48, 48..64)
        for y in 0..16 {
            for x in 0..16 {
                out.put_pixel(32 + x, 48 + y, *rgba.get_pixel(40 + x, 16 + y));
            }
        }
        return Ok(out.into_raw());
    }

    Err(anyhow!(
        "Minecraft skins must be 64×64 (or legacy 64×32) pixels — got {}×{}.",
        w,
        h
    ))
}

pub fn encode_64x64_rgba_to_png(rgba: &[u8]) -> Result<Vec<u8>> {
    let img = image::RgbaImage::from_raw(64, 64, rgba.to_vec())
        .ok_or_else(|| anyhow!("Invalid 64×64 RGBA buffer"))?;
    let mut cursor = std::io::Cursor::new(Vec::new());
    img.write_to(&mut cursor, image::ImageFormat::Png)?;
    Ok(cursor.into_inner())
}

pub fn normalize_skin_to_64x64_png(raw_bytes: &[u8]) -> Result<Vec<u8>> {
    let rgba = decode_skin_to_64x64_rgba(raw_bytes)?;
    encode_64x64_rgba_to_png(&rgba)
}

/// Generates a clean default starter Steve-inspired 64×64 skin buffer for the editor when starting fresh.
pub fn make_default_skin_rgba() -> Vec<u8> {
    let mut buf = vec![0u8; 64 * 64 * 4];
    let mut fill_rect = |x0: usize, y0: usize, w: usize, h: usize, c: [u8; 4]| {
        for y in y0..(y0 + h) {
            for x in x0..(x0 + w) {
                let i = (y * 64 + x) * 4;
                buf[i..i + 4].copy_from_slice(&c);
            }
        }
    };

    let skin = [214, 167, 134, 255];
    let hair = [58, 40, 29, 255];
    let eye_w = [245, 245, 245, 255];
    let eye_p = [55, 118, 179, 255];
    let mouth = [138, 92, 74, 255];
    let shirt = [46, 160, 67, 255];
    let shirt_dark = [36, 128, 54, 255];
    let pants = [54, 72, 118, 255];
    let shoes = [42, 44, 52, 255];

    // Head base
    fill_rect(0, 8, 32, 8, skin);
    fill_rect(8, 0, 16, 8, hair);
    fill_rect(0, 8, 32, 2, hair);
    fill_rect(24, 8, 8, 8, hair);
    // Face eyes + mouth (8..16, 8..16)
    fill_rect(9, 12, 1, 1, eye_w);
    fill_rect(10, 12, 1, 1, eye_p);
    fill_rect(13, 12, 1, 1, eye_p);
    fill_rect(14, 12, 1, 1, eye_w);
    fill_rect(11, 14, 2, 1, mouth);

    // Torso
    fill_rect(16, 20, 24, 12, shirt);
    fill_rect(20, 16, 16, 4, shirt_dark);

    // Right arm + Left arm
    fill_rect(40, 20, 16, 12, skin);
    fill_rect(40, 20, 16, 4, shirt_dark);
    fill_rect(44, 16, 8, 4, shirt_dark);
    fill_rect(32, 52, 16, 12, skin);
    fill_rect(32, 52, 16, 4, shirt_dark);
    fill_rect(36, 48, 8, 4, shirt_dark);

    // Right leg + Left leg
    fill_rect(0, 20, 16, 12, pants);
    fill_rect(0, 30, 16, 2, shoes);
    fill_rect(4, 16, 8, 4, pants);
    fill_rect(16, 52, 16, 12, pants);
    fill_rect(16, 62, 16, 2, shoes);
    fill_rect(20, 48, 8, 4, pants);

    buf
}

/// Renders a crisp assembled Minecraft character preview (16×32 logical pixels) from a 64×64 RGBA skin.
/// Returns `(width=16, height=32, rgba_bytes)` suitable for nearest-neighbor `egui::TextureHandle` scaling!
#[allow(dead_code)]
pub fn render_character_preview_16x32(
    skin_rgba: &[u8],
    variant: SkinVariant,
    back_view: bool,
    show_overlay: bool,
) -> (usize, usize, Vec<u8>) {
    let w = 16usize;
    let h = 32usize;
    let mut out = vec![0u8; w * h * 4];

    if skin_rgba.len() != 64 * 64 * 4 {
        return (w, h, out);
    }

    let mut blit = |sx: usize, sy: usize, dx: usize, dy: usize, bw: usize, bh: usize, alpha_blend: bool| {
        for py in 0..bh {
            for px in 0..bw {
                let si = ((sy + py) * 64 + (sx + px)) * 4;
                let di = ((dy + py) * w + (dx + px)) * 4;
                let sr = skin_rgba[si];
                let sg = skin_rgba[si + 1];
                let sb = skin_rgba[si + 2];
                let sa = skin_rgba[si + 3];
                if !alpha_blend {
                    out[di..di + 4].copy_from_slice(&[sr, sg, sb, sa]);
                } else if sa > 0 {
                    let a = sa as f32 / 255.0;
                    let inv = 1.0 - a;
                    out[di] = (sr as f32 * a + out[di] as f32 * inv) as u8;
                    out[di + 1] = (sg as f32 * a + out[di + 1] as f32 * inv) as u8;
                    out[di + 2] = (sb as f32 * a + out[di + 2] as f32 * inv) as u8;
                    out[di + 3] = 255;
                }
            }
        }
    };

    let arm_w = match variant {
        SkinVariant::Classic => 4,
        SkinVariant::Slim => 3,
    };
    let arm_x_left_screen = if arm_w == 3 { 1 } else { 0 };
    let arm_x_right_screen = 12;

    if !back_view {
        // FRONT VIEW
        // Head (8x8 at dx=4, dy=0)
        blit(8, 8, 4, 0, 8, 8, false);
        // Body (8x12 at dx=4, dy=8)
        blit(20, 20, 4, 8, 8, 12, false);
        // Right Arm (on viewer's left: sx=44, sy=20)
        blit(44, 20, arm_x_left_screen, 8, arm_w, 12, false);
        // Left Arm (on viewer's right: sx=36, sy=52)
        blit(36, 52, arm_x_right_screen, 8, arm_w, 12, false);
        // Right Leg (viewer's left: sx=4, sy=20)
        blit(4, 20, 4, 20, 4, 12, false);
        // Left Leg (viewer's right: sx=20, sy=52)
        blit(20, 52, 8, 20, 4, 12, false);

        if show_overlay {
            blit(40, 8, 4, 0, 8, 8, true); // Hat
            blit(20, 36, 4, 8, 8, 12, true); // Jacket
            blit(44, 36, arm_x_left_screen, 8, arm_w, 12, true); // Right sleeve
            blit(52, 52, arm_x_right_screen, 8, arm_w, 12, true); // Left sleeve
            blit(4, 36, 4, 20, 4, 12, true); // Right pant
            blit(4, 52, 8, 20, 4, 12, true); // Left pant
        }
    } else {
        // BACK VIEW
        let arm_back_offset = if arm_w == 3 { 11 } else { 12 };
        // Head back (sx=24, sy=8)
        blit(24, 8, 4, 0, 8, 8, false);
        // Body back (sx=32, sy=20)
        blit(32, 20, 4, 8, 8, 12, false);
        // Left Arm back (viewer's left when facing away: sx=32+arm_back_offset, sy=52)
        blit(32 + arm_back_offset, 52, arm_x_left_screen, 8, arm_w, 12, false);
        // Right Arm back (viewer's right when facing away: sx=40+arm_back_offset, sy=20)
        blit(40 + arm_back_offset, 20, arm_x_right_screen, 8, arm_w, 12, false);
        // Left Leg back (viewer's left: sx=28, sy=52)
        blit(28, 52, 4, 20, 4, 12, false);
        // Right Leg back (viewer's right: sx=12, sy=20)
        blit(12, 20, 8, 20, 4, 12, false);

        if show_overlay {
            blit(56, 8, 4, 0, 8, 8, true); // Hat back
            blit(32, 36, 4, 8, 8, 12, true); // Jacket back
            blit(48 + arm_back_offset, 52, arm_x_left_screen, 8, arm_w, 12, true); // Left sleeve back
            blit(40 + arm_back_offset, 36, arm_x_right_screen, 8, arm_w, 12, true); // Right sleeve back
            blit(12, 52, 4, 20, 4, 12, true); // Left pant back
            blit(12, 36, 8, 20, 4, 12, true); // Right pant back
        }
    }

    (w, h, out)
}

/// Extracts a crisp 8×8 Minecraft player head (face + hat overlay) from a 64×64 RGBA skin buffer
/// for use as the Modrinth-style account avatar in the "Playing as" switcher.
pub fn render_head_avatar_8x8(skin_rgba: &[u8]) -> (usize, usize, Vec<u8>) {
    let mut out = vec![0u8; 8 * 8 * 4];
    if skin_rgba.len() != 64 * 64 * 4 {
        return (8, 8, out);
    }
    for py in 0..8 {
        for px in 0..8 {
            let di = (py * 8 + px) * 4;
            let face_i = ((8 + py) * 64 + (8 + px)) * 4;
            out[di..di + 4].copy_from_slice(&skin_rgba[face_i..face_i + 4]);
            let hat_i = ((8 + py) * 64 + (40 + px)) * 4;
            let ha = skin_rgba[hat_i + 3];
            if ha > 0 {
                let a = ha as f32 / 255.0;
                let inv = 1.0 - a;
                out[di] = (skin_rgba[hat_i] as f32 * a + out[di] as f32 * inv) as u8;
                out[di + 1] = (skin_rgba[hat_i + 1] as f32 * a + out[di + 1] as f32 * inv) as u8;
                out[di + 2] = (skin_rgba[hat_i + 2] as f32 * a + out[di + 2] as f32 * inv) as u8;
                out[di + 3] = 255;
            }
        }
    }
    (8, 8, out)
}

/// Software-rasterizes an interactive 3D Minecraft character model (with overlay layers, optional 3D cape,
/// and smooth directional shading) into an RGBA buffer of size `width × height` at any `yaw` / `pitch` angle.
pub fn render_3d_character_rgba(
    skin_rgba: &[u8],
    variant: SkinVariant,
    yaw: f32,
    pitch: f32,
    show_overlay: bool,
    cape_rgba: Option<&[u8]>,
    width: usize,
    height: usize,
) -> Vec<u8> {
    let mut color_buf = vec![0u8; width * height * 4];
    if skin_rgba.len() != 64 * 64 * 4 || width == 0 || height == 0 {
        return color_buf;
    }
    let mut depth_buf = vec![f32::INFINITY; width * height];

    let cy = yaw.cos();
    let sy = yaw.sin();
    let cp = pitch.cos();
    let sp = pitch.sin();

    let cam_dist = 46.0_f32;
    let fov = (height as f32) * 1.15;
    let half_w = width as f32 * 0.5;
    let half_h = height as f32 * 0.52;

    let project = |p: [f32; 3]| -> [f32; 3] {
        // Rotate around Y (yaw), then around X (pitch)
        let x1 = p[0] * cy + p[2] * sy;
        let z1 = -p[0] * sy + p[2] * cy;
        let y2 = p[1] * cp - z1 * sp;
        let z2 = p[1] * sp + z1 * cp;
        let z_cam = cam_dist - z2;
        let scale = fov / z_cam.max(1.0);
        [half_w + x1 * scale, half_h - y2 * scale, z_cam]
    };

    // UV rect: (u0, v0, uw, vh) in 64x64 texture pixels
    // Box faces: [front(+Z), back(-Z), right(+X), left(-X), top(+Y), bottom(-Y)]
    #[derive(Clone, Copy)]
    struct BoxPart {
        center: [f32; 3],
        size: [f32; 3],
        uvs: [(f32, f32, f32, f32); 6],
        is_overlay: bool,
    }

    let arm_w = match variant {
        SkinVariant::Classic => 4.0_f32,
        SkinVariant::Slim => 3.0_f32,
    };
    let arm_cx = 4.0 + arm_w * 0.5;

    // Standard Minecraft box UV helper given texture origin (tx, ty) and box dimensions (w, h, d)
    let mc_box_uvs = |tx: f32, ty: f32, w: f32, h: f32, d: f32| -> [(f32, f32, f32, f32); 6] {
        [
            (tx + d, ty + d, w, h),                 // front (+Z)
            (tx + d + w + d, ty + d, w, h),         // back (-Z)
            (tx, ty + d, d, h),                     // viewer-left (-X in MC / character's right) -> mapped carefully below
            (tx + d + w, ty + d, d, h),             // viewer-right (+X)
            (tx + d, ty, w, d),                     // top (+Y)
            (tx + d + w, ty, w, d),                 // bottom (-Y)
        ]
    };

    // Note: in our coordinate system: +X = viewer right (character's left), +Y = up, +Z = toward viewer (front).
    // Center Y = 0 is waist (between torso & legs):
    // Head: y in [12, 20] -> cy = 16 -> shift down by 2 so whole body centers nicely -> y_offset = -2
    let yo = -1.5_f32;
    let mut parts = vec![
        // Base layer (drawn first)
        BoxPart { center: [0.0, 12.0 + yo, 0.0], size: [8.0, 8.0, 8.0], uvs: mc_box_uvs(0.0, 0.0, 8.0, 8.0, 8.0), is_overlay: false }, // Head
        BoxPart { center: [0.0, 2.0 + yo, 0.0], size: [8.0, 12.0, 4.0], uvs: mc_box_uvs(16.0, 16.0, 8.0, 12.0, 4.0), is_overlay: false }, // Torso
        BoxPart { center: [-arm_cx, 2.0 + yo, 0.0], size: [arm_w, 12.0, 4.0], uvs: mc_box_uvs(40.0, 16.0, arm_w, 12.0, 4.0), is_overlay: false }, // Right arm (-X)
        BoxPart { center: [arm_cx, 2.0 + yo, 0.0], size: [arm_w, 12.0, 4.0], uvs: mc_box_uvs(32.0, 48.0, arm_w, 12.0, 4.0), is_overlay: false }, // Left arm (+X)
        BoxPart { center: [-2.0, -10.0 + yo, 0.0], size: [4.0, 12.0, 4.0], uvs: mc_box_uvs(0.0, 16.0, 4.0, 12.0, 4.0), is_overlay: false }, // Right leg (-X)
        BoxPart { center: [2.0, -10.0 + yo, 0.0], size: [4.0, 12.0, 4.0], uvs: mc_box_uvs(16.0, 48.0, 4.0, 12.0, 4.0), is_overlay: false }, // Left leg (+X)
    ];

    if show_overlay {
        let inf = 0.55_f32;
        parts.extend_from_slice(&[
            BoxPart { center: [0.0, 12.0 + yo, 0.0], size: [8.0 + inf * 1.4, 8.0 + inf * 1.4, 8.0 + inf * 1.4], uvs: mc_box_uvs(32.0, 0.0, 8.0, 8.0, 8.0), is_overlay: true }, // Hat
            BoxPart { center: [0.0, 2.0 + yo, 0.0], size: [8.0 + inf, 12.0 + inf, 4.0 + inf], uvs: mc_box_uvs(16.0, 32.0, 8.0, 12.0, 4.0), is_overlay: true }, // Jacket
            BoxPart { center: [-arm_cx, 2.0 + yo, 0.0], size: [arm_w + inf, 12.0 + inf, 4.0 + inf], uvs: mc_box_uvs(40.0, 32.0, arm_w, 12.0, 4.0), is_overlay: true }, // Right sleeve
            BoxPart { center: [arm_cx, 2.0 + yo, 0.0], size: [arm_w + inf, 12.0 + inf, 4.0 + inf], uvs: mc_box_uvs(48.0, 48.0, arm_w, 12.0, 4.0), is_overlay: true }, // Left sleeve
            BoxPart { center: [-2.0, -10.0 + yo, 0.0], size: [4.0 + inf, 12.0 + inf, 4.0 + inf], uvs: mc_box_uvs(0.0, 32.0, 4.0, 12.0, 4.0), is_overlay: true }, // Right pant
            BoxPart { center: [2.0, -10.0 + yo, 0.0], size: [4.0 + inf, 12.0 + inf, 4.0 + inf], uvs: mc_box_uvs(0.0, 48.0, 4.0, 12.0, 4.0), is_overlay: true }, // Left pant
        ]);
    }

    // Light direction (slightly front-top-right)
    let light = [0.35_f32, 0.65, 0.68];

    for part in parts {
        let hx = part.size[0] * 0.5;
        let hy = part.size[1] * 0.5;
        let hz = part.size[2] * 0.5;
        let [cx, cy0, cz] = part.center;

        // 6 faces: (4 corners TL, TR, BR, BL in world space, normal, uv_idx)
        let faces: [([[f32; 3]; 4], [f32; 3], usize); 6] = [
            // Front (+Z)
            ([[cx - hx, cy0 + hy, cz + hz], [cx + hx, cy0 + hy, cz + hz], [cx + hx, cy0 - hy, cz + hz], [cx - hx, cy0 - hy, cz + hz]], [0.0, 0.0, 1.0], 0),
            // Back (-Z)
            ([[cx + hx, cy0 + hy, cz - hz], [cx - hx, cy0 + hy, cz - hz], [cx - hx, cy0 - hy, cz - hz], [cx + hx, cy0 - hy, cz - hz]], [0.0, 0.0, -1.0], 1),
            // Viewer-left (-X)
            ([[cx - hx, cy0 + hy, cz - hz], [cx - hx, cy0 + hy, cz + hz], [cx - hx, cy0 - hy, cz + hz], [cx - hx, cy0 - hy, cz - hz]], [-1.0, 0.0, 0.0], 2),
            // Viewer-right (+X)
            ([[cx + hx, cy0 + hy, cz + hz], [cx + hx, cy0 + hy, cz - hz], [cx + hx, cy0 - hy, cz - hz], [cx + hx, cy0 - hy, cz + hz]], [1.0, 0.0, 0.0], 3),
            // Top (+Y)
            ([[cx - hx, cy0 + hy, cz - hz], [cx + hx, cy0 + hy, cz - hz], [cx + hx, cy0 + hy, cz + hz], [cx - hx, cy0 + hy, cz + hz]], [0.0, 1.0, 0.0], 4),
            // Bottom (-Y)
            ([[cx - hx, cy0 - hy, cz + hz], [cx + hx, cy0 - hy, cz + hz], [cx + hx, cy0 - hy, cz - hz], [cx - hx, cy0 - hy, cz - hz]], [0.0, -1.0, 0.0], 5),
        ];

        for (corners, norm, uv_idx) in faces {
            // Rotate normal to camera space for backface culling & lighting
            let nx1 = norm[0] * cy + norm[2] * sy;
            let nz1 = -norm[0] * sy + norm[2] * cy;
            let ny2 = norm[1] * cp - nz1 * sp;
            let nz2 = norm[1] * sp + nz1 * cp;
            if nz2 <= 0.0 {
                continue;
            }

            let shade = (0.70 + 0.30 * (nx1 * light[0] + ny2 * light[1] + nz2 * light[2]).max(0.0))
                .clamp(0.65, 1.05);

            let p0 = project(corners[0]);
            let p1 = project(corners[1]);
            let p2 = project(corners[2]);
            let p3 = project(corners[3]);

            let (u0, v0, uw, vh) = part.uvs[uv_idx];
            let tris = [
                ([p0, p1, p2], [[u0, v0], [u0 + uw, v0], [u0 + uw, v0 + vh]]),
                ([p0, p2, p3], [[u0, v0], [u0 + uw, v0 + vh], [u0, v0 + vh]]),
            ];

            for (v, t) in tris {
                let min_x = v[0][0].min(v[1][0]).min(v[2][0]).floor().max(0.0) as usize;
                let max_x = v[0][0].max(v[1][0]).max(v[2][0]).ceil().min((width - 1) as f32) as usize;
                let min_y = v[0][1].min(v[1][1]).min(v[2][1]).floor().max(0.0) as usize;
                let max_y = v[0][1].max(v[1][1]).max(v[2][1]).ceil().min((height - 1) as f32) as usize;

                let area = (v[1][0] - v[0][0]) * (v[2][1] - v[0][1])
                    - (v[2][0] - v[0][0]) * (v[1][1] - v[0][1]);
                if area.abs() < 1e-4 {
                    continue;
                }
                let inv_area = 1.0 / area;

                for py in min_y..=max_y {
                    for px in min_x..=max_x {
                        let fx = px as f32 + 0.5;
                        let fy = py as f32 + 0.5;
                        let w0 = ((v[1][0] - fx) * (v[2][1] - fy) - (v[2][0] - fx) * (v[1][1] - fy)) * inv_area;
                        let w1 = ((v[2][0] - fx) * (v[0][1] - fy) - (v[0][0] - fx) * (v[2][1] - fy)) * inv_area;
                        let w2 = 1.0 - w0 - w1;
                        if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                            continue;
                        }

                        let z = w0 * v[0][2] + w1 * v[1][2] + w2 * v[2][2];
                        let idx_px = py * width + px;
                        if z >= depth_buf[idx_px] {
                            continue;
                        }

                        // Perspective-correct-ish UV interpolation
                        let tu = (w0 * t[0][0] + w1 * t[1][0] + w2 * t[2][0]).floor().clamp(0.0, 63.0) as usize;
                        let tv = (w0 * t[0][1] + w1 * t[1][1] + w2 * t[2][1]).floor().clamp(0.0, 63.0) as usize;
                        let si = (tv * 64 + tu) * 4;
                        let sa = skin_rgba[si + 3];
                        if part.is_overlay && sa < 20 {
                            continue;
                        }
                        if sa == 0 {
                            continue;
                        }

                        let r = ((skin_rgba[si] as f32) * shade).min(255.0) as u8;
                        let g = ((skin_rgba[si + 1] as f32) * shade).min(255.0) as u8;
                        let b = ((skin_rgba[si + 2] as f32) * shade).min(255.0) as u8;
                        let di = idx_px * 4;

                        if sa < 255 && color_buf[di + 3] > 0 {
                            let a = sa as f32 / 255.0;
                            let inv = 1.0 - a;
                            color_buf[di] = (r as f32 * a + color_buf[di] as f32 * inv) as u8;
                            color_buf[di + 1] = (g as f32 * a + color_buf[di + 1] as f32 * inv) as u8;
                            color_buf[di + 2] = (b as f32 * a + color_buf[di + 2] as f32 * inv) as u8;
                            color_buf[di + 3] = 255;
                        } else {
                            color_buf[di..di + 4].copy_from_slice(&[r, g, b, 255]);
                        }
                        depth_buf[idx_px] = z;
                    }
                }
            }
        }
    }

    // Optional 3D Minecraft cape attached to upper back, angled slightly backward (~11 deg) like in-game
    if let Some(cape) = cape_rgba {
        if cape.len() == 64 * 32 * 4 {
            let pivot_y = 8.0 + yo;
            let pivot_z = -2.25_f32;
            let tilt = 0.20_f32; // ~11.5 degrees backward
            let ct = tilt.cos();
            let st = tilt.sin();

            let tilt_pt = |local: [f32; 3]| -> [f32; 3] {
                // local y goes from 0 (top shoulder) down to -16 (bottom hem), local z in [-1, 0]
                let ry = local[1] * ct - local[2] * st;
                let rz = local[1] * st + local[2] * ct;
                [local[0], pivot_y + ry, pivot_z + rz]
            };
            let tilt_norm = |n: [f32; 3]| -> [f32; 3] {
                [n[0], n[1] * ct - n[2] * st, n[1] * st + n[2] * ct]
            };

            let (hx, h, d) = (5.0_f32, 16.0_f32, 1.0_f32);
            // Cape faces: (local corners TL, TR, BR, BL, local normal, cape UV (u0, v0, uw, vh))
            let cape_faces: [([[f32; 3]; 4], [f32; 3], (f32, f32, f32, f32)); 6] = [
                // Back of cape (-Z, main visible artwork when viewed from behind!)
                (
                    [[hx, 0.0, -d], [-hx, 0.0, -d], [-hx, -h, -d], [hx, -h, -d]],
                    [0.0, 0.0, -1.0],
                    (1.0, 1.0, 10.0, 16.0),
                ),
                // Inner/front of cape (+Z)
                (
                    [[-hx, 0.0, 0.0], [hx, 0.0, 0.0], [hx, -h, 0.0], [-hx, -h, 0.0]],
                    [0.0, 0.0, 1.0],
                    (12.0, 1.0, 10.0, 16.0),
                ),
                // Left edge (-X)
                (
                    [[-hx, 0.0, -d], [-hx, 0.0, 0.0], [-hx, -h, 0.0], [-hx, -h, -d]],
                    [-1.0, 0.0, 0.0],
                    (0.0, 1.0, 1.0, 16.0),
                ),
                // Right edge (+X)
                (
                    [[hx, 0.0, 0.0], [hx, 0.0, -d], [hx, -h, -d], [hx, -h, 0.0]],
                    [1.0, 0.0, 0.0],
                    (11.0, 1.0, 1.0, 16.0),
                ),
                // Top edge (+Y)
                (
                    [[-hx, 0.0, -d], [hx, 0.0, -d], [hx, 0.0, 0.0], [-hx, 0.0, 0.0]],
                    [0.0, 1.0, 0.0],
                    (1.0, 0.0, 10.0, 1.0),
                ),
                // Bottom edge (-Y)
                (
                    [[-hx, -h, 0.0], [hx, -h, 0.0], [hx, -h, -d], [-hx, -h, -d]],
                    [0.0, -1.0, 0.0],
                    (11.0, 0.0, 10.0, 1.0),
                ),
            ];

            for (l_corners, l_norm, (u0, v0, uw, vh)) in cape_faces {
                let norm = tilt_norm(l_norm);
                let nx1 = norm[0] * cy + norm[2] * sy;
                let nz1 = -norm[0] * sy + norm[2] * cy;
                let ny2 = norm[1] * cp - nz1 * sp;
                let nz2 = norm[1] * sp + nz1 * cp;
                if nz2 <= 0.0 {
                    continue;
                }
                let shade = (0.72 + 0.28 * (nx1 * light[0] + ny2 * light[1] + nz2 * light[2]).max(0.0))
                    .clamp(0.65, 1.05);

                let p0 = project(tilt_pt(l_corners[0]));
                let p1 = project(tilt_pt(l_corners[1]));
                let p2 = project(tilt_pt(l_corners[2]));
                let p3 = project(tilt_pt(l_corners[3]));

                let tris = [
                    ([p0, p1, p2], [[u0, v0], [u0 + uw, v0], [u0 + uw, v0 + vh]]),
                    ([p0, p2, p3], [[u0, v0], [u0 + uw, v0 + vh], [u0, v0 + vh]]),
                ];
                for (v, t) in tris {
                    let min_x = v[0][0].min(v[1][0]).min(v[2][0]).floor().max(0.0) as usize;
                    let max_x = v[0][0].max(v[1][0]).max(v[2][0]).ceil().min((width - 1) as f32) as usize;
                    let min_y = v[0][1].min(v[1][1]).min(v[2][1]).floor().max(0.0) as usize;
                    let max_y = v[0][1].max(v[1][1]).max(v[2][1]).ceil().min((height - 1) as f32) as usize;
                    let area = (v[1][0] - v[0][0]) * (v[2][1] - v[0][1])
                        - (v[2][0] - v[0][0]) * (v[1][1] - v[0][1]);
                    if area.abs() < 1e-4 {
                        continue;
                    }
                    let inv_area = 1.0 / area;
                    for py in min_y..=max_y {
                        for px in min_x..=max_x {
                            let fx = px as f32 + 0.5;
                            let fy = py as f32 + 0.5;
                            let w0 = ((v[1][0] - fx) * (v[2][1] - fy) - (v[2][0] - fx) * (v[1][1] - fy)) * inv_area;
                            let w1 = ((v[2][0] - fx) * (v[0][1] - fy) - (v[0][0] - fx) * (v[2][1] - fy)) * inv_area;
                            let w2 = 1.0 - w0 - w1;
                            if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                                continue;
                            }
                            let z = w0 * v[0][2] + w1 * v[1][2] + w2 * v[2][2];
                            let idx_px = py * width + px;
                            if z >= depth_buf[idx_px] {
                                continue;
                            }
                            let tu = (w0 * t[0][0] + w1 * t[1][0] + w2 * t[2][0]).floor().clamp(0.0, 63.0) as usize;
                            let tv = (w0 * t[0][1] + w1 * t[1][1] + w2 * t[2][1]).floor().clamp(0.0, 31.0) as usize;
                            let si = (tv * 64 + tu) * 4;
                            if cape[si + 3] == 0 {
                                continue;
                            }
                            let r = ((cape[si] as f32) * shade).min(255.0) as u8;
                            let g = ((cape[si + 1] as f32) * shade).min(255.0) as u8;
                            let b = ((cape[si + 2] as f32) * shade).min(255.0) as u8;
                            let di = idx_px * 4;
                            color_buf[di..di + 4].copy_from_slice(&[r, g, b, 255]);
                            depth_buf[idx_px] = z;
                        }
                    }
                }
            }
        }
    }

    color_buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_legacy_64x32_upgrade_to_64x64() {
        let mut legacy = image::RgbaImage::new(64, 32);
        legacy.put_pixel(4, 20, image::Rgba([10, 20, 30, 255]));
        legacy.put_pixel(44, 20, image::Rgba([40, 50, 60, 255]));
        let mut buf = std::io::Cursor::new(Vec::new());
        legacy.write_to(&mut buf, image::ImageFormat::Png).unwrap();

        let upgraded = decode_skin_to_64x64_rgba(buf.get_ref()).unwrap();
        assert_eq!(upgraded.len(), 64 * 64 * 4);
        // Right leg copied to left leg at (20, 52)
        let leg_i = (52 * 64 + 20) * 4;
        assert_eq!(&upgraded[leg_i..leg_i + 4], &[10, 20, 30, 255]);
        // Right arm copied to left arm at (36, 52)
        let arm_i = (52 * 64 + 36) * 4;
        assert_eq!(&upgraded[arm_i..arm_i + 4], &[40, 50, 60, 255]);
    }

    #[test]
    fn test_multipart_body_format() {
        let (ct, body) = build_skin_multipart_body("slim", b"\x89PNGtest");
        assert!(ct.starts_with("multipart/form-data; boundary="));
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains("name=\"variant\"\r\n\r\nslim\r\n"));
        assert!(text.contains("filename=\"skin.png\""));
        assert!(body.windows(8).any(|w| w == b"\x89PNGtest"));
    }

    #[test]
    fn test_render_character_preview_dimensions() {
        let skin = make_default_skin_rgba();
        let (w, h, rgba) = render_character_preview_16x32(&skin, SkinVariant::Classic, false, true);
        assert_eq!((w, h), (16, 32));
        assert_eq!(rgba.len(), 16 * 32 * 4);
        // Center of face (x=8, y=4) should be opaque
        let face_i = (4 * 16 + 8) * 4;
        assert_eq!(rgba[face_i + 3], 255);
    }

    #[test]
    fn test_inflate_single_zip_entry_and_cape_preview() {
        use std::io::Write;
        // Build a tiny 2-file zip in memory and extract file #2 using inflate_single_zip_entry
        let mut buf = Vec::new();
        {
            let mut zw = zip::ZipWriter::new(Cursor::new(&mut buf));
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zw.start_file("first.txt", opts).unwrap();
            zw.write_all(b"hello world").unwrap();
            zw.start_file("second.bin", opts).unwrap();
            zw.write_all(b"official-skin-bytes-1234567890").unwrap();
            zw.finish().unwrap();
        }
        let eocd = (0..=buf.len() - 22)
            .rev()
            .find(|&i| buf[i..i + 4] == [0x50, 0x4b, 0x05, 0x06])
            .unwrap();
        let cd_off = u32::from_le_bytes(buf[eocd + 16..eocd + 20].try_into().unwrap()) as usize;
        // Skip first CD entry
        let n1 = u16::from_le_bytes(buf[cd_off + 28..cd_off + 30].try_into().unwrap()) as usize;
        let e1 = u16::from_le_bytes(buf[cd_off + 30..cd_off + 32].try_into().unwrap()) as usize;
        let c1 = u16::from_le_bytes(buf[cd_off + 32..cd_off + 34].try_into().unwrap()) as usize;
        let cd2 = cd_off + 46 + n1 + e1 + c1;
        let n2 = u16::from_le_bytes(buf[cd2 + 28..cd2 + 30].try_into().unwrap()) as usize;
        let e2 = u16::from_le_bytes(buf[cd2 + 30..cd2 + 32].try_into().unwrap()) as usize;
        let c2 = u16::from_le_bytes(buf[cd2 + 32..cd2 + 34].try_into().unwrap()) as usize;
        let lfh2 = u32::from_le_bytes(buf[cd2 + 42..cd2 + 46].try_into().unwrap()) as usize;

        let extracted = inflate_single_zip_entry(&buf[lfh2..], &buf[cd2..cd2 + 46 + n2 + e2 + c2]).unwrap();
        assert_eq!(extracted, b"official-skin-bytes-1234567890");

        // Cape preview smoke check
        let mut cape = image::RgbaImage::new(64, 32);
        cape.put_pixel(5, 8, image::Rgba([220, 40, 80, 255]));
        let mut cbuf = Cursor::new(Vec::new());
        cape.write_to(&mut cbuf, image::ImageFormat::Png).unwrap();
        let (w, h, prev) = render_cape_preview_10x16(cbuf.get_ref()).unwrap();
        assert_eq!((w, h), (10, 16));
        let pi = (7 * 10 + 4) * 4;
        assert_eq!(&prev[pi..pi + 4], &[220, 40, 80, 255]);

        // Custom non-2:1 artwork image automatically converts to a valid 64x32 Minecraft cape PNG
        let art = image::RgbaImage::from_pixel(100, 160, image::Rgba([46, 160, 67, 255]));
        let mut abuf = Cursor::new(Vec::new());
        art.write_to(&mut abuf, image::ImageFormat::Png).unwrap();
        let norm_cape = normalize_cape_to_64x32_png(abuf.get_ref()).unwrap();
        let decoded = image::load_from_memory(&norm_cape).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (64, 32));
        let (_, _, norm_prev) = render_cape_preview_10x16(&norm_cape).unwrap();
        assert_eq!(&norm_prev[0..4], &[46, 160, 67, 255]);
    }

    #[tokio::test]
    #[ignore]
    async fn live_official_default_skins_smoke() {
        let tmp = std::env::temp_dir().join(format!("sl_defskins_{}", uuid::Uuid::new_v4()));
        let storage = Storage::with_root(tmp.clone()).unwrap();
        let client = crate::api::build_http_client().unwrap();
        let skins = ensure_official_default_skins(&client, &storage)
            .await
            .expect("fetch official default skins");
        assert_eq!(skins.len(), 9);
        for s in &skins {
            assert_eq!(s.rgba.len(), 64 * 64 * 4);
            println!("Verified official Mojang default skin: {} ({:?}, {} bytes)", s.name, s.variant, s.png_bytes.len());
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    #[ignore]
    async fn live_skin_stealer_smoke() {
        let client = crate::api::build_http_client().unwrap();
        let stolen = steal_skin_by_username(&client, "Notch")
            .await
            .expect("steal Notch skin");
        assert_eq!(stolen.username, "Notch");
        assert!(stolen.png_bytes.len() > 100);
        println!(
            "Stole skin for {} ({:?}, {} bytes)",
            stolen.username,
            stolen.variant,
            stolen.png_bytes.len()
        );
    }
}
