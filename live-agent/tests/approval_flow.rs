//! Critical approval 428 pending / 显式 resume 判据（真实 live-agent 进程 + 本地 HTTP 假上游，零外网）。
//!
//! 约束：不自动续接、不自动重试、坏 JSON/缺字段/额外字段不伪造 pending、resume 只 POST 一次且 body 仅 request_id。

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use cellrix_protocol::{ActionRequest, ActionResponse, AgentEvent};
use cellrix_transport::{CapTransport, StdioTransport};

type Reply = (u16, &'static str, String);

struct StubState {
    recorded: Vec<(String, String)>,
    chat: VecDeque<Reply>,
    resume: VecDeque<Reply>,
    snapshot: Option<String>,
}

struct Stub {
    endpoint: String,
    state: Arc<Mutex<StubState>>,
}

impl Stub {
    fn start(snapshot: Option<serde_json::Value>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let state = Arc::new(Mutex::new(StubState {
            recorded: Vec::new(),
            chat: VecDeque::new(),
            resume: VecDeque::new(),
            snapshot: snapshot.map(|v| v.to_string()),
        }));
        let st = Arc::clone(&state);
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
                let reply = {
                    let mut g = st.lock().expect("lock stub");
                    g.recorded.push((path.clone(), body));
                    match path.as_str() {
                        "/v1/agent/snapshot" => {
                            let snap = g.snapshot.clone().unwrap_or_else(|| {
                                r#"{"projection":{"semantic_tree":[],"metrics":{"degraded":0}}}"#.to_string()
                            });
                            (200u16, "application/json", snap)
                        }
                        "/v1/sessions" => (200, "application/json", r#"{"periods":[]}"#.to_string()),
                        "/v1/chat" => g.chat.pop_front().unwrap_or_else(|| {
                            (500, "application/json", r#"{"error":"no queued chat reply"}"#.to_string())
                        }),
                        "/v1/approvals/resume" => g.resume.pop_front().unwrap_or_else(|| {
                            (500, "application/json", r#"{"error":"no queued resume reply"}"#.to_string())
                        }),
                        _ => (404, "application/json", r#"{"error":"not found"}"#.to_string()),
                    }
                };
                let (status, ctype, payload) = reply;
                let resp = format!(
                    "HTTP/1.1 {status} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    if status == 200 { "OK" } else { "ERR" },
                    ctype,
                    payload.len(),
                    payload
                );
                let _ = s.write_all(resp.as_bytes());
                let _ = s.flush();
            }
        });
        Self { endpoint: format!("http://{addr}"), state }
    }

    fn push_chat(&self, reply: Reply) {
        self.state.lock().expect("lock").chat.push_back(reply);
    }

    fn push_resume(&self, reply: Reply) {
        self.state.lock().expect("lock").resume.push_back(reply);
    }

    fn recorded(&self, path: &str) -> Vec<String> {
        self.state
            .lock()
            .expect("lock")
            .recorded
            .iter()
            .filter(|(p, _)| p == path)
            .map(|(_, b)| b.clone())
            .collect()
    }
}

fn json_reply(status: u16, v: serde_json::Value) -> Reply {
    (status, "application/json", v.to_string())
}

fn pending_json(request_id: &str) -> serde_json::Value {
    let approval = serde_json::json!({
        "request_id": request_id,
        "tool": "shell.exec",
        "expires_at_ms": 1_790_000_000_000u64,
        "action_fingerprint": "sha256:abc123",
        "critical_reason": "manifest_critical",
        "operator_hint": "/abs/bin/tentacle-operator --security-state-dir '/tmp/state dir'",
    });
    serde_json::json!({
        "runtime": "foundation",
        "status": "approval_pending",
        "done": false,
        "success": false,
        "pending": true,
        "error": "approval_pending",
        "reason": "approval_pending",
        "approval": approval,
        "request_id": request_id,
        "tool": "shell.exec",
        "expires_at_ms": 1_790_000_000_000u64,
        "action_fingerprint": "sha256:abc123",
        "critical_reason": "manifest_critical",
        "operator_hint": "/abs/bin/tentacle-operator --security-state-dir '/tmp/state dir'",
        "resume": {
            "method": "POST",
            "path": "/v1/approvals/resume",
            "body": { "request_id": request_id }
        }
    })
}

fn resume_error_json(
    status: &str,
    detail: &str,
    executed: bool,
    pending: bool,
) -> serde_json::Value {
    serde_json::json!({
        "runtime": "foundation",
        "done": true,
        "success": false,
        "resumed": true,
        "executed": executed,
        "pending": pending,
        "ok": false,
        "status": status,
        "error": status,
        "detail": detail,
        "request_id": "req_approval_1",
        "tool": "shell.exec",
    })
}

async fn spawn_live_agent(endpoint: &str) -> (
    StdioTransport,
    impl futures_util::Stream<Item = Result<AgentEvent, cellrix_transport::TransportError>> + Unpin,
    cellrix_protocol::CapabilityManifest,
) {
    let bin = env!("CARGO_BIN_EXE_live-agent");
    let mut t = StdioTransport::new(bin, &["--mode".into(), "stdio".into(), endpoint.to_string()])
        .await
        .expect("spawn live-agent");
    let (manifest, events) = t.connect().await.expect("connect");
    (t, events, manifest)
}

async fn send_action(t: &mut StdioTransport, action_id: &str, parameters: serde_json::Value) -> ActionResponse {
    t.send_action(ActionRequest { action_id: action_id.into(), parameters, view_hash: None })
        .await
        .expect("response")
}

#[tokio::test]
async fn chat_428_is_structured_pending_and_resume_is_one_explicit_post() {
    let stub = Stub::start(None);
    let pending = pending_json("req_approval_1");
    stub.push_chat(json_reply(428, pending));
    stub.push_resume(json_reply(
        200,
        serde_json::json!({
            "runtime": "foundation",
            "status": "tool_completed",
            "done": true,
            "success": true,
            "ok": true,
            "resumed": true,
            "executed": true,
            "pending": false,
            "request_id": "req_approval_1",
            "tool": "shell.exec",
            "period_id": "run-p0002",
            "journal_path": "/tmp/resume.jsonl",
            "result": { "ok": true, "data": "done", "error": "", "duration_ms": 3 },
        }),
    ));
    let (mut t, _events, manifest) = spawn_live_agent(&stub.endpoint).await;
    let resume = manifest
        .actions
        .iter()
        .find(|a| a.id == "resume_approval")
        .expect("manifest 必须声明 resume_approval");
    let keys: Vec<&str> = resume.parameters.as_object().expect("schema object").keys().map(|k| k.as_str()).collect();
    assert_eq!(keys, vec!["request_id"], "resume_approval 参数只允许 request_id");
    assert!(!manifest.actions.iter().any(|a| ["approve", "deny", "freeze"].contains(&a.id.as_str())));

    let reply = send_action(&mut t, "send_message", serde_json::json!({ "message": "run critical tool" })).await;
    let pending_view = match reply {
        ActionResponse::ApprovalPending { pending } => pending,
        other => panic!("428 必须是结构化 ApprovalPending，不能是通用 Failure：{other:?}"),
    };
    assert_eq!(pending_view.request_id, "req_approval_1");
    assert_eq!(pending_view.tool, "shell.exec");
    assert_eq!(pending_view.expires_at_ms, 1_790_000_000_000u64);
    assert_eq!(pending_view.action_fingerprint, "sha256:abc123");
    assert_eq!(pending_view.critical_reason, "manifest_critical");
    assert_eq!(pending_view.operator_hint, "/abs/bin/tentacle-operator --security-state-dir '/tmp/state dir'");
    assert!(!format!("{pending_view:?}").contains("apv_"));

    // 用户动作之前绝不出现第二次请求/自动续接。
    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    assert_eq!(stub.recorded("/v1/chat").len(), 1);
    assert_eq!(stub.recorded("/v1/approvals/resume").len(), 0);

    let resumed = send_action(
        &mut t,
        "resume_approval",
        serde_json::json!({ "request_id": "req_approval_1" }),
    )
    .await;
    match resumed {
        ActionResponse::ApprovalResume { outcome } => {
            assert_eq!(outcome.http_status, 200);
            assert_eq!(outcome.status, "tool_completed");
            assert!(outcome.success);
            assert!(outcome.resumed);
            assert!(outcome.executed);
            assert!(!outcome.pending);
            assert_eq!(outcome.period_id.as_deref(), Some("run-p0002"));
            let result = outcome.result.expect("result");
            assert!(result.ok);
            assert_eq!(result.data, serde_json::json!("done"));
            assert_eq!(result.duration_ms, 3);
        }
        other => panic!("resume 200 必须返回结构化结果：{other:?}"),
    }
    let resumes = stub.recorded("/v1/approvals/resume");
    assert_eq!(resumes.len(), 1, "一次用户动作只能 POST 一次 resume");
    let body: serde_json::Value = serde_json::from_str(&resumes[0]).expect("resume body json");
    assert_eq!(body, serde_json::json!({ "request_id": "req_approval_1" }));
    assert_eq!(body.as_object().map(|o| o.len()), Some(1), "resume body 只允许 request_id");
    assert_eq!(stub.recorded("/v1/chat").len(), 1, "resume 不得再调用 chat");
}

#[tokio::test]
async fn resume_preserves_named_outcomes_including_journal_failure() {
    let stub = Stub::start(None);
    stub.push_resume(json_reply(
        200,
        serde_json::json!({
            "runtime": "foundation", "status": "tool_failed", "done": true,
            "success": false, "ok": false, "resumed": true, "executed": true, "pending": false,
            "request_id": "req_approval_1", "tool": "shell.exec", "period_id": "run-p0002",
            "journal_path": "/tmp/resume.jsonl",
            "result": { "ok": false, "data": "", "error": "boom", "duration_ms": 4 }
        }),
    ));
    stub.push_resume(json_reply(428, pending_json("req_approval_1")));
    stub.push_resume(json_reply(
        403,
        resume_error_json("tentacle_approval_denied", "approval_denied_by_operator", false, false),
    ));
    stub.push_resume(json_reply(
        403,
        resume_error_json("tentacle_execution_frozen", "execution_frozen", false, false),
    ));
    stub.push_resume(json_reply(
        404,
        resume_error_json("approval_continuation_unknown", "unknown", false, false),
    ));
    stub.push_resume(json_reply(
        409,
        resume_error_json("approval_continuation_consumed", "consumed", false, false),
    ));
    stub.push_resume(json_reply(
        409,
        resume_error_json("approval_resume_in_progress", "in_progress", false, false),
    ));
    stub.push_resume(json_reply(
        500,
        serde_json::json!({
            "runtime": "foundation", "status": "approval_resume_journal_failed", "done": true,
            "success": false, "ok": false, "resumed": true, "executed": true, "pending": false,
            "request_id": "req_approval_1", "tool": "shell.exec", "period_id": "run-p0002",
            "journal_path": "/tmp/resume.jsonl", "journal_error": "journal write failed: EACCES",
            "error": "approval_resume_journal_failed",
            "result": { "ok": true, "data": "done", "error": "", "duration_ms": 5 }
        }),
    ));
    stub.push_resume(json_reply(
        500,
        serde_json::json!({
            "runtime": "foundation", "status": "approval_resume_journal_failed", "done": true,
            "success": false, "ok": false, "resumed": true, "executed": false, "pending": false,
            "request_id": "req_approval_1", "tool": "shell.exec",
            "detail": "begin journal failed", "error": "approval_resume_journal_failed"
        }),
    ));
    stub.push_resume(json_reply(
        503,
        resume_error_json("tentacle_approval_unavailable", "approval channel unavailable", false, false),
    ));
    stub.push_resume(json_reply(
        502,
        resume_error_json("tentacle_approval_protocol_error", "protocol error", false, false),
    ));
    stub.push_resume(json_reply(
        400,
        serde_json::json!({
            "runtime": "foundation", "done": false,
            "success": false, "resumed": false, "executed": false,
            "error": "bad_request", "detail": "approval resume accepts only request_id; tool, params and handle are retained in memory"
        }),
    ));
    let (mut t, _events, _manifest) = spawn_live_agent(&stub.endpoint).await;

    let cases: Vec<(u16, &str, bool, bool, bool)> = vec![
        (200, "tool_failed", false, true, false),
        (428, "approval_pending", false, false, true),
        (403, "tentacle_approval_denied", false, false, false),
        (403, "tentacle_execution_frozen", false, false, false),
        (404, "approval_continuation_unknown", false, false, false),
        (409, "approval_continuation_consumed", false, false, false),
        (409, "approval_resume_in_progress", false, false, false),
        (500, "approval_resume_journal_failed", false, true, false),
        (500, "approval_resume_journal_failed", false, false, false),
        (503, "tentacle_approval_unavailable", false, false, false),
        (502, "tentacle_approval_protocol_error", false, false, false),
        (400, "bad_request", false, false, false),
    ];
    let bad_count = cases.len();
    let mut outcomes = Vec::new();
    for _ in 0..bad_count {
        let reply = send_action(
            &mut t,
            "resume_approval",
            serde_json::json!({ "request_id": "req_approval_1" }),
        )
        .await;
        match reply {
            ActionResponse::ApprovalResume { outcome } => outcomes.push(outcome),
            other => panic!("每个 resume 必须返回结构化 outcome，不能是通用 Failure：{other:?}"),
        }
    }
    for (i, (status, name, success, executed, pending)) in cases.into_iter().enumerate() {
        let o = &outcomes[i];
        assert_eq!(o.http_status, status, "case {i} {name}");
        assert_eq!(o.status, name, "case {i}");
        assert_eq!(o.success, success, "case {i} {name}");
        assert_eq!(o.executed, executed, "case {i} {name}");
        assert_eq!(o.pending, pending, "case {i} {name}");
        assert!(!o.success || status == 200, "非 2xx 不能是成功：{}", o.status);
    }
    let tool_failed = &outcomes[0];
    assert_eq!(tool_failed.result.as_ref().map(|r| r.ok), Some(false));
    assert_eq!(tool_failed.result.as_ref().map(|r| r.error.as_str()), Some("boom"));
    let still_pending = &outcomes[1];
    assert!(still_pending.pending_approval.is_some());
    assert_eq!(still_pending.pending_approval.as_ref().map(|p| p.request_id.as_str()), Some("req_approval_1"));
    let journal = &outcomes[7];
    assert_eq!(journal.journal_error.as_deref(), Some("journal write failed: EACCES"));
    assert_eq!(journal.result.as_ref().map(|r| r.data.clone()), Some(serde_json::json!("done")));
    assert_eq!(journal.period_id.as_deref(), Some("run-p0002"));
    assert!(outcomes[8].journal_error.is_none());
    assert!(outcomes[8].result.is_none());

    assert_eq!(stub.recorded("/v1/chat").len(), 0, "resume 不得调用 /v1/chat");
    let resumes = stub.recorded("/v1/approvals/resume");
    assert_eq!(resumes.len(), bad_count);
    for body in resumes {
        assert_eq!(body, r#"{"request_id":"req_approval_1"}"#);
    }
}

#[tokio::test]
async fn malformed_pending_and_extra_fields_fail_named_without_fake_pending() {
    let stub = Stub::start(None);
    let canonical = pending_json("req_approval_1");
    let mut bad_cases: Vec<String> = Vec::new();
    bad_cases.push("{not-json".to_string());
    // 顶层额外字段（含 handle）不得误判 pending。
    let mut extra_top = canonical.clone();
    extra_top.as_object_mut().unwrap().insert("handle".into(), serde_json::json!("apv_secret"));
    bad_cases.push(extra_top.to_string());
    // approval 内额外 handle 字段。
    let mut extra_nested = canonical.clone();
    extra_nested["approval"].as_object_mut().unwrap().insert("handle".into(), serde_json::json!("apv_secret"));
    bad_cases.push(extra_nested.to_string());
    // 缺字段。
    let mut missing = canonical.clone();
    missing["approval"].as_object_mut().unwrap().remove("operator_hint");
    bad_cases.push(missing.to_string());
    // 顶层与 approval 不一致。
    let mut mismatch = canonical.clone();
    mismatch["approval"]["operator_hint"] = serde_json::json!("different");
    bad_cases.push(mismatch.to_string());
    // resume 路径不对。
    let mut wrong_path = canonical.clone();
    wrong_path["resume"]["path"] = serde_json::json!("/v1/chat");
    bad_cases.push(wrong_path.to_string());
    // resume body 额外字段。
    let mut extra_body = canonical.clone();
    extra_body["resume"]["body"].as_object_mut().unwrap().insert("handle".into(), serde_json::json!("apv_secret"));
    bad_cases.push(extra_body.to_string());
    let bad_count = bad_cases.len();
    for body in bad_cases {
        stub.push_chat((428, "application/json", body));
    }
    stub.push_chat(json_reply(428, canonical.clone()));
    let (mut t, _events, _manifest) = spawn_live_agent(&stub.endpoint).await;

    for i in 0..bad_count {
        let reply = send_action(&mut t, "send_message", serde_json::json!({ "message": format!("bad {i}") })).await;
        match reply {
            ActionResponse::Failure { error, recoverable } => {
                assert!(
                    error.contains("approval_pending_malformed"),
                    "坏 428 必须具名审批解析失败，而不是通用 anaphase 失败：{error}"
                );
                assert!(!recoverable || !error.is_empty());
            }
            other => panic!("坏 428[{i}] 不能伪造 pending 或成功：{other:?}"),
        }
    }
    let ok = send_action(&mut t, "send_message", serde_json::json!({ "message": "good" })).await;
    assert!(matches!(ok, ActionResponse::ApprovalPending { .. }), "坏响应后进程仍可正常处理合法 428");
    assert_eq!(stub.recorded("/v1/chat").len(), bad_count + 1);
    assert_eq!(stub.recorded("/v1/approvals/resume").len(), 0);

    // resume 参数只允许 request_id，额外字段在 live-agent 侧拒绝且不发 HTTP。
    let bad_params = send_action(
        &mut t,
        "resume_approval",
        serde_json::json!({ "request_id": "req_approval_1", "extra": "x" }),
    )
    .await;
    match bad_params {
        ActionResponse::Failure { error, .. } => assert!(error.starts_with("bad_request:"), "{error}"),
        other => panic!("多余参数必须拒绝：{other:?}"),
    }
    assert_eq!(stub.recorded("/v1/approvals/resume").len(), 0);

    // 坏 resume JSON / 额外字段 / 不一致 status 均具名失败，不伪造成功。
    stub.push_resume((200, "application/json", "{oops".to_string()));
    let mut extra_resume = serde_json::json!({
        "runtime": "foundation", "status": "tool_completed", "done": true,
        "success": true, "ok": true, "resumed": true, "executed": true, "pending": false,
        "request_id": "req_approval_1", "tool": "shell.exec",
        "result": { "ok": true, "data": "done", "error": "", "duration_ms": 1 }
    });
    extra_resume.as_object_mut().unwrap().insert("handle".into(), serde_json::json!("apv_secret"));
    stub.push_resume(json_reply(200, extra_resume));
    stub.push_resume(json_reply(
        200,
        serde_json::json!({
            "runtime": "foundation", "status": "tool_completed", "done": true,
            "success": false, "ok": false, "resumed": true, "executed": true, "pending": false,
            "request_id": "req_approval_1", "tool": "shell.exec",
            "result": { "ok": true, "data": "done", "error": "", "duration_ms": 1 }
        }),
    ));
    for _ in 0..3 {
        let reply = send_action(
            &mut t,
            "resume_approval",
            serde_json::json!({ "request_id": "req_approval_1" }),
        )
        .await;
        match reply {
            ActionResponse::Failure { error, .. } => {
                assert!(error.starts_with("approval_resume_bad_response:"), "{error}");
            }
            other => panic!("坏 resume 响应不能显示成功/伪造 outcome：{other:?}"),
        }
    }
    assert_eq!(stub.recorded("/v1/approvals/resume").len(), 3);
}

#[tokio::test]
async fn upstream_manifest_keeps_existing_actions_and_adds_resume_approval() {
    let upstream_manifest = serde_json::json!({
        "agent_name": "anaphase-helix",
        "version": "0.1.0",
        "actions": [
            { "id": "send_message", "label": "Send", "security_class": "normal", "lease_ms": null,
              "parameters": { "message": { "type": "string" } } },
            { "id": "resume_session", "label": "Resume", "security_class": "normal", "lease_ms": null,
              "parameters": { "period_id": { "type": "string" } } }
        ]
    });
    let snapshot = serde_json::json!({
        "projection": { "semantic_tree": [], "metrics": { "degraded": 0 } },
        "manifest": upstream_manifest
    });
    let stub = Stub::start(Some(snapshot));
    let (_t, _events, manifest) = spawn_live_agent(&stub.endpoint).await;
    let ids: Vec<&str> = manifest.actions.iter().map(|a| a.id.as_str()).collect();
    assert!(ids.contains(&"send_message"));
    assert!(ids.contains(&"resume_session"));
    assert!(ids.contains(&"resume_approval"));
    assert!(ids.contains(&"resume_approval"));
    assert!(!ids.iter().any(|id| ["approve", "deny", "freeze"].contains(id)));
    let resume = manifest.actions.iter().find(|a| a.id == "resume_approval").unwrap();
    assert_eq!(
        resume.parameters.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()),
        Some(vec!["request_id".to_string()])
    );
}
