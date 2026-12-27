use crate::models::{Account, AccountKind, DeviceCodePrompt, MinecraftCape};
use anyhow::{anyhow, Context, Result};
use base64::Engine as _;
use chrono::{Duration, Utc};
use reqwest::Client;
use serde::Deserialize;
use sha2::Digest as _;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use uuid::Uuid;

pub const DEFAULT_AZURE_CLIENT_ID: &str = "479abea6-c1f8-496a-be48-feebd252c962";

const MSA_AUTHORIZE_URL: &str =
    "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize";
const MSA_DEVICE_CODE_URL: &str =
    "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const MSA_TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const XBL_AUTH_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS_AUTH_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MC_AUTH_URL: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
const MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";
const MINECRAFT_COBRAND_ID: &str = "8058f65d-ce06-4c30-9559-473c9275a65d";

pub fn effective_client_id(configured: &str) -> &str {
    let trimmed = configured.trim();
    if trimmed.is_empty() {
        DEFAULT_AZURE_CLIENT_ID
    } else {
        trimmed
    }
}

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
    #[serde(default)]
    capes: Vec<MinecraftCape>,
}

#[derive(Debug, Deserialize)]
struct MinecraftSkin {
    url: String,
    #[serde(default)]
    state: String,
}

/// Opens a Modrinth-style standalone Microsoft Sign-In popout window (Edge App Mode with
/// Minecraft green cobranding and Windows Hello passkey support), captures the OAuth2 PKCE
/// callback on localhost, auto-closes the popout, and signs into Minecraft Java Edition.
pub async fn login_with_popout_window(
    client: &Client,
    azure_client_id: &str,
    cancel_flag: Arc<AtomicBool>,
) -> Result<Account> {
    let client_id = effective_client_id(azure_client_id);

    // 1. PKCE S256 verifier & challenge + CSRF state
    let verifier = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let mut sha = sha2::Sha256::new();
    sha.update(verifier.as_bytes());
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sha.finalize());
    let state = Uuid::new_v4().simple().to_string();

    // 2. Bind ephemeral localhost callback port
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .context("Failed to bind local OAuth callback port")?;
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://localhost:{}", port);

    let auth_url = format!(
        "{}?client_id={}&response_type=code&redirect_uri={}&scope={}&code_challenge={}&code_challenge_method=S256&state={}&cobrandid={}&prompt=select_account",
        MSA_AUTHORIZE_URL,
        urlencoding::encode(client_id),
        urlencoding::encode(&redirect_uri),
        urlencoding::encode("XboxLive.signin offline_access"),
        urlencoding::encode(&challenge),
        urlencoding::encode(&state),
        MINECRAFT_COBRAND_ID
    );

    // 3. Launch standalone frameless popout window (Edge --app mode, fallback to Chrome --app, then default browser)
    open_auth_popout_window(&auth_url)?;

    // 4. Wait for the OAuth callback on localhost (up to 5 minutes)
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(300);
    let auth_code = loop {
        if cancel_flag.load(Ordering::Relaxed) {
            return Err(anyhow!("Microsoft sign-in cancelled."));
        }
        let now = tokio::time::Instant::now();
        if now >= deadline {
            return Err(anyhow!("Sign-in timed out after 5 minutes."));
        }

        let accept_res = tokio::time::timeout(
            std::time::Duration::from_millis(400),
            listener.accept(),
        )
        .await;

        let Ok(Ok((mut socket, _))) = accept_res else {
            continue;
        };

        let mut buf = vec![0u8; 8192];
        let n = socket.read(&mut buf).await.unwrap_or(0);
        if n == 0 {
            continue;
        }
        let req_str = String::from_utf8_lossy(&buf[..n]);
        let first_line = req_str.lines().next().unwrap_or("");
        let target = first_line.split_whitespace().nth(1).unwrap_or("/");

        // Ignore favicon or unrelated requests
        if !target.contains('?') {
            let _ = socket
                .write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
                .await;
            continue;
        }

        let query = target.split_once('?').map(|(_, q)| q).unwrap_or("");
        let mut code_opt: Option<String> = None;
        let mut state_opt: Option<String> = None;
        let mut err_opt: Option<String> = None;
        let mut err_desc_opt: Option<String> = None;

        for pair in query.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                let val = urlencoding::decode(v).map(|c| c.into_owned()).unwrap_or_else(|_| v.to_string());
                match k {
                    "code" => code_opt = Some(val),
                    "state" => state_opt = Some(val),
                    "error" => err_opt = Some(val),
                    "error_description" => err_desc_opt = Some(val),
                    _ => {}
                }
            }
        }

        if let Some(err) = err_opt {
            let html = callback_html("Sign-in cancelled", "You can close this window and return to Simple Launcher.", false);
            let _ = write_http_html(&mut socket, &html).await;
            return Err(anyhow!(
                "Microsoft sign-in failed ({}): {}",
                err,
                err_desc_opt.unwrap_or_default()
            ));
        }

        if let Some(code) = code_opt {
            if state_opt.as_deref() != Some(state.as_str()) {
                let html = callback_html("Security check failed", "State mismatch. Please try signing in again.", false);
                let _ = write_http_html(&mut socket, &html).await;
                return Err(anyhow!("OAuth state mismatch — please try signing in again."));
            }
            let html = callback_html(
                "Signed in to Simple Launcher",
                "Finishing Minecraft sign-in... You can close this window.",
                true,
            );
            let _ = write_http_html(&mut socket, &html).await;
            break code;
        }
    };

    // 5. Exchange Authorization Code + PKCE verifier for MSA tokens
    let token_resp = client
        .post(MSA_TOKEN_URL)
        .form(&[
            ("client_id", client_id),
            ("grant_type", "authorization_code"),
            ("code", auth_code.as_str()),
            ("redirect_uri", redirect_uri.as_str()),
            ("code_verifier", verifier.as_str()),
            ("scope", "XboxLive.signin offline_access"),
        ])
        .send()
        .await
        .context("Failed exchanging authorization code for Microsoft token")?;

    let body: MsaTokenResponse = token_resp.json().await?;
    let msa_access = body.access_token.ok_or_else(|| {
        anyhow!(
            "Microsoft token exchange failed: {}",
            body.error_description
                .or(body.error)
                .unwrap_or_else(|| "unknown error".into())
        )
    })?;

    exchange_msa_token_for_account(client, &msa_access, body.refresh_token, None).await
}

