use crate::api::auth;
use crate::models::{Account, AccountKind, SkinVariant};
use anyhow::{anyhow, Context, Result};
use base64::Engine as _;
use reqwest::Client;
use serde::Deserialize;
use sha2::Digest as _;
use uuid::Uuid;

const MOJANG_NAME_TO_UUID_URL: &str = "https://api.mojang.com/users/profiles/minecraft";
const MOJANG_SESSION_PROFILE_URL: &str =
    "https://sessionserver.mojang.com/session/minecraft/profile";
const MC_SKINS_UPLOAD_URL: &str = "https://api.minecraftservices.com/minecraft/profile/skins";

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
    }

    Ok(active_acc)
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
