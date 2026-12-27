use crate::models::{Account, AccountKind, DeviceCodePrompt};
use anyhow::{anyhow, Context, Result};
use chrono::{Duration, Utc};
use reqwest::Client;
use serde::Deserialize;
use uuid::Uuid;

const MSA_DEVICE_CODE_URL: &str =
    "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const MSA_TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const XBL_AUTH_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS_AUTH_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MC_AUTH_URL: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
const MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";

#[derive(Debug, Deserialize)]
struct DeviceCodeResponse {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_in: u64,
    #[serde(default = "default_interval")]
    interval: u64,
    #[serde(default)]
    message: String,
}

fn default_interval() -> u64 {
    5
}

#[derive(Debug, Deserialize)]
struct MsaTokenResponse {
    access_token: Option<String>,
    refresh_token: Option<String>,
    #[allow(dead_code)]
    expires_in: Option<i64>,
    error: Option<String>,
    error_description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct XboxAuthResponse {
    #[serde(rename = "Token")]
    token: String,
    #[serde(rename = "DisplayClaims")]
    display_claims: XboxDisplayClaims,
}

#[derive(Debug, Deserialize)]
struct XboxDisplayClaims {
    xui: Vec<XboxXui>,
}

#[derive(Debug, Deserialize)]
struct XboxXui {
    uhs: String,
    #[serde(default)]
    xid: Option<String>,
}

#[derive(Debug, Deserialize)]
struct XstsErrorResponse {
    #[serde(rename = "XErr")]
    xerr: Option<u64>,
    #[serde(rename = "Message")]
    message: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MinecraftAuthResponse {
    access_token: String,
    expires_in: i64,
}

#[derive(Debug, Deserialize)]
struct MinecraftProfileResponse {
    id: String,
    name: String,
    #[serde(default)]
    skins: Vec<MinecraftSkin>,
}

#[derive(Debug, Deserialize)]
struct MinecraftSkin {
    url: String,
    #[serde(default)]
    state: String,
}

/// Step 1 of Microsoft Device Code flow: requests a short user code + login URL.
pub async fn start_device_code_flow(
    client: &Client,
    azure_client_id: &str,
) -> Result<DeviceCodePrompt> {
    let client_id = azure_client_id.trim();
    if client_id.is_empty() {
        return Err(anyhow!(
            "No Azure Client ID configured. Open Settings -> Microsoft Auth and enter your Azure App Registration Client ID, or add an Offline profile."
        ));
    }

    let resp = client
        .post(MSA_DEVICE_CODE_URL)
        .form(&[
            ("client_id", client_id),
            ("scope", "XboxLive.signin offline_access"),
        ])
        .send()
        .await
        .context("Failed to contact Microsoft OAuth devicecode endpoint")?;

    if !resp.status().is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(anyhow!("Microsoft device code request failed: {}", text));
    }

    let dc: DeviceCodeResponse = resp.json().await?;
    Ok(DeviceCodePrompt {
        user_code: dc.user_code,
        verification_uri: dc.verification_uri,
        message: dc.message,
        device_code: dc.device_code,
        interval: dc.interval.max(3),
        expires_in: dc.expires_in,
    })
}

/// Step 2..6: Polls until the user completes sign-in in their browser, then exchanges
/// MSA -> Xbox Live -> XSTS -> Minecraft Services -> Profile.
pub async fn poll_and_complete_microsoft_login(
    client: &Client,
    azure_client_id: &str,
    prompt: &DeviceCodePrompt,
    cancel_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<Account> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(prompt.expires_in);
    let mut interval = prompt.interval.max(3);

    let (msa_access, msa_refresh) = loop {
        if cancel_flag.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(anyhow!("Microsoft sign-in cancelled."));
        }
        if std::time::Instant::now() >= deadline {
            return Err(anyhow!("Sign-in code expired. Please try again."));
        }

        tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
        if cancel_flag.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(anyhow!("Microsoft sign-in cancelled."));
        }

        let resp = client
            .post(MSA_TOKEN_URL)
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", azure_client_id.trim()),
                ("device_code", &prompt.device_code),
            ])
            .send()
            .await?;

        let body: MsaTokenResponse = resp.json().await?;
        if let Some(access) = body.access_token {
            break (access, body.refresh_token);
        }

        match body.error.as_deref() {
            Some("authorization_pending") => continue,
            Some("slow_down") => {
                interval += 5;
                continue;
            }
            Some("authorization_declined") => {
                return Err(anyhow!("Sign-in was declined in the browser."));
            }
            Some("expired_token") => {
                return Err(anyhow!("Sign-in code expired. Please start again."));
            }
            other => {
                return Err(anyhow!(
                    "Microsoft token error ({}): {}",
                    other.unwrap_or("unknown"),
                    body.error_description.unwrap_or_default()
                ));
            }
        }
    };

    exchange_msa_token_for_account(client, &msa_access, msa_refresh, None).await
}

