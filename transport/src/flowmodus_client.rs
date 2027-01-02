//! Read-only FlowModus projection client (Cellrix backend side only).
//!
//! The browser never talks to FlowModus directly: Cellrix's `serve` backend
//! fetches `/api/projection` and projects the embedded contract plus
//! non-secret connection stages into `/api/llm-options`.
//!
//! `/api/projection` embeds the same `/api/contract` facts unchanged, so the
//! model picker, standalone client and automation agent read one fact source.

use std::time::Duration;

async fn fetch_json(base: &str, path: &str, label: &str) -> Result<serde_json::Value, String> {
    let base = base.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err(format!("flowmodus {label} endpoint is empty"));
    }
    let url = format!("{base}{path}");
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
        return Err(format!("flowmodus {label} HTTP {}", status.as_u16()));
    }
    resp.json::<serde_json::Value>()
        .await
        .map_err(|e| format!("flowmodus {label} invalid: {e}"))
}

/// Fetch the public projection read model (`GET /api/projection`, ADR-0115):
/// embedded contract + separate five-stage flags + non-secret connection state.
pub async fn fetch_projection(base: &str) -> Result<serde_json::Value, String> {
    fetch_json(base, "/api/projection", "projection").await
}

/// Backwards-compatible helper for callers that only need the model contract:
/// reads the embedded `contract` object from the same projection response.
pub async fn fetch_contract(base: &str) -> Result<serde_json::Value, String> {
    let projection = fetch_projection(base).await?;
    projection
        .get("contract")
        .cloned()
        .filter(|v| v.is_object())
        .ok_or_else(|| "flowmodus projection missing contract".to_string())
}