fn open_auth_popout_window(url: &str) -> Result<()> {
    let app_arg = format!("--app={}", url);

    #[cfg(target_os = "windows")]
    {
        let candidates = [
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        ];
        for p in candidates {
            if Path::new(p).is_file()
                && Command::new(p)
                    .args([&app_arg, "--new-window", "--window-size=620,740"])
                    .spawn()
                    .is_ok()
            {
                return Ok(());
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        let candidates = [
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
        ];
        for p in candidates {
            if Path::new(p).is_file()
                && Command::new(p)
                    .args([&app_arg, "--new-window", "--window-size=620,740"])
                    .spawn()
                    .is_ok()
            {
                return Ok(());
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        let _ = Path::new("");
        for bin in [
            "google-chrome",
            "chromium",
            "chromium-browser",
            "microsoft-edge",
            "brave-browser",
        ] {
            if Command::new(bin)
                .args([&app_arg, "--new-window", "--window-size=620,740"])
                .spawn()
                .is_ok()
            {
                return Ok(());
            }
        }
    }

    open::that(url).context("Failed to open Microsoft sign-in window")?;
    Ok(())
}

fn callback_html(title: &str, subtitle: &str, auto_close: bool) -> String {
    let close_script = if auto_close {
        "<script>setTimeout(function(){ window.close(); }, 650);</script>"
    } else {
        ""
    };
    format!(
        "<!doctype html><html><head><meta charset='utf-8'><title>{title}</title>\
         <style>body{{margin:0;height:100vh;display:grid;place-items:center;background:#16181d;color:#e6edf3;\
         font-family:-apple-system,Segoe UI,sans-serif;text-align:center}}\
         .box{{background:#1c1f26;border:1px solid #2c313c;border-radius:10px;padding:28px 36px;max-width:380px}}\
         h2{{margin:0 0 8px;color:#3fb950;font-size:20px}}p{{margin:0;color:#8b949e;font-size:14px}}</style></head>\
         <body><div class='box'><h2>{title}</h2><p>{subtitle}</p></div>{close_script}</body></html>"
    )
}

async fn write_http_html(socket: &mut tokio::net::TcpStream, html: &str) -> Result<()> {
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        html.len(),
        html
    );
    socket.write_all(resp.as_bytes()).await?;
    socket.flush().await?;
    Ok(())
}

/// Device Code fallback flow: requests a short user code + login URL.
pub async fn start_device_code_flow(
    client: &Client,
    azure_client_id: &str,
) -> Result<DeviceCodePrompt> {
    let client_id = effective_client_id(azure_client_id);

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

pub async fn poll_and_complete_microsoft_login(
    client: &Client,
    azure_client_id: &str,
    prompt: &DeviceCodePrompt,
    cancel_flag: Arc<AtomicBool>,
) -> Result<Account> {
    let client_id = effective_client_id(azure_client_id);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(prompt.expires_in);
    let mut interval = prompt.interval.max(3);

    let (msa_access, msa_refresh) = loop {
        if cancel_flag.load(Ordering::Relaxed) {
            return Err(anyhow!("Microsoft sign-in cancelled."));
        }
        if std::time::Instant::now() >= deadline {
            return Err(anyhow!("Sign-in code expired. Please try again."));
        }

        tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
        if cancel_flag.load(Ordering::Relaxed) {
            return Err(anyhow!("Microsoft sign-in cancelled."));
        }

        let resp = client
            .post(MSA_TOKEN_URL)
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", client_id),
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
                return Err(anyhow!("Sign-in was declined."));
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

pub async fn refresh_microsoft_account(
    client: &Client,
    azure_client_id: &str,
    account: &Account,
) -> Result<Account> {
    let refresh_token = account
        .refresh_token
        .as_deref()
        .ok_or_else(|| anyhow!("No refresh token saved for {}", account.username))?;
    let client_id = effective_client_id(azure_client_id);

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

    let mc_payload = serde_json::json!({
        "identityToken": format!("XBL3.0 x={};{}", xui.uhs, xsts_resp.token)
    });
    let mc_http = client.post(MC_AUTH_URL).json(&mc_payload).send().await?;
    if !mc_http.status().is_success() {
        let status = mc_http.status();
        let body = mc_http.text().await.unwrap_or_default();
        return Err(anyhow!(
            "Minecraft authentication failed (HTTP {}): {}",
            status,
            body
        ));
    }
    let mc_auth: MinecraftAuthResponse = mc_http.json().await?;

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
        capes: profile.capes,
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
