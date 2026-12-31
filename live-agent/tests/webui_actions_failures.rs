//! WebUI action failure/parameter/state boundaries for live-agent:
//! `resume_session` and `set_model_preference` against a local HTTP stub.
//! Real `live-agent --mode stdio` process, zero external network.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use cellrix_protocol::{ActionRequest, ActionResponse, AgentEvent};
use cellrix_transport::{CapTransport, StdioTransport};

struct StubState {
    recorded: Vec<(String, String, String)>, // method, path, body
    sessions_ok: bool,
    sessions_body: String,
    model_reply: Option<(u16, String)>,
    chat_seq: usize,
}

struct Stub {
    endpoint: String,
    state: Arc<Mutex<StubState>>,
}

const SESSIONS: &str = r#"{"periods":[
  {"period_id":"run-a-p1","conversation_id":"run-a","preview":"A root","first_ts":"2026-12-31T00:00:01Z","last_ts":"2026-12-31T00:00:01Z"},
  {"period_id":"run-a-p2","parent":"run-a-p1","conversation_id":"run-a","preview":"A child","first_ts":"2026-12-31T00:00:02Z","last_ts":"2026-12-31T00:00:02Z"},
  {"period_id":"run-b-p1","conversation_id":"run-b","preview":"B root","first_ts":"2026-12-31T00:00:03Z","last_ts":"2026-12-31T00:00:03Z"}
]}"#;