/// Refreshes an expired Microsoft account's Minecraft access token using its saved refresh token.
pub async fn refresh_microsoft_account(
    client: &Client,
    azure_client_id: &str,
    account: &Account,
) -> Result<Account> {
    let refresh_token = account
        .refresh_token
        .as_deref()
        .ok_or_else(|| anyhow!("No refresh token saved for {}", account.username))?;
    let client_id = azure_client_id.trim();
    if client_id.is_empty() {
        return Err(anyhow!("Azure Client ID is empty in Settings."));
    }

    let resp = client
        .post(MSA_TOKEN_URL)
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", client_id),
            ("refresh_token", refresh_token),
            ("scope", "XboxLive.signin offline_access"),
        ])
        .send()
        .await?;

    let body: MsaTokenResponse = resp.json().await?;
    let access = body.access_token.ok_or_else(|| {
        anyhow!(
            "Token refresh failed: {}",
            body.error_description
                .or(body.error)
                .unwrap_or_else(|| "unknown error".into())
        )
    })?;

    exchange_msa_token_for_account(
        client,
        &access,
        body.refresh_token.or_else(|| account.refresh_token.clone()),
        Some(account.id.clone()),
    )
    .await
}

async fn exchange_msa_token_for_account(
    client: &Client,
    msa_access_token: &str,
    msa_refresh_token: Option<String>,
    existing_id: Option<String>,
) -> Result<Account> {
    // 1. Xbox Live
    let xbl_payload = serde_json::json!({
        "Properties": {
            "AuthMethod": "RPS",
            "SiteName": "user.auth.xboxlive.com",
            "RpsTicket": format!("d={}", msa_access_token)
        },
        "RelyingParty": "http://auth.xboxlive.com",
        "TokenType": "JWT"
    });

    let xbl_resp: XboxAuthResponse = client
        .post(XBL_AUTH_URL)
        .json(&xbl_payload)
        .send()
        .await?
        .error_for_status()
        .context("Xbox Live authentication failed")?
        .json()
        .await?;

    // 2. XSTS
    let xsts_payload = serde_json::json!({
        "Properties": {
            "SandboxId": "RETAIL",
            "UserTokens": [xbl_resp.token]
        },
        "RelyingParty": "rp://api.minecraftservices.com/",
        "TokenType": "JWT"
    });

    let xsts_http = client.post(XSTS_AUTH_URL).json(&xsts_payload).send().await?;
    if !xsts_http.status().is_success() {
        let err_body = xsts_http.text().await.unwrap_or_default();
        if let Ok(xerr) = serde_json::from_str::<XstsErrorResponse>(&err_body) {
            let reason = match xerr.xerr {
                Some(2148916233) => "This Microsoft account has no Xbox profile yet. Sign into xbox.com once to create one.",
                Some(2148916235) => "Xbox Live is unavailable in this country/region.",
                Some(2148916236) | Some(2148916237) => "Account requires adult verification on Xbox Live.",
                Some(2148916238) => "This is a child account and must be added to a Microsoft Family group.",
                _ => xerr.message.as_deref().unwrap_or("XSTS authorization failed"),
            };
            return Err(anyhow!("Xbox Live error: {}", reason));
        }
        return Err(anyhow!("XSTS auth failed: {}", err_body));
    }

    let xsts_resp: XboxAuthResponse = xsts_http.json().await?;
    let xui = xsts_resp
        .display_claims
        .xui
        .first()
        .ok_or_else(|| anyhow!("Missing Xbox user hash (uhs)"))?;

    // 3. Minecraft Services token
    let mc_payload = serde_json::json!({
        "identityToken": format!("XBL3.0 x={};{}", xui.uhs, xsts_resp.token)
    });
    let mc_http = client.post(MC_AUTH_URL).json(&mc_payload).send().await?;
    if !mc_http.status().is_success() {
        let status = mc_http.status();
        let body = mc_http.text().await.unwrap_or_default();
        return Err(anyhow!(
            "Minecraft authentication failed (HTTP {}): {}. Make sure your Azure App Client ID is approved for Minecraft authentication.",
            status,
            body
        ));
    }
    let mc_auth: MinecraftAuthResponse = mc_http.json().await?;

    // 4. Minecraft Profile
    let prof_http = client
        .get(MC_PROFILE_URL)
        .bearer_auth(&mc_auth.access_token)
        .send()
        .await?;
    if !prof_http.status().is_success() {
        return Err(anyhow!(
            "Could not load Minecraft Java profile (HTTP {}). Verify this Microsoft account owns Minecraft: Java Edition.",
            prof_http.status()
        ));
    }
    let profile: MinecraftProfileResponse = prof_http.json().await?;

    let formatted_uuid = format_dashed_uuid(&profile.id);
    let skin_url = profile
        .skins
        .iter()
        .find(|s| s.state.eq_ignore_ascii_case("ACTIVE"))
        .or_else(|| profile.skins.first())
        .map(|s| s.url.clone());

    Ok(Account {
        id: existing_id.unwrap_or_else(|| Uuid::new_v4().to_string()),
        username: profile.name,
        uuid: formatted_uuid,
        kind: AccountKind::Microsoft,
        access_token: Some(mc_auth.access_token),
        refresh_token: msa_refresh_token,
        expires_at: Some(Utc::now() + Duration::seconds(mc_auth.expires_in)),
        xuid: xui.xid.clone(),
        skin_url,
    })
}

fn format_dashed_uuid(raw: &str) -> String {
    let clean: String = raw.chars().filter(|c| *c != '-').collect();
    if clean.len() == 32 {
        format!(
            "{}-{}-{}-{}-{}",
            &clean[0..8],
            &clean[8..12],
            &clean[12..16],
            &clean[16..20],
            &clean[20..32]
        )
    } else {
        raw.to_string()
    }
}
