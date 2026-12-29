//! **period_id 唯一锚点回归**（2026-12-30 · ADR-0057 消费面）。
//!
//! 直接 chat 续聊与会话列表恢复都只认 `period_id`；`job_id`/`replay_job_id` 是摘要/兼容字段，
//! 不得成为锚点；缺 `period_id` 必须具名失败，不静默回退摘要。本地标准库 TCP 假上游，零外网。

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use cellrix_protocol::{ActionRequest, ActionResponse, AgentEvent};
use cellrix_transport::{CapTransport, StdioTransport};

type Handler = dyn Fn(&str, &str) -> (&'static str, &'static str, String) + Send + Sync;

/// 极简本地 HTTP 假上游；同时按顺序记录 `(path, body)`。
fn serve(
    handler: Arc<Handler>,
) -> (String, Arc<Mutex<Vec<(String, String)>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    let recorded = Arc::new(Mutex::new(Vec::new()));
    let rec = Arc::clone(&recorded);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            let mut reader = BufReader::new(s.try_clone().expect("clone"));
            let mut request_line = String::new();
            if reader.read_line(&mut request_line).is_err() {
                continue;
            }
            let mut content_length = 0usize;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    content_length = v.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0u8; content_length];
            if content_length > 0 {
                let _ = reader.read_exact(&mut body);
            }
            let body = String::from_utf8_lossy(&body).to_string();
            let path = request_line.split_whitespace().nth(1).unwrap_or("/").to_string();
            rec.lock().expect("record").push((path.clone(), body.clone()));
            let (status, ctype, payload) = handler(&path, &body);
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                payload.len()
            );
            let _ = s.write_all(resp.as_bytes());
            let _ = s.flush();
        }
    });
    (format!("http://{addr}"), recorded)
}

fn sse(final_frame: &serde_json::Value) -> String {
    format!("data: {{\"delta\":\"ok\"}}\n\ndata: {final_frame}\n\n")
}

fn snapshot_ok() -> (&'static str, &'static str, String) {
    (
        "200 OK",
        "application/json",
        r#"{"projection":{"semantic_tree":[],"metrics":{"degraded":0}}}"#.to_string(),
    )
}

fn chat_requests(recorded: &Arc<Mutex<Vec<(String, String)>>>) -> Vec<serde_json::Value> {
    recorded
        .lock()
        .expect("record")
        .iter()
        .filter(|(p, _)| p == "/v1/chat")
        .map(|(_, b)| serde_json::from_str(b).expect("chat body json"))
        .collect()
}

async fn spawn_live_agent(endpoint: &str) -> (StdioTransport, impl futures_util::Stream<Item = Result<AgentEvent, cellrix_transport::TransportError>> + Unpin) {
    let bin = env!("CARGO_BIN_EXE_live-agent");
    let mut t = StdioTransport::new(bin, &["--mode".into(), "stdio".into(), endpoint.to_string()])
        .await
        .expect("spawn live-agent");
    let (_manifest, events) = t.connect().await.expect("connect");
    (t, events)
}

async fn send_message(t: &mut StdioTransport, message: &str) -> ActionResponse {
    t.send_action(ActionRequest {
        action_id: "send_message".into(),
        parameters: serde_json::json!({ "message": message }),
        view_hash: None,
    })
    .await
    .expect("response")
}

async fn send_resume(t: &mut StdioTransport, index: u64) -> ActionResponse {
    t.send_action(ActionRequest {
        action_id: "resume_session".into(),
        parameters: serde_json::json!({ "index": index }),
        view_hash: None,
    })
    .await
    .expect("response")
}