impl Stub {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let state = Arc::new(Mutex::new(StubState {
            recorded: Vec::new(),
            sessions_ok: true,
            sessions_body: SESSIONS.to_string(),
            model_reply: None,
            chat_seq: 0,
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
                let mut parts = request_line.split_whitespace();
                let method = parts.next().unwrap_or("").to_string();
                let path = parts.next().unwrap_or("/").to_string();
                let (status, ctype, payload) = {
                    let mut g = st.lock().expect("stub lock");
                    g.recorded.push((method.clone(), path.clone(), body.clone()));
                    match path.as_str() {
                        "/v1/agent/snapshot" => (
                            200u16,
                            "application/json",
                            r#"{"projection":{"semantic_tree":[],"metrics":{"degraded":0}}}"#.to_string(),
                        ),
                        "/v1/sessions" => {
                            if g.sessions_ok {
                                (200, "application/json", g.sessions_body.clone())
                            } else {
                                (503, "application/json", r#"{"error":"sessions unavailable"}"#.to_string())
                            }
                        }
                        "/v1/chat" => {
                            let n = g.chat_seq;
                            g.chat_seq += 1;
                            let period = format!("run-a-next-{}", n + 1);
                            let frame = serde_json::json!({
                                "reply": format!("reply {n}"),
                                "job_id": period,
                                "period_id": period,
                            });
                            let sse = format!("data: {{\"delta\":\"ok\"}}\n\ndata: {frame}\n\n");
                            (200, "text/event-stream", sse)
                        }
                        "/v1/model-preference" if method == "POST" => {
                            if let Some(reply) = g.model_reply.clone() {
                                (reply.0, "application/json", reply.1)
                            } else {
                                let req: serde_json::Value =
                                    serde_json::from_str(&body).unwrap_or(serde_json::Value::Null);
                                let mode = req.get("mode").and_then(|v| v.as_str()).unwrap_or("");
                                let cid = req.get("conversation_id").and_then(|v| v.as_str()).unwrap_or("");
                                let pref = if mode == "default" {
                                    serde_json::Value::Null
                                } else {
                                    let mut p = serde_json::json!({
                                        "mode": mode,
                                        "updated_at": "2026-12-31T00:00:00Z"
                                    });
                                    for key in ["supplier_id", "model_id", "group_id"] {
                                        if let Some(v) = req.get(key) {
                                            p[key] = v.clone();
                                        }
                                    }
                                    p
                                };
                                let resp = serde_json::json!({
                                    "ok": true,
                                    "conversation_id": cid,
                                    "preference": pref,
                                    "message": format!("saved:{mode}"),
                                });
                                (200, "application/json", resp.to_string())
                            }
                        }
                        _ => (404, "application/json", r#"{"error":"not found"}"#.to_string()),
                    }
                };
                let resp = format!(
                    "HTTP/1.1 {status} {}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                    if status == 200 { "OK" } else { "ERR" },
                    payload.len()
                );
                let _ = s.write_all(resp.as_bytes());
                let _ = s.flush();
            }
        });
        Self { endpoint: format!("http://{addr}"), state }
    }

    fn set_sessions_ok(&self, ok: bool) {
        self.state.lock().expect("stub lock").sessions_ok = ok;
    }

    fn set_model_reply(&self, status: u16, body: impl Into<String>) {
        self.state.lock().expect("stub lock").model_reply = Some((status, body.into()));
    }

    fn clear_model_reply(&self) {
        self.state.lock().expect("stub lock").model_reply = None;
    }

    fn requests(&self, method: &str, path: &str) -> Vec<String> {
        self.state
            .lock()
            .expect("stub lock")
            .recorded
            .iter()
            .filter(|(m, p, _)| m == method && p == path)
            .map(|(_, _, b)| b.clone())
            .collect()
    }

    fn model_posts(&self) -> usize {
        self.requests("POST", "/v1/model-preference").len()
    }

    fn sessions_gets(&self) -> usize {
        self.requests("GET", "/v1/sessions").len()
    }

    fn chats(&self) -> Vec<serde_json::Value> {
        self.requests("POST", "/v1/chat")
            .into_iter()
            .map(|b| serde_json::from_str(&b).expect("chat body json"))
            .collect()
    }
}

async fn spawn_live_agent(
    endpoint: &str,
) -> (
    StdioTransport,
    cellrix_protocol::CapabilityManifest,
    impl futures_util::Stream<Item = Result<AgentEvent, cellrix_transport::TransportError>> + Unpin,
) {
    let bin = env!("CARGO_BIN_EXE_live-agent");
    let mut t = StdioTransport::new(bin, &["--mode".into(), "stdio".into(), endpoint.to_string()])
        .await
        .expect("spawn live-agent");
    let (manifest, events) = t.connect().await.expect("connect");
    (t, manifest, events)
}

async fn action(t: &mut StdioTransport, id: &str, params: serde_json::Value) -> ActionResponse {
    t.send_action(ActionRequest {
        action_id: id.into(),
        parameters: params,
        view_hash: None,
    })
    .await
    .expect("response")
}

fn failure(resp: ActionResponse, label: &str) -> (String, bool) {
    match resp {
        ActionResponse::Failure { error, recoverable } => (error, recoverable),
        other => panic!("{label}: expected Failure, got {other:?}"),
    }
}

async fn send_and_chat_anchor(
    t: &mut StdioTransport,
    stub: &Stub,
    message: &str,
) -> Option<String> {
    let before = stub.chats().len();
    let resp = action(t, "send_message", serde_json::json!({ "message": message })).await;
    assert!(matches!(resp, ActionResponse::Success { .. }), "send_message must succeed: {resp:?}");
    let chats = stub.chats();
    assert_eq!(chats.len(), before + 1, "one chat request per send_message");
    chats.last().unwrap().get("job_id").and_then(|v| v.as_str()).map(str::to_string)
}

#[tokio::test]
async fn manifest_exposes_only_the_four_real_actions() {
    let stub = Stub::start();
    let (_t, manifest, _events) = spawn_live_agent(&stub.endpoint).await;
    let mut ids: Vec<&str> = manifest.actions.iter().map(|a| a.id.as_str()).collect();
    ids.sort_unstable();
    assert_eq!(
        ids,
        vec!["resume_approval", "resume_session", "send_message", "set_model_preference"],
        "manifest must expose exactly the four real actions"
    );
    for dead in ["status", "steer_message", "approve", "deny", "freeze"] {
        assert!(!ids.contains(&dead), "dead/unsupported action `{dead}` must not be declared");
    }
    let resume = manifest.actions.iter().find(|a| a.id == "resume_approval").unwrap();
    assert_eq!(
        resume.parameters.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()),
        Some(vec!["request_id".to_string()]),
        "resume_approval only accepts request_id"
    );
}

