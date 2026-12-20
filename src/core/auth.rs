use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::config::{SERVER, app_config_dir};

const CALLBACK_TIMEOUT: Duration = Duration::from_secs(300);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const PRELAUNCH_TIMEOUT: Duration = Duration::from_secs(4);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthState {
    pub session_token: Option<String>,
    pub address: Option<String>,
    pub eligible: bool,
    pub reason: Option<String>,
    pub expires_at: Option<u64>,
}

impl AuthState {
    pub fn is_signed_in(&self) -> bool {
        self.session_token.as_deref().is_some_and(|t| !t.is_empty())
    }
}

#[derive(Debug, Deserialize)]
struct SessionResponse {
    token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AddressResponse {
    address: Option<String>,
    eligible: Option<bool>,
    reason: Option<String>,
    ttl: Option<u64>,
}

fn auth_file_path() -> Result<PathBuf> {
    Ok(app_config_dir()?.join("auth.toml"))
}

pub fn load_auth_state() -> AuthState {
    let Ok(path) = auth_file_path() else {
        return AuthState::default();
    };
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return AuthState::default();
    };
    toml::from_str(&raw).unwrap_or_else(|err| {
        tracing::warn!("Failed to parse auth state at {}: {err}", path.display());
        AuthState::default()
    })
}

pub fn save_auth_state(state: &AuthState) -> Result<()> {
    let path = auth_file_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let body = toml::to_string_pretty(state)?;
    std::fs::write(&path, body)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub fn sign_out() -> Result<AuthState> {
    let empty = AuthState::default();
    if let Ok(path) = auth_file_path()
        && path.exists()
    {
        std::fs::remove_file(&path)?;
    }
    Ok(empty)
}

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn generate_state() -> String {
    let mut hasher = Sha256::new();
    let rs = RandomState::new();
    let mut h1 = rs.build_hasher();
    h1.write_u64(now_epoch_secs());
    let h2 = RandomState::new().build_hasher().finish();
    hasher.update(h1.finish().to_le_bytes());
    hasher.update(h2.to_le_bytes());
    hasher.update(std::process::id().to_le_bytes());
    let full = crate::config::hex_lower(&hasher.finalize());
    full[..32].to_string()
}

fn html_page(title: &str, heading: &str, body: &str) -> String {
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>{title}</title>\
         <style>body{{background:#14130f;color:#d8d2c2;font-family:system-ui,sans-serif;\
         display:flex;align-items:center;justify-content:center;height:100vh;margin:0}}\
         .box{{max-width:360px;padding:28px 24px;text-align:center;border:1px solid #3a372f;\
         background:#1d1b16;border-radius:8px}}h1{{font-size:20px;margin:0 0 12px;color:#bee375}}\
         p{{font-size:14px;color:#8c8775;margin:0}}</style></head>\
         <body><main class=\"box\"><h1>{heading}</h1><p>{body}</p></main></body></html>"
    )
}

fn parse_callback_request(request_line: &str, expected_state: &str) -> Result<String> {
    let path = request_line
        .split_whitespace()
        .nth(1)
        .context("Malformed HTTP request line")?;
    let (route, query) = path.split_once('?').unwrap_or((path, ""));
    if !route.starts_with("/callback") {
        bail!("not_callback");
    }

    let mut code = None;
    let mut st = None;
    for pair in query.split('&').filter(|s| !s.is_empty()) {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "code" {
                code = Some(v.to_string());
            } else if k == "st" {
                st = Some(v.to_string());
            }
        }
    }

    if st.as_deref() != Some(expected_state) {
        bail!("state_mismatch");
    }
    code.filter(|c| !c.is_empty()).context("no_code")
}

async fn write_http_response(
    stream: &mut tokio::net::TcpStream,
    status: &str,
    content_type: &str,
    body: &str,
) {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes()).await;
    let _ = stream.flush().await;
}

fn build_client(timeout: Duration) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("node-fetch/1.0 (+https://github.com/bitinn/node-fetch)")
        .timeout(timeout)
        .build()
        .context("Failed to build HTTP client")
}

pub async fn sign_in_via_browser() -> Result<AuthState> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .context("Failed to bind loopback sign-in listener")?;
    let port = listener.local_addr()?.port();
    let state = generate_state();

    let authorize_url = format!(
        "{}/launcher/authorize?lp={port}&st={state}",
        SERVER.endpoints.base_url
    );
    tracing::info!("Opening browser sign-in on loopback :{port}");
    open::that_detached(&authorize_url).context("Failed to open system browser for sign-in")?;

    let code = tokio::time::timeout(CALLBACK_TIMEOUT, async {
        loop {
            let (mut stream, _) = listener.accept().await?;
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).await?;
            let req = String::from_utf8_lossy(&buf[..n]);
            let first_line = req.lines().next().unwrap_or("");

            match parse_callback_request(first_line, &state) {
                Ok(code) => {
                    let ok = html_page(
                        "OctoLauncher sign-in complete",
                        "You are signed in",
                        "You can close this tab and return to OctoWoW Launcher.",
                    );
                    write_http_response(&mut stream, "200 OK", "text/html", &ok).await;
                    return Ok(code);
                }
                Err(e) if e.to_string() == "not_callback" => {
                    write_http_response(&mut stream, "404 Not Found", "text/plain", "Not found")
                        .await;
                }
                Err(e) => {
                    let fail = html_page(
                        "OctoLauncher sign-in",
                        "Sign-in could not be completed",
                        "Please close this tab and try again from OctoWoW Launcher.",
                    );
                    write_http_response(&mut stream, "400 Bad Request", "text/html", &fail).await;
                    return Err(e);
                }
            }
        }
    })
    .await
    .context("Sign-in timed out after 5 minutes")??;

    let client = build_client(REQUEST_TIMEOUT)?;
    let resp = client
        .post(format!(
            "{}/api/launcher/session",
            SERVER.endpoints.base_url
        ))
        .header("x-launcher-version", env!("CARGO_PKG_VERSION"))
        .json(&serde_json::json!({ "code": code }))
        .send()
        .await
        .context("Could not reach the sign-in service")?;

    if resp.status().as_u16() == 429 {
        bail!("Too many sign-in attempts. Please wait a minute and try again.");
    }
    if !resp.status().is_success() {
        bail!("Sign-in could not be completed (HTTP {})", resp.status());
    }

    let data: SessionResponse = resp.json().await.context("Invalid sign-in response")?;
    let token = data
        .token
        .filter(|t| !t.is_empty())
        .context("Sign-in did not return a session token")?;

    let mut auth = AuthState {
        session_token: Some(token),
        ..Default::default()
    };
    save_auth_state(&auth)?;
    let _ = refresh_priority_address(&mut auth, REQUEST_TIMEOUT).await;
    Ok(auth)
}

