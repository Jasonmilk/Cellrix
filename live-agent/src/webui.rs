//! WebUI action-face projection for live-agent.
//!
//! Anaphase stays the single source of truth: sessions come from
//! `/v1/sessions`, transcript rows from `/v1/events`, model preference from
//! `/v1/model-preference`. This module only assembles those facts into the
//! snapshot wire shape Cellrix renders; it never invents a preference or a
//! period anchor when an upstream read fails.

use cellrix_protocol::SemanticSnapshot;
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeriodRow {
    pub period_id: String,
    pub parent: Option<String>,
    pub conversation_id: Option<String>,
    pub preview: String,
    pub first_ts: String,
    pub last_ts: String,
}

#[derive(Debug, Clone)]
pub struct ConversationGroup {
    pub root: String,
    pub label: String,
    pub periods: Vec<String>,
}

fn local_client() -> reqwest::Client {
    reqwest::Client::builder().no_proxy().build().expect("local webui client")
}

pub fn parse_periods(doc: &Value) -> Vec<PeriodRow> {
    let Some(arr) = doc.get("periods").and_then(|p| p.as_array()) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|p| {
            let period_id = p.get("period_id").and_then(Value::as_str)?.trim();
            if period_id.is_empty() {
                return None;
            }
            Some(PeriodRow {
                period_id: period_id.to_string(),
                parent: p.get("parent").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string),
                conversation_id: p.get("conversation_id").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string),
                preview: p.get("preview").and_then(Value::as_str).unwrap_or("").to_string(),
                first_ts: p.get("first_ts").and_then(Value::as_str).unwrap_or("").to_string(),
                last_ts: p.get("last_ts").and_then(Value::as_str).unwrap_or("").to_string(),
            })
        })
        .collect()
}

/// Every period's conversation root: `conversation_id` when upstream provided
/// it, else walk the `parent` chain inside the window, else the period itself.
pub fn root_of(rows: &[PeriodRow], period_id: &str) -> Option<String> {
    let mut cur = period_id.to_string();
    for _ in 0..rows.len().saturating_add(1) {
        let row = rows.iter().find(|r| r.period_id == cur)?;
        if let Some(cid) = &row.conversation_id {
            return Some(cid.clone());
        }
        match &row.parent {
            Some(parent) => {
                if parent == &cur {
                    return Some(cur);
                }
                if let Some(p) = rows.iter().find(|r| &r.period_id == parent) {
                    cur = p.period_id.clone();
                } else {
                    return Some(parent.clone());
                }
            }
            None => return Some(cur),
        }
    }
    None
}

pub fn conversation_groups(rows: &[PeriodRow]) -> Vec<ConversationGroup> {
    let mut by_root: Vec<(String, Vec<&PeriodRow>, String)> = Vec::new();
    for row in rows {
        let Some(root) = root_of(rows, &row.period_id) else { continue };
        if let Some((_, periods, last)) = by_root.iter_mut().find(|(r, _, _)| r == &root) {
            periods.push(row);
            if row.last_ts > *last {
                last.clone_from(&row.last_ts);
            }
        } else {
            by_root.push((root, vec![row], row.last_ts.clone()));
        }
    }
    let mut groups: Vec<(ConversationGroup, String)> = by_root
        .into_iter()
        .map(|(root, mut periods, last_ts)| {
            periods.sort_by(|a, b| {
                a.first_ts
                    .cmp(&b.first_ts)
                    .then_with(|| a.period_id.cmp(&b.period_id))
            });
            let root_row = periods.iter().find(|p| p.period_id == root).copied();
            let label = root_row
                .map(|r| r.preview.trim())
                .filter(|s| !s.is_empty())
                .map(|s| s.chars().take(36).collect::<String>())
                .unwrap_or_else(|| root.chars().take(24).collect::<String>());
            (
                ConversationGroup {
                    root,
                    label,
                    periods: periods.iter().map(|p| p.period_id.clone()).collect(),
                },
                last_ts,
            )
        })
        .collect();
    groups.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.root.cmp(&b.0.root)));
    groups.into_iter().map(|(g, _)| g).collect()
}