#[tokio::test]
async fn resume_session_validation_failures_never_change_anchor_or_touch_upstream() {
    let stub = Stub::start();
    let (mut t, _manifest, _events) = spawn_live_agent(&stub.endpoint).await;
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    let sessions_baseline = stub.sessions_gets();

    let bad_cases: Vec<(&str, serde_json::Value, &str)> = vec![
        ("non-object", serde_json::json!([]), "resume_session expects an object"),
        ("unknown field", serde_json::json!({"tool":"x"}), "unknown field `tool`"),
        ("mixed legacy", serde_json::json!({"conversation_id":"run-a","period_id":"run-a-p1","index":0}), "not both"),
        ("missing period_id", serde_json::json!({"conversation_id":"run-a"}), "period_id is required"),
        ("missing conversation_id", serde_json::json!({"period_id":"run-a-p1"}), "conversation_id is required"),
        ("half empty", serde_json::json!({"conversation_id":"run-a","period_id":""}), "must both be empty"),
        ("half empty 2", serde_json::json!({"conversation_id":"","period_id":"run-a-p1"}), "must both be empty"),
        ("bad type", serde_json::json!({"conversation_id":123,"period_id":"run-a-p1"}), "conversation_id must be a string"),
        ("control char", serde_json::json!({"conversation_id":"run-a\u{0001}","period_id":"run-a-p1"}), "control characters"),
        ("too long", serde_json::json!({"conversation_id":"a".repeat(257),"period_id":"run-a-p1"}), "too long (max 256 bytes)"),
    ];
    for (label, params, needle) in &bad_cases {
        let (error, recoverable) = failure(action(&mut t, "resume_session", params.clone()).await, label);
        assert!(error.contains(needle), "{label}: expected `{needle}` in `{error}`");
        assert!(recoverable, "{label}: validation failures stay recoverable: {error}");
    }
    assert_eq!(stub.sessions_gets(), sessions_baseline, "parameter validation must not fetch /v1/sessions");
    assert_eq!(send_and_chat_anchor(&mut t, &stub, "before selection").await, None);

    // Valid selection of root A period p1.
    let ok = action(
        &mut t,
        "resume_session",
        serde_json::json!({"conversation_id":"run-a","period_id":"run-a-p1"}),
    )
    .await;
    match ok {
        ActionResponse::Success { message } => assert!(message.contains("run-a-p1"), "{message}"),
        other => panic!("valid resume_session must succeed: {other:?}"),
    }
    assert_eq!(
        send_and_chat_anchor(&mut t, &stub, "after selection").await.as_deref(),
        Some("run-a-p1")
    );

    // Unknown conversation / period not belonging / sessions unavailable all leave the anchor untouched.
    for (label, params, needle) in [
        (
            "unknown conversation",
            serde_json::json!({"conversation_id":"run-missing","period_id":"run-a-p1"}),
            "unknown conversation_id `run-missing`",
        ),
        (
            "period not in conversation",
            serde_json::json!({"conversation_id":"run-a","period_id":"run-b-p1"}),
            "does not belong to conversation `run-a`",
        ),
    ] {
        let (error, recoverable) = failure(action(&mut t, "resume_session", params).await, label);
        assert!(error.starts_with("invalid_selection:"), "{label}: {error}");
        assert!(error.contains(needle), "{label}: {error}");
        assert!(recoverable);
    }
    let mut expected_anchor = Some("run-a-next-2".to_string());
    assert_eq!(send_and_chat_anchor(&mut t, &stub, "after invalid selections").await, expected_anchor);

    stub.set_sessions_ok(false);
    let (error, recoverable) = failure(
        action(
            &mut t,
            "resume_session",
            serde_json::json!({"conversation_id":"run-a","period_id":"run-a-p1"}),
        )
        .await,
        "sessions unavailable",
    );
    assert!(error.starts_with("sessions_unavailable:"), "{error}");
    assert!(recoverable);
    expected_anchor = Some("run-a-next-3".to_string());
    assert_eq!(send_and_chat_anchor(&mut t, &stub, "after unavailable").await, expected_anchor);

    // Empty/empty clears the anchor without reading sessions or changing root unnecessarily.
    stub.set_sessions_ok(true);
    let sessions_before = stub.sessions_gets();
    let cleared = action(
        &mut t,
        "resume_session",
        serde_json::json!({"conversation_id":"","period_id":""}),
    )
    .await;
    assert!(matches!(cleared, ActionResponse::Success { .. }), "empty/empty must clear: {cleared:?}");
    assert_eq!(stub.sessions_gets(), sessions_before, "empty/empty clear is local only");
    assert_eq!(send_and_chat_anchor(&mut t, &stub, "after clear").await, None);

    // Legacy index still resolves a real period_id anchor and sets the root.
    let legacy = action(&mut t, "resume_session", serde_json::json!({"index": 0})).await;
    match legacy {
        ActionResponse::Success { message } => assert!(message.contains("run-a-p1"), "{message}"),
        other => panic!("legacy index must succeed: {other:?}"),
    }
    assert_eq!(
        send_and_chat_anchor(&mut t, &stub, "after legacy resume").await.as_deref(),
        Some("run-a-p1")
    );
    // Root chosen by legacy index is used by a preference request without conversation_id.
    stub.clear_model_reply();
    let pref = action(&mut t, "set_model_preference", serde_json::json!({"mode":"auto"})).await;
    assert!(matches!(pref, ActionResponse::Success { .. }), "preference after legacy resume: {pref:?}");
    let posts = stub.requests("POST", "/v1/model-preference");
    assert_eq!(posts.len(), 1);
    let body: serde_json::Value = serde_json::from_str(&posts[0]).unwrap();
    assert_eq!(body["conversation_id"], "run-a", "legacy index resolves the real conversation root: {body}");
}


