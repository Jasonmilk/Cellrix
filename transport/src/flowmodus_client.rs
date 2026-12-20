//! Read-only FlowModus contract client (Cellrix backend side only).
//!
//! The browser never talks to FlowModus directly: Cellrix's `serve` backend
//! fetches `/api/contract` and projects it into `/api/llm-options`.

use std::time::Duration;

/// Fetch `GET {base}/api/contract`. The call is loopback/local ecosystem
/// infrastructure and bypasses ambient proxies; errors are named, never padded.
pub async fn fetch_contract(base: &str) -> Result<serde_json::Value, String> {
    let base = base.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("flowmodus contract endpoint is empty".to_string());
    }
    let url = format!("{base}/api/contract");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .pool_max_idle_per_host(0)
        .no_proxy()
        .build()
        .map_err(|e| format!("flowmodus client: {e}"))?;
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("flowmodus_unreachable: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("flowmodus contract HTTP {}", status.as_u16()));
    }
    resp.json::<serde_json::Value>()
        .await
        .map_err(|e| format!("flowmodus contract invalid: {e}"))
}
