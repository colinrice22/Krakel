use std::collections::HashMap;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use krakel_os::secrets::{self, SPOTIFY_REFRESH_TOKEN};
use krakel_webapi::auth::{
    build_authorize_url, exchange_code, refresh_access_token, TokenResponse, DEFAULT_REDIRECT_URI,
    SCOPES,
};
use krakel_webapi::pkce::{random_state, PkcePair};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

const CALLBACK_BIND: &str = "127.0.0.1:43821";
const LOGIN_TIMEOUT: Duration = Duration::from_secs(180);

pub async fn ensure_access_token(client_id: &str) -> Result<String> {
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()?;
    if let Some(refresh) = secrets::get_secret(SPOTIFY_REFRESH_TOKEN)? {
        match refresh_access_token(&http, client_id, &refresh).await {
            Ok(token) => {
                if let Some(rotated) = token.refresh_token.as_deref() {
                    secrets::set_secret(SPOTIFY_REFRESH_TOKEN, rotated)?;
                }
                println!("PASS refreshed Spotify access token from Windows keyring");
                return Ok(token.access_token);
            }
            Err(err) => {
                println!("WARN stored Spotify refresh token was rejected; starting browser login");
                let _ = err;
                let _ = secrets::delete_secret(SPOTIFY_REFRESH_TOKEN);
            }
        }
    }
    interactive_login(&http, client_id).await
}

async fn interactive_login(http: &reqwest::Client, client_id: &str) -> Result<String> {
    let listener = TcpListener::bind(CALLBACK_BIND)
        .await
        .with_context(|| format!("bind OAuth callback {CALLBACK_BIND} (close prior spike1)"))?;
    let pair = PkcePair::generate();
    let state = random_state();
    let url = build_authorize_url(
        client_id,
        DEFAULT_REDIRECT_URI,
        &state,
        &pair.challenge,
        SCOPES,
    );
    if url.is_empty() {
        bail!("could not build Spotify authorize URL");
    }
    open_browser(&url)?;
    println!(
        "ACTION: Finish Spotify login in the browser (callback {DEFAULT_REDIRECT_URI}). Waiting up to {}s...",
        LOGIN_TIMEOUT.as_secs()
    );

    let (mut stream, _) = tokio::time::timeout(LOGIN_TIMEOUT, listener.accept())
        .await
        .map_err(|_| anyhow!("timed out waiting for Spotify OAuth callback"))??;
    let mut buffer = [0u8; 8192];
    let read = tokio::time::timeout(Duration::from_secs(10), stream.read(&mut buffer))
        .await
        .context("OAuth callback read timed out")??;
    let request = String::from_utf8_lossy(&buffer[..read]);
    let request_line = request.lines().next().unwrap_or_default();
    let raw_path = request_line.split_whitespace().nth(1).unwrap_or_default();
    let callback = Url::parse(&format!("http://127.0.0.1{raw_path}"))
        .context("parse OAuth callback request")?;
    let params: HashMap<String, String> = callback.query_pairs().into_owned().collect();

    if let Some(error) = params.get("error") {
        write_response(&mut stream, "Krakel login cancelled.").await;
        bail!("Spotify authorization error: {error}");
    }
    if params.get("state").map(String::as_str) != Some(state.as_str()) {
        write_response(&mut stream, "Krakel login state mismatch.").await;
        bail!("OAuth state mismatch");
    }
    let Some(code) = params.get("code").cloned() else {
        write_response(&mut stream, "Krakel login missing code.").await;
        bail!("OAuth callback missing code");
    };
    write_response(
        &mut stream,
        "Krakel OAuth complete. You can close this tab and return to the terminal.",
    )
    .await;

    let token: TokenResponse =
        exchange_code(http, client_id, &code, DEFAULT_REDIRECT_URI, &pair.verifier).await?;
    let refresh = token
        .refresh_token
        .as_deref()
        .ok_or_else(|| anyhow!("Spotify did not return a refresh token"))?;
    secrets::set_secret(SPOTIFY_REFRESH_TOKEN, refresh)?;
    println!("PASS Spotify OAuth complete; refresh token stored in Windows keyring");
    Ok(token.access_token)
}

async fn write_response(stream: &mut tokio::net::TcpStream, message: &str) {
    let body = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Krakel</title></head>\
         <body style=\"font-family:sans-serif;padding:2rem\"><h1>KRAKEL</h1><p>{message}</p></body></html>"
    );
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes()).await;
    let _ = stream.write_all(body.as_bytes()).await;
    let _ = stream.shutdown().await;
}

fn open_browser(url: &str) -> Result<()> {
    #[cfg(windows)]
    {
        // Avoid `cmd /C start` so `&` in the query string is not parsed as a shell separator.
        std::process::Command::new("rundll32.exe")
            .arg("url.dll,FileProtocolHandler")
            .arg(url)
            .spawn()
            .context("open default browser for Spotify OAuth")?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(url)
            .spawn()
            .context("open default browser for Spotify OAuth")?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .context("open default browser for Spotify OAuth")?;
    }
    Ok(())
}