pub fn sessions_node_content(doc: Option<&Value>) -> (String, Value) {
    let Some(doc) = doc else {
        return (
            "会话（取不到）".to_string(),
            json!({
                "branches": ["（/v1/sessions 取不到：网络或状态码失败）"],
                "conversation_ids": [""],
            }),
        );
    };
    let rows = parse_periods(doc);
    let groups = conversation_groups(&rows);
    let mut branches = vec!["＋ 新会话".to_string()];
    let mut ids = vec![String::new()];
    for g in &groups {
        branches.push(g.label.clone());
        ids.push(g.root.clone());
    }
    let label = if groups.is_empty() { "会话（0）".to_string() } else { "会话".to_string() };
    (label, json!({"branches": branches, "conversation_ids": ids}))
}

/// Validate a WebUI `resume_session {conversation_id, period_id}` selection
/// against real session rows. Both must be non-empty and the period must
/// belong to that conversation root.
pub fn validate_selection(rows: &[PeriodRow], conversation_id: &str, period_id: &str) -> Result<(), String> {
    if conversation_id.trim().is_empty() || period_id.trim().is_empty() {
        return Err("conversation_id and period_id must both be non-empty (or both empty for a new chat)".into());
    }
    let group = conversation_groups(rows)
        .into_iter()
        .find(|g| g.root == conversation_id)
        .ok_or_else(|| format!("unknown conversation_id `{conversation_id}`"))?;
    if !group.periods.iter().any(|p| p == period_id) {
        return Err(format!("period_id `{period_id}` does not belong to conversation `{conversation_id}`"));
    }
    Ok(())
}

pub fn periods_for_root(rows: &[PeriodRow], root: &str) -> Vec<String> {
    conversation_groups(rows)
        .into_iter()
        .find(|g| g.root == root)
        .map(|g| g.periods)
        .unwrap_or_default()
}

pub async fn fetch_sessions_doc(endpoint: &str, limit: Option<usize>) -> Option<Value> {
    let client = local_client();
    let url = match limit {
        Some(n) => format!("{endpoint}/v1/sessions?limit={n}"),
        None => format!("{endpoint}/v1/sessions"),
    };
    let resp = client.get(url).send().await.ok()?.error_for_status().ok()?;
    resp.json::<Value>().await.ok()
}