pub async fn refresh_priority_address(auth: &mut AuthState, timeout: Duration) -> Result<()> {
    let Some(token) = auth.session_token.as_deref() else {
        bail!("Not signed in");
    };

    let client = build_client(timeout)?;
    let resp = client
        .post(format!(
            "{}/api/launcher/address",
            SERVER.endpoints.base_url
        ))
        .header("authorization", format!("Bearer {token}"))
        .header("x-launcher-version", env!("CARGO_PKG_VERSION"))
        .json(&serde_json::json!({}))
        .send()
        .await
        .context("Could not reach priority login service")?;

    if resp.status().as_u16() == 401 {
        *auth = AuthState {
            reason: Some("invalid_session".to_string()),
            ..Default::default()
        };
        let _ = save_auth_state(auth);
        bail!("Your launcher sign-in expired. Please sign in again.");
    }
    if !resp.status().is_success() {
        bail!("Priority address lookup failed (HTTP {})", resp.status());
    }

    let data: AddressResponse = resp.json().await.context("Invalid address response")?;
    let ttl = data.ttl.filter(|&t| t > 0).unwrap_or(3600);
    auth.address = data.address;
    auth.eligible = data.eligible.unwrap_or(false);
    auth.reason = data.reason;
    auth.expires_at = Some(now_epoch_secs().saturating_add(ttl));
    save_auth_state(auth)?;

    // Keep the priority address itself out of log files.
    tracing::info!(
        "Priority login address refreshed (eligible={})",
        auth.eligible
    );
    Ok(())
}

pub async fn resolve_priority_host_for_launch() -> Option<String> {
    let mut auth = load_auth_state();
    if !auth.is_signed_in() {
        return None;
    }

    if let Err(err) = refresh_priority_address(&mut auth, PRELAUNCH_TIMEOUT).await {
        tracing::warn!("Priority route check skipped: {err}");
    }

    let valid = auth.expires_at.is_some_and(|exp| exp > now_epoch_secs());
    if auth.eligible && valid {
        return auth.address;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_callback_validates_state_and_extracts_code() -> Result<()> {
        let code =
            parse_callback_request("GET /callback?code=abc123&st=deadbeef HTTP/1.1", "deadbeef")?;
        assert_eq!(code, "abc123");

        assert!(parse_callback_request("GET /favicon.ico HTTP/1.1", "deadbeef").is_err());
        assert!(
            parse_callback_request("GET /callback?code=abc&st=wrong HTTP/1.1", "deadbeef").is_err()
        );
        assert!(parse_callback_request("GET /callback?st=deadbeef HTTP/1.1", "deadbeef").is_err());
        Ok(())
    }
}