/// 直接 chat：legacy 与 Foundation 两种响应语义下一轮都只回传 `period_id`。
#[tokio::test]
async fn direct_chat_anchors_next_turn_on_period_id_for_both_runtimes() {
    for (label, job_id, period_id, replay_job_id) in [
        (
            "legacy",
            "run-digest-legacy",
            "run-digest-legacy-p0001",
            serde_json::Value::Null,
        ),
        (
            "foundation",
            "run-digest-foundation-p0002",
            "run-digest-foundation-p0002",
            serde_json::json!("run-digest-foundation"),
        ),
    ] {
        let turn = Arc::new(AtomicUsize::new(0));
        let t_counter = Arc::clone(&turn);
        let first_period = period_id.to_string();
        let first_job = job_id.to_string();
        let first_replay = replay_job_id.clone();
        let (url, recorded) = serve(Arc::new(move |path: &str, _body: &str| match path {
            "/v1/agent/snapshot" => snapshot_ok(),
            "/v1/sessions" => ("200 OK", "application/json", r#"{"periods":[]}"#.to_string()),
            "/v1/chat" => {
                let n = t_counter.fetch_add(1, Ordering::SeqCst);
                if n == 0 {
                    let mut f = serde_json::json!({
                        "reply": "第一轮",
                        "job_id": first_job,
                        "period_id": first_period,
                    });
                    if !first_replay.is_null() {
                        f["replay_job_id"] = first_replay.clone();
                    }
                    ("200 OK", "text/event-stream", sse(&f))
                } else {
                    let f = serde_json::json!({
                        "reply": "第二轮",
                        "job_id": "whatever-job",
                        "period_id": format!("{first_period}-next"),
                    });
                    ("200 OK", "text/event-stream", sse(&f))
                }
            }
            _ => ("404 Not Found", "text/plain", "no".to_string()),
        }));
        let (mut t, _events) = spawn_live_agent(&url).await;
        let r1 = send_message(&mut t, "第一句").await;
        assert!(matches!(r1, ActionResponse::Success { .. }), "{label} 第一轮应成功：{r1:?}");
        let r2 = send_message(&mut t, "第二句").await;
        assert!(matches!(r2, ActionResponse::Success { .. }), "{label} 第二轮应成功：{r2:?}");
        let chats = chat_requests(&recorded);
        assert!(chats.len() >= 2, "{label} 应记录至少两轮 /v1/chat：{chats:?}");
        assert!(chats[0].get("job_id").is_none(), "{label} 首轮不应带锚点：{:?}", chats[0]);
        assert_eq!(
            chats[1].get("job_id").and_then(|v| v.as_str()),
            Some(period_id),
            "{label} 下一轮 job_id 入参必须等于 period_id（不是 job_id 摘要/并非 replay_job_id）：{:?}",
            chats[1]
        );
    }
}

/// 两条 `/v1/sessions` 共享同一 `job_id` 摘要、`period_id` 不同：恢复选中目标后按该 period 续聊；
/// 重复输入两次都不把摘要当句柄，也不触发 `parent_ambiguous`。
#[tokio::test]
async fn resume_uses_selected_period_id_when_two_periods_share_a_job_digest() {
    let chat_n = Arc::new(AtomicUsize::new(0));
    let c = Arc::clone(&chat_n);
    let (url, recorded) = serve(Arc::new(move |path: &str, body: &str| match path {
        "/v1/agent/snapshot" => snapshot_ok(),
        "/v1/sessions" => (
            "200 OK",
            "application/json",
            r#"{"periods":[{"period_id":"run-shared-digest-pA","preview":"第一段","job_id":"run-shared-digest"},{"period_id":"run-shared-digest-pB","preview":"第二段","job_id":"run-shared-digest"}]}"#.to_string(),
        ),
        "/v1/chat" => {
            let req: serde_json::Value = serde_json::from_str(body).unwrap_or(serde_json::Value::Null);
            let job = req.get("job_id").and_then(|v| v.as_str()).unwrap_or("");
            if job == "run-shared-digest" {
                return ("409 Conflict", "application/json", r#"{"error":"parent_ambiguous"}"#.to_string());
            }
            let n = c.fetch_add(1, Ordering::SeqCst);
            let next = format!("run-shared-digest-pB-turn{}", n + 2);
            let f = serde_json::json!({
                "reply": format!("续聊 {}", n + 1),
                "job_id": next,
                "period_id": next,
            });
            ("200 OK", "text/event-stream", sse(&f))
        }
        _ => ("404 Not Found", "text/plain", "no".to_string()),
    }));
    let (mut t, _events) = spawn_live_agent(&url).await;
    let resumed = send_resume(&mut t, 1).await;
    match &resumed {
        ActionResponse::Success { message } => {
            assert!(message.contains("run-shared-digest-pB"), "恢复应锚定所选 period：{resumed:?}");
        }
        other => panic!("恢复应成功：{other:?}"),
    }
    for _ in 0..2 {
        let r = send_message(&mut t, "同一输入").await;
        assert!(matches!(r, ActionResponse::Success { .. }), "续聊不得因摘要重复失败：{r:?}");
    }
    let chats = chat_requests(&recorded);
    assert_eq!(chats.len(), 2, "两次同输入续聊：{chats:?}");
    assert_eq!(
        chats[0].get("job_id").and_then(|v| v.as_str()),
        Some("run-shared-digest-pB"),
        "恢复后首轮必须传所选条目的 period_id，不能是共享摘要：{:?}",
        chats[0]
    );
    assert_eq!(
        chats[1].get("job_id").and_then(|v| v.as_str()),
        Some("run-shared-digest-pB-turn2"),
        "重复输入后锚点应更新到上一轮响应的 period_id，而不是摘要：{:?}",
        chats[1]
    );
    assert!(
        chats.iter().all(|c| c.get("job_id").and_then(|v| v.as_str()) != Some("run-shared-digest")),
        "任何一轮都不得把共享 job_id 摘要当恢复句柄：{chats:?}"
    );
}

/// `/v1/sessions` 条目缺 `period_id`：恢复必须具名失败，不静默退回 `job_id`。
#[tokio::test]
async fn resume_without_period_id_is_named_failure_not_digest_fallback() {
    let (url, recorded) = serve(Arc::new(|path: &str, _body: &str| match path {
        "/v1/agent/snapshot" => snapshot_ok(),
        "/v1/sessions" => (
            "200 OK",
            "application/json",
            r#"{"periods":[{"preview":"无锚点条目","job_id":"run-digest-only"}]}"#.to_string(),
        ),
        _ => ("404 Not Found", "text/plain", "no".to_string()),
    }));
    let (mut t, _events) = spawn_live_agent(&url).await;
    let reply = send_resume(&mut t, 0).await;
    match reply {
        ActionResponse::Failure { error, .. } => {
            assert!(error.contains("period_id"), "失败必须点名 period_id：{error}");
            assert!(error.contains("不回退"), "失败必须说明没有回退摘要：{error}");
        }
        other => panic!("缺 period_id 的恢复必须失败：{other:?}"),
    }
    assert!(chat_requests(&recorded).is_empty(), "恢复失败不应发起 /v1/chat");
}

/// 直接 chat 响应缺 `period_id`（即使带 `job_id`/`replay_job_id`）：具名失败、清空锚点，绝不回退摘要。
#[tokio::test]
async fn direct_chat_without_period_id_is_named_failure_and_never_uses_digest_anchor() {
    let (url, recorded) = serve(Arc::new(|path: &str, _body: &str| match path {
        "/v1/agent/snapshot" => snapshot_ok(),
        "/v1/sessions" => ("200 OK", "application/json", r#"{"periods":[]}"#.to_string()),
        "/v1/chat" => (
            "200 OK",
            "text/event-stream",
            sse(&serde_json::json!({
                "reply": "hi",
                "job_id": "run-digest-missing-period",
                "replay_job_id": "run-digest-missing-period",
            })),
        ),
        _ => ("404 Not Found", "text/plain", "no".to_string()),
    }));
    let (mut t, _events) = spawn_live_agent(&url).await;
    let first = send_message(&mut t, "第一句").await;
    match first {
        ActionResponse::Failure { error, .. } => {
            assert!(error.contains("period_id"), "失败必须点名 period_id：{error}");
            assert!(error.contains("不回退"), "失败必须说明没有回退摘要：{error}");
        }
        other => panic!("缺 period_id 的直接 chat 必须失败：{other:?}"),
    }
    let second = send_message(&mut t, "第二句").await;
    assert!(matches!(second, ActionResponse::Failure { .. }), "缺 period_id 再次请求仍失败：{second:?}");
    let chats = chat_requests(&recorded);
    assert_eq!(chats.len(), 2, "两轮 chat：{chats:?}");
    assert!(
        chats.iter().all(|c| c.get("job_id").is_none()),
        "失败后不得把 job_id/replay_job_id 摘要设成锚点：{chats:?}"
    );
}