//! Shared HTTP JSON fetch helper. Failures degrade to `None` so the provider
//! chain can fall back.

use std::time::Duration;

use reqwest::Client;
use serde_json::Value;

pub(crate) const LRCLIB_UA: &str = "Krakel/0.1.0 (local desktop player; +lrclib)";
pub(crate) const NETEASE_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120 Safari/537.36";

pub(crate) fn default_client() -> Client {
    Client::builder()
        .timeout(Duration::from_secs(9))
        .build()
        .unwrap_or_else(|_| Client::new())
}

pub(crate) async fn fetch_json(
    client: &Client,
    url: &str,
    query: &[(&str, String)],
    headers: &[(&str, &str)],
) -> Option<Value> {
    let mut request = client
        .get(url)
        .header("Accept", "application/json")
        .query(query);
    for (key, value) in headers {
        request = request.header(*key, *value);
    }
    let response = request.send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    response.json::<Value>().await.ok()
}