/// Read the persisted preference for `conversation_id` (None = new-conversation
/// draft). Any transport/contract failure is a named error, never a fake null.
pub async fn fetch_model_preference(endpoint: &str, root: Option<&str>) -> Result<Option<Value>, String> {
    let client = local_client();
    let mut req = client.get(format!("{endpoint}/v1/model-preference"));
    if let Some(r) = root {
        req = req.query(&[("conversation_id", r)]);
    }
    let resp = req.send().await.map_err(|e| format!("model_preference_unreachable: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("model_preference_read_failed: {e}"))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("model_preference_bad_json: {e}"))?;
    if !status.is_success() || v.get("ok").and_then(Value::as_bool) != Some(true) {
        return Err(format!("model_preference_http_{}: {}", status.as_u16(), v.get("error").and_then(Value::as_str).unwrap_or("bad_response")));
    }
    let expected = root.unwrap_or("");
    let got = v.get("conversation_id").and_then(Value::as_str).unwrap_or("");
    if got != expected {
        return Err(format!("model_preference_conversation_mismatch: expected `{expected}` got `{got}`"));
    }
    match v.get("preference") {
        None | Some(Value::Null) => Ok(None),
        Some(p) if p.is_object() => Ok(Some(p.clone())),
        Some(_) => Err("model_preference_bad_shape: preference must be object or null".into()),
    }
}

async fn fetch_period_events(endpoint: &str, period_id: &str) -> Result<Vec<Value>, String> {
    let client = local_client();
    let resp = client
        .get(format!("{endpoint}/v1/events"))
        .query(&[("id", period_id)])
        .send()
        .await
        .map_err(|e| format!("events_unreachable({period_id}): {e}"))?
        .error_for_status()
        .map_err(|e| format!("events_http({period_id}): {e}"))?;
    let v: Value = resp.json().await.map_err(|e| format!("events_bad_json({period_id}): {e}"))?;
    v.get("events")
        .and_then(Value::as_array)
        .cloned()
        .ok_or_else(|| format!("events_missing({period_id}): events array absent"))
}

/// Build a bounded conversation projection from real session events. Internal
/// `approval-resume:` inputs are not user-visible dialogue and are skipped.
pub async fn build_conversation(endpoint: &str, rows: &[PeriodRow], root: &str) -> Result<Value, String> {
    const MAX_ENTRIES: usize = 200;
    let mut entries: Vec<Value> = Vec::new();
    for period_id in periods_for_root(rows, root) {
        let events = fetch_period_events(endpoint, &period_id).await?;
        for ev in &events {
            let ty = ev.get("type").and_then(Value::as_str).unwrap_or("");
            let text = ev.get("data").and_then(|d| d.get("text")).and_then(Value::as_str).unwrap_or("");
            let role = match ty {
                "user/message" => {
                    if text.starts_with("approval-resume:") {
                        continue;
                    }
                    "driver"
                }
                "assistant/reply" => "helix",
                _ => continue,
            };
            if text.is_empty() {
                continue;
            }
            entries.push(json!({ "seq": entries.len() as u64 + 1, "role": role, "text": text }));
        }
    }
    let has_more = entries.len() > MAX_ENTRIES;
    if has_more {
        entries = entries.split_off(entries.len() - MAX_ENTRIES);
    }
    let as_of_seq = entries.last().and_then(|e| e.get("seq")).and_then(Value::as_u64).unwrap_or(0);
    Ok(json!({ "entries": entries, "as_of_seq": as_of_seq, "has_more": has_more }))
}

pub fn empty_conversation() -> Value {
    json!({ "entries": [], "as_of_seq": 0, "has_more": false })
}

fn upsert_node(tree: &mut Vec<Value>, id: &str, label: &str, node_type: &str, slot: &str, content: Value) {
    if let Some(node) = tree.iter_mut().find(|n| n.get("id").and_then(Value::as_str) == Some(id)) {
        if let Some(obj) = node.as_object_mut() {
            obj.insert("label".into(), json!(label));
            obj.insert("node_type".into(), json!(node_type));
            obj.insert("slot_binding".into(), json!(slot));
            obj.insert("content".into(), content);
        }
    } else {
        tree.push(json!({
            "id": id,
            "node_type": node_type,
            "label": label,
            "content": content,
            "slot_binding": slot,
            "focused": false,
        }));
    }
}

/// Patch the live snapshot with fresh sessions, selected anchor/root, real
/// preference and transcript. `preference = None` means "GET failed; leave any
/// previously known value untouched" rather than fabricating default.
#[allow(clippy::too_many_arguments)]
pub fn apply_snapshot(
    base: &SemanticSnapshot,
    sessions_doc: Option<&Value>,
    root: Option<&str>,
    anchor: Option<&str>,
    preference: Option<Option<Value>>,
    conversation: Option<Value>,
    active_model: Option<Value>,
) -> SemanticSnapshot {
    let Ok(mut wire) = serde_json::to_value(base) else {
        return base.clone();
    };
    let Some(obj) = wire.as_object_mut() else { return base.clone() };
    let tree = obj.entry("semantic_tree").or_insert_with(|| json!([]));
    let Some(tree) = tree.as_array_mut() else { return base.clone() };

    let (sessions_label, sessions_content) = sessions_node_content(sessions_doc);
    upsert_node(tree, "sessions", &sessions_label, "StateTree", "sidebar", sessions_content);

    let mut status_content = tree
        .iter()
        .find(|n| n.get("id").and_then(Value::as_str) == Some("status"))
        .and_then(|n| n.get("content"))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    status_content.insert("conversation_root".into(), json!(root));
    status_content.insert("period_anchor".into(), json!(anchor));
    if let Some(pref) = preference {
        status_content.insert("model_preference".into(), pref.unwrap_or(Value::Null));
    }
    if let Some(active) = active_model {
        status_content.insert("active_model".into(), active);
    }
    upsert_node(tree, "status", "状态", "TextPanel", "sidebar", Value::Object(status_content));

    if let Some(conv) = conversation {
        obj.insert("conversation".into(), conv);
    }
    serde_json::from_value::<SemanticSnapshot>(wire).unwrap_or_else(|_| base.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, parent: Option<&str>, root: Option<&str>, preview: &str) -> PeriodRow {
        PeriodRow {
            period_id: id.into(),
            parent: parent.map(str::to_string),
            conversation_id: root.map(str::to_string),
            preview: preview.into(),
            first_ts: format!("2026-12-31T00:00:{id}"),
            last_ts: format!("2026-12-31T00:00:{id}"),
        }
    }

    #[test]
    fn groups_by_conversation_root_and_keeps_period_order() {
        let rows = vec![
            row("run-c", Some("run-b"), Some("run-a"), ""),
            row("run-a", None, Some("run-a"), "first question"),
            row("run-d", None, Some("run-d"), "second chat"),
            row("run-b", Some("run-a"), Some("run-a"), ""),
        ];
        let groups = conversation_groups(&rows);
        assert_eq!(groups.len(), 2);
        let ga = groups.iter().find(|g| g.root == "run-a").expect("run-a group");
        assert_eq!(ga.label, "first question");
        assert_eq!(ga.periods, vec!["run-a", "run-b", "run-c"]);
        let gd = groups.iter().find(|g| g.root == "run-d").expect("run-d group");
        assert_eq!(gd.periods, vec!["run-d"]);
        let (_, content) = sessions_node_content(Some(&json!({"periods": []})));
        let rows = parse_periods(&json!({"periods": []}));
        assert_eq!(rows.len(), 0);
        assert_eq!(conversation_groups(&rows).len(), 0);
        let _ = content;
    }

    #[test]
    fn selection_requires_period_to_belong_to_root() {
        let rows = vec![
            row("run-a", None, Some("run-a"), "a"),
            row("run-b", Some("run-a"), Some("run-a"), ""),
            row("run-c", None, Some("run-c"), "c"),
        ];
        assert!(validate_selection(&rows, "run-a", "run-b").is_ok());
        assert!(validate_selection(&rows, "run-a", "run-c").is_err());
        assert!(validate_selection(&rows, "run-z", "run-b").is_err());
        assert!(validate_selection(&rows, "run-a", "").is_err());
        assert!(validate_selection(&rows, "", "").is_err());
    }

    #[test]
    fn sessions_unavailable_is_named_and_not_zero() {
        let (label, content) = sessions_node_content(None);
        assert_eq!(label, "会话（取不到）");
        assert_eq!(content["branches"][0], "（/v1/sessions 取不到：网络或状态码失败）");
        assert_eq!(conversation_groups(&[]).len(), 0);
    }

    #[test]
    fn snapshot_patch_sets_root_anchor_pref_without_fabricating_on_error() {
        let base: SemanticSnapshot = serde_json::from_value(json!({
            "epoch_time": 1, "status": "ready", "metrics": {"degraded": 0}, "semantic_tree": []
        }))
        .unwrap();
        let pref = Some(Some(json!({"mode":"manual","supplier_id":"local","model_id":"m","updated_at":"t"})));
        let doc = json!({"periods": [
            {"period_id":"run-a","first_ts":"2026-12-31T00:00:01","last_ts":"2026-12-31T00:00:01","preview":"hello","parent":null,"conversation_id":"run-a"}
        ]});
        let snap = apply_snapshot(&base, Some(&doc), Some("run-a"), Some("run-a"), pref, Some(empty_conversation()), None);
        let status = snap.semantic_tree().iter().find(|n| n.id() == "status").unwrap();
        assert_eq!(status.content()["conversation_root"], "run-a");
        assert_eq!(status.content()["period_anchor"], "run-a");
        assert_eq!(status.content()["model_preference"]["mode"], "manual");
        let sessions = snap.semantic_tree().iter().find(|n| n.id() == "sessions").unwrap();
        assert_eq!(sessions.content()["conversation_ids"][1], "run-a");
        assert_eq!(sessions.content()["branches"][1], "hello");
        assert!(snap.conversation().is_some());

        // GET failed (`preference = None`) must not overwrite a previous real value with null.
        let snap2 = apply_snapshot(&snap, Some(&doc), Some("run-a"), Some("run-a"), None, None, None);
        let status2 = snap2.semantic_tree().iter().find(|n| n.id() == "status").unwrap();
        assert_eq!(status2.content()["model_preference"]["mode"], "manual");
    }
}
