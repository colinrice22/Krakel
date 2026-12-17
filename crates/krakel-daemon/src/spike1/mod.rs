//! Milestone 1 Spike 1 runner: keyring secrets, Spotify OAuth/Web API, and Soloist WS.

pub mod oauth;
pub mod playback;
pub mod web_checks;

use std::io::Read;

use anyhow::{bail, Result};

use krakel_os::{
    identity,
    paths::default_paths,
    secrets::{self, SPOTIFY_CLIENT_ID, SPOTIFY_REFRESH_TOKEN, SPOTIFY_SOLOIST_API_KEY},
};

fn print_help() {
    println!(
        "Krakel Spike 1 runner\n\n\
         Usage: just spike1 [command]\n\n\
         Commands:\n\
           run (default)        Run live Web API + Soloist WS checks\n\
           status               Show binary/keyring readiness (never prints values)\n\
           store-soloist-key    Read Soloist API key from stdin into Windows keyring\n\
           store-client-id      Read Spotify Client ID from stdin into Windows keyring\n\
           clear-soloist-key    Delete stored Soloist API key\n\
           clear-client-id      Delete stored Spotify Client ID\n\
           clear-refresh-token  Delete stored Spotify refresh token\n\
           help                 Show this help\n\n\
         Secrets are stored under Windows Credential Manager service `Krakel`."
    );
}

fn store_from_stdin(name: &str, label: &str) -> Result<()> {
    let mut value = String::new();
    std::io::stdin().read_to_string(&mut value)?;
    secrets::set_secret(name, &value)?;
    println!("Stored {label} in Windows Credential Manager (service Krakel).");
    Ok(())
}

fn clear_secret(name: &str, label: &str) -> Result<()> {
    let removed = secrets::delete_secret(name)?;
    println!(
        "{label} {}",
        if removed { "deleted" } else { "was not stored" }
    );
    Ok(())
}

async fn status() -> Result<()> {
    let paths = default_paths();
    println!("Krakel root: {}", paths.root().display());
    let exe = paths.soloist_exe();
    println!(
        "Soloist binary: {}",
        if exe.exists() {
            exe.display().to_string()
        } else {
            format!("MISSING ({})", exe.display())
        }
    );
    if exe.exists() {
        let output = tokio::process::Command::new(&exe)
            .arg("--version")
            .output()
            .await?;
        let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !version.is_empty() {
            println!("Soloist version: {version}");
        }
    }
    let check = |present: bool| if present { "stored" } else { "missing" };
    println!(
        "Soloist API key: {}",
        check(secrets::has_secret(SPOTIFY_SOLOIST_API_KEY)?)
    );
    println!(
        "Spotify Client ID: {}",
        check(secrets::has_secret(SPOTIFY_CLIENT_ID)?)
    );
    println!(
        "Spotify refresh token: {}",
        check(secrets::has_secret(SPOTIFY_REFRESH_TOKEN)?)
    );
    println!(
        "Identities: AUMID={} device={} redirect={}",
        identity::AUMID,
        identity::SOLOIST_DEVICE_NAME,
        identity::WEB_API_REDIRECT_URI
    );
    Ok(())
}

pub async fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("run") => run_live().await,
        Some("status") => status().await,
        Some("store-soloist-key") => store_from_stdin(SPOTIFY_SOLOIST_API_KEY, "Soloist API key"),
        Some("store-client-id") => store_from_stdin(SPOTIFY_CLIENT_ID, "Spotify Client ID"),
        Some("clear-soloist-key") => clear_secret(SPOTIFY_SOLOIST_API_KEY, "Soloist API key"),
        Some("clear-client-id") => clear_secret(SPOTIFY_CLIENT_ID, "Spotify Client ID"),
        Some("clear-refresh-token") => clear_secret(SPOTIFY_REFRESH_TOKEN, "Spotify refresh token"),
        Some("help" | "-h" | "--help") => {
            print_help();
            Ok(())
        }
        Some(other) => {
            eprintln!("unknown command: {other}\n");
            print_help();
            bail!("unknown spike1 command: {other}")
        }
    }
}

async fn run_live() -> Result<()> {
    println!("Krakel Spike 1 (Milestone 1) live verification");
    let paths = default_paths();
    if !paths.soloist_exe().exists() {
        bail!(
            "Soloist executable missing at {}. Download the official Windows x86_64 ZIP there.",
            paths.soloist_exe().display()
        );
    }
    let Some(soloist_key) = secrets::get_secret(SPOTIFY_SOLOIST_API_KEY)? else {
        bail!(
            "Missing Spotify Soloist API key in Windows keyring.\n\
             Store it without shell history exposure:\n\
             just spike1 store-soloist-key  (paste key on stdin, then Ctrl+Z + Enter on Windows)"
        );
    };
    let Some(client_id) = secrets::get_secret(SPOTIFY_CLIENT_ID)? else {
        bail!(
            "Missing Spotify Client ID in Windows keyring.\n\
             Store it without shell history exposure:\n\
             just spike1 store-client-id  (paste Client ID on stdin, then Ctrl+Z + Enter on Windows)"
        );
    };
    println!("PASS Windows keyring has Soloist API key + Spotify Client ID");

    let access_token = oauth::ensure_access_token(&client_id).await?;
    let report = web_checks::run(&access_token).await?;
    let playback_failures = playback::run(&paths, &soloist_key, &report).await?;

    let mut failures = report.failures.clone();
    failures.extend(playback_failures);
    if failures.is_empty() {
        println!("\nSPIKE 1 RESULT: PASS (Web API + Soloist WS + playback verified)");
        Ok(())
    } else {
        println!("\nSPIKE 1 RESULT: FAIL ({} issue(s))", failures.len());
        for failure in &failures {
            println!("  - {failure}");
        }
        bail!("Spike 1 finished with {} issue(s)", failures.len())
    }
}