#[tokio::test]
async fn set_model_preference_validation_upstream_failures_and_single_post() {
    let stub = Stub::start();
    let (mut t, _manifest, _events) = spawn_live_agent(&stub.endpoint).await;

    let bad_cases: Vec<(&str, serde_json::Value, &str)> = vec![
        ("non-object", serde_json::json!([]), "set_model_preference expects an object"),
        ("unknown field", serde_json::json!({"mode":"auto","extra":1}), "unknown field `extra`"),
        ("missing mode", serde_json::json!({}), "mode is required"),
        ("mode wrong type", serde_json::json!({"mode":1}), "mode must be a string"),
        ("mode empty", serde_json::json!({"mode":"  "}), "mode is required"),
        ("mode invalid", serde_json::json!({"mode":"magic"}), "invalid_mode: `magic`"),
        ("default with model", serde_json::json!({"mode":"default","model_id":"m"}), "mode `default` must not include"),
        ("auto with group", serde_json::json!({"mode":"auto","group_id":"g"}), "mode `auto` must not include"),
        ("manual missing model", serde_json::json!({"mode":"manual","supplier_id":"s"}), "manual mode requires supplier_id and model_id"),
        ("manual with group", serde_json::json!({"mode":"manual","supplier_id":"s","model_id":"m","group_id":"g"}), "manual mode requires supplier_id and model_id"),
        ("group missing group", serde_json::json!({"mode":"group"}), "group mode requires group_id"),
        ("group with supplier", serde_json::json!({"mode":"group","group_id":"g","supplier_id":"s"}), "group mode requires group_id"),
        ("supplier too long", serde_json::json!({"mode":"manual","supplier_id":"s".repeat(257),"model_id":"m"}), "supplier_id is too long (max 256 bytes)"),
        ("supplier control", serde_json::json!({"mode":"manual","supplier_id":"s\u{0001}","model_id":"m"}), "supplier_id must not contain control characters"),
    ];
    for (label, params, needle) in &bad_cases {
        let (error, recoverable) =
            failure(action(&mut t, "set_model_preference", params.clone()).await, label);
        assert!(error.contains(needle), "{label}: expected `{needle}` in `{error}`");
        assert!(recoverable, "{label}: validation failure should be recoverable: {error}");
    }
    assert_eq!(stub.model_posts(), 0, "invalid parameters must never POST /v1/model-preference");

    // Explicit conversation_id before any selection is refused locally and sends no request.
    let (error, recoverable) = failure(
        action(
            &mut t,
            "set_model_preference",
            serde_json::json!({"mode":"auto","conversation_id":"run-a"}),
        )
        .await,
        "unselected conversation_id",
    );
    assert!(error.starts_with("conversation_not_selected:"), "{error}");
    assert!(recoverable);
    assert_eq!(stub.model_posts(), 0);
    assert_eq!(send_and_chat_anchor(&mut t, &stub, "still unselected").await, None);

    // Select run-a / run-a-p1 and verify anchor.
    let selected = action(
        &mut t,
        "resume_session",
        serde_json::json!({"conversation_id":"run-a","period_id":"run-a-p1"}),
    )
    .await;
    assert!(matches!(selected, ActionResponse::Success { .. }));
    assert_eq!(
        send_and_chat_anchor(&mut t, &stub, "select run-a").await.as_deref(),
        Some("run-a-p1")
    );

    // Four valid modes: each local valid request POSTs exactly once with the canonical body.
    let valid_cases: Vec<(&str, serde_json::Value, serde_json::Value)> = vec![
        (
            "auto implicit root",
            serde_json::json!({"mode":"auto"}),
            serde_json::json!({"mode":"auto","conversation_id":"run-a"}),
        ),
        (
            "group implicit root",
            serde_json::json!({"mode":"group","group_id":"g1"}),
            serde_json::json!({"mode":"group","conversation_id":"run-a","group_id":"g1"}),
        ),
        (
            "manual implicit root",
            serde_json::json!({"mode":"manual","supplier_id":"sup1","model_id":"m1"}),
            serde_json::json!({"mode":"manual","conversation_id":"run-a","supplier_id":"sup1","model_id":"m1"}),
        ),
        (
            "default explicit matching root",
            serde_json::json!({"mode":"default","conversation_id":"run-a"}),
            serde_json::json!({"mode":"default","conversation_id":"run-a"}),
        ),
        (
            "auto explicit matching root",
            serde_json::json!({"mode":"auto","conversation_id":"run-a"}),
            serde_json::json!({"mode":"auto","conversation_id":"run-a"}),
        ),
    ];
    for (label, params, expected_body) in valid_cases {
        stub.clear_model_reply();
        let before = stub.model_posts();
        let resp = action(&mut t, "set_model_preference", params).await;
        match resp {
            ActionResponse::Success { message } => {
                let mode = expected_body["mode"].as_str().unwrap();
                assert_eq!(message, format!("saved:{mode}"), "{label}: {message}");
            }
            other => panic!("{label}: expected Success, got {other:?}"),
        }
        let posts = stub.requests("POST", "/v1/model-preference");
        assert_eq!(posts.len(), before + 1, "{label}: exactly one POST per valid local request");
        let body: serde_json::Value = serde_json::from_str(posts.last().unwrap()).unwrap();
        assert_eq!(body, expected_body, "{label}: canonical request body");
    }

    // Explicit conversation_id not equal to selected root is local-only.
    let before = stub.model_posts();
    let (error, recoverable) = failure(
        action(
            &mut t,
            "set_model_preference",
            serde_json::json!({"mode":"auto","conversation_id":"run-b"}),
        )
        .await,
        "mismatched explicit conversation_id",
    );
    assert!(error.starts_with("conversation_not_selected:"), "{error}");
    assert!(recoverable);
    assert_eq!(stub.model_posts(), before, "mismatched root must not reach upstream");

    // Upstream failures: one POST each, named failure, no fake success.
    struct ReplyCase {
        label: &'static str,
        status: u16,
        body: &'static str,
        needle: &'static str,
        recoverable: bool,
    }
    let reply_cases = [
        ReplyCase {
            label: "http 404 rejected",
            status: 404,
            body: r#"{"ok":false,"error":"unknown_conversation","detail":"missing"}"#,
            needle: "model_preference_rejected: HTTP 404 unknown_conversation: missing",
            recoverable: true,
        },
        ReplyCase {
            label: "http 503 rejected",
            status: 503,
            body: r#"{"ok":false,"error":"storage_unavailable","detail":"try later"}"#,
            needle: "model_preference_rejected: HTTP 503 storage_unavailable: try later",
            recoverable: true,
        },
        ReplyCase {
            label: "non json 200",
            status: 200,
            body: "not-json",
            needle: "model_preference_bad_response: HTTP 200",
            recoverable: true,
        },
        ReplyCase {
            label: "ok false 200",
            status: 200,
            body: r#"{"ok":false,"error":"unknown_conversation","detail":"gone"}"#,
            needle: "model_preference_rejected: HTTP 200 unknown_conversation: gone",
            recoverable: true,
        },
        ReplyCase {
            label: "ok missing 200",
            status: 200,
            body: r#"{"conversation_id":"run-a","preference":{"mode":"auto"}}"#,
            needle: "model_preference_rejected: HTTP 200 unknown:",
            recoverable: true,
        },
        ReplyCase {
            label: "conversation echo changed",
            status: 200,
            body: r#"{"ok":true,"conversation_id":"run-other","preference":{"mode":"auto"}}"#,
            needle: "model_preference_response_mismatch: conversation_id changed",
            recoverable: false,
        },
        ReplyCase {
            label: "mode echo changed",
            status: 200,
            body: r#"{"ok":true,"conversation_id":"run-a","preference":{"mode":"manual"}}"#,
            needle: "model_preference_response_mismatch: expected mode `auto`",
            recoverable: false,
        },
        ReplyCase {
            label: "auto missing preference",
            status: 200,
            body: r#"{"ok":true,"conversation_id":"run-a"}"#,
            needle: "model_preference_response_mismatch: expected mode `auto`",
            recoverable: false,
        },
    ];
    for case in reply_cases {
        stub.set_model_reply(case.status, case.body);
        let before = stub.model_posts();
        let (error, recoverable) = failure(
            action(&mut t, "set_model_preference", serde_json::json!({"mode":"auto"})).await,
            case.label,
        );
        assert!(error.contains(case.needle), "{}: expected `{}` in `{error}`", case.label, case.needle);
        assert_eq!(recoverable, case.recoverable, "{}: recoverable flag ({error})", case.label);
        assert_eq!(stub.model_posts(), before + 1, "{}: exactly one upstream POST", case.label);
    }
    // Default mode must reject a non-null preference echo.
    stub.set_model_reply(
        200,
        r#"{"ok":true,"conversation_id":"run-a","preference":{"mode":"auto"}}"#,
    );
    let before = stub.model_posts();
    let (error, recoverable) = failure(
        action(&mut t, "set_model_preference", serde_json::json!({"mode":"default"})).await,
        "default mode non-null echo",
    );
    assert_eq!(error, "model_preference_response_mismatch: expected mode `default`");
    assert!(!recoverable);
    assert_eq!(stub.model_posts(), before + 1);

    // All upstream failures left the conversation anchor untouched.
    assert_eq!(
        send_and_chat_anchor(&mut t, &stub, "after preference failures").await.as_deref(),
        Some("run-a-next-2")
    );
}
