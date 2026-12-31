//! serve 用户面合同测试：真实 `cellrix-cli serve` + 真实 `live-agent` 进程 + 本地 HTTP 假上游。
//!
//! 覆盖：428 结构化 pending 投影、`/api/state` 刷新恢复、显式 `resume_approval` 单次 POST、
//! 500+executed=true 保真、428 仍 pending、失败不显示成功；不自动发起续接请求。

mod common;

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Reply = (u16, &'static str, String);

struct StubState {
    recorded: Vec<(String, String)>,
    chat: VecDeque<Reply>,
    resume: VecDeque<Reply>,
}

struct Stub {
    endpoint: String,
    state: Arc<Mutex<StubState>>,
}

impl Stub {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind stub");
        let addr = listener.local_addr().expect("addr");
        let state = Arc::new(Mutex::new(StubState {
            recorded: Vec::new(),
            chat: VecDeque::new(),
            resume: VecDeque::new(),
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
                        "/v1/agent/snapshot" => (
                            200u16,
                            "application/json",
                            r#"{"projection":{"semantic_tree":[],"metrics":{"degraded":0}}}"#.to_string(),
                        ),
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
                    "HTTP/1.1 {status} X\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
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

fn pending_json(request_id: &str, tool: &str, reason: &str, hint: &str) -> serde_json::Value {
    let approval = serde_json::json!({
        "request_id": request_id,
        "tool": tool,
        "expires_at_ms": 1_790_000_000_000u64,
        "action_fingerprint": "sha256:fp_approval",
        "critical_reason": reason,
        "operator_hint": hint,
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
        "tool": tool,
        "expires_at_ms": 1_790_000_000_000u64,
        "action_fingerprint": "sha256:fp_approval",
        "critical_reason": reason,
        "operator_hint": hint,
        "resume": {
            "method": "POST",
            "path": "/v1/approvals/resume",
            "body": { "request_id": request_id }
        }
    })
}

extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

/// The test doubles as a supervisor: `serve` and its exec'd `live-agent` must
/// share a process group so teardown cannot strand a live-agent orphan.
struct KillOnDrop(Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let pid = self.0.id() as i32;
        unsafe {
            kill(-pid, 15); // SIGTERM to the whole process group
        }
        let deadline = Instant::now() + Duration::from_millis(500);
        while Instant::now() < deadline {
            if matches!(self.0.try_wait(), Ok(Some(_))) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        unsafe {
            kill(-pid, 9); // SIGKILL any remaining member (leader or exec'd child)
        }
        let _ = self.0.wait();
    }
}

fn spawn_serve(stub: &Stub) -> (KillOnDrop, u16, String) {
    let bin = env!("CARGO_BIN_EXE_cellrix-cli");
    let live = common::fresh_binary("live-agent");
    let exec = format!("{} --mode stdio {}", live.display(), stub.endpoint);
    let mut child = Command::new(bin)
        .args([
            "serve",
            "--mode",
            "stdio",
            "--exec",
            &exec,
            "--bind",
            "127.0.0.1:0",
            "--refresh-ms",
            "100",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .expect("spawn serve");
    let mut line = String::new();
    let mut out = BufReader::new(child.stdout.take().expect("stdout"));
    out.read_line(&mut line).expect("read ready line");
    let port: u16 = line
        .rsplit_once(':')
        .and_then(|(_, rest)| rest.split('/').next())
        .and_then(|p| p.parse().ok())
        .unwrap_or_else(|| panic!("就绪行里没有端口：{line}"));
    (KillOnDrop(child), port, line)
}

fn http_request(port: u16, method: &str, path: &str, body: Option<&str>) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect serve");
    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    let body = body.unwrap_or("");
    write!(
        s,
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut raw = String::new();
    s.read_to_string(&mut raw).expect("read serve response");
    let status = raw
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let body = raw.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
    (status, body)
}

fn get_json(port: u16, path: &str) -> serde_json::Value {
    let (status, body) = http_request(port, "GET", path, None);
    assert_eq!(status, 200, "GET {path} body={body}");
    serde_json::from_str(&body).unwrap_or_else(|e| panic!("bad json from {path}: {e}: {body}"))
}

fn post_action(port: u16, payload: serde_json::Value) -> serde_json::Value {
    let (status, body) = http_request(port, "POST", "/api/action", Some(&payload.to_string()));
    assert_eq!(status, 200, "POST /api/action status={status} body={body}");
    serde_json::from_str(&body).unwrap_or_else(|e| panic!("bad json action: {e}: {body}"))
}

#[test]
fn pending_and_resume_projection_through_real_serve_and_live_agent() {
    let stub = Stub::start();
    let (child, port, ready) = spawn_serve(&stub);
    assert!(ready.contains("http://127.0.0.1:"), "{ready}");

    // 初始态：没有 pending / result 也不伪造。
    let initial = get_json(port, "/api/state");
    assert!(initial["approval"].is_object(), "approval 投影对象必须存在：{initial}");
    assert!(initial["approval"]["pending"].is_null());
    assert!(initial["approval"]["last_result"].is_null());

    // 页面内嵌脚本包含审批卡与硬要求（真实交互在 Chrome probe 另行验证）。
    let (_, page) = http_request(port, "GET", "/", None);
    assert!(page.contains("id=\"approvalSlot\""), "页面必须有审批卡容器");
    assert!(page.contains("resume_approval"), "页面必须有显式续接动作");
    assert!(page.contains("工具已执行，但本地记录落盘失败，请先核对结果，切勿盲目重试"));
    assert!(page.contains("approvalResumeBtn"));
    assert!(!page.contains("readonly"), "不得破坏既有可编辑输入框约束");

    // 1) /v1/chat 428 -> 结构化 pending，字段保真；无自动第二次请求。
    let malicious_tool = "shell.exec<img src=x onerror=alert(1)>";
    let malicious_reason = "manifest_critical<b>&\"'</b>";
    let malicious_hint = "/abs/tentacle-operator --security-state-dir '/tmp/a b' && echo <script>alert(1)</script>";
    stub.push_chat((
        428,
        "application/json",
        pending_json("req_1", malicious_tool, malicious_reason, malicious_hint).to_string(),
    ));
    let sent = post_action(
        port,
        serde_json::json!({ "action_id": "send_message", "parameters": { "message": "run critical" } }),
    );
    assert_eq!(sent["ok"], false, "pending 不是完成成功：{sent}");
    assert_eq!(sent["status"], "approval_pending");
    assert_eq!(sent["pending"], true);
    assert_eq!(sent["approval"]["request_id"], "req_1");
    assert_eq!(sent["approval"]["tool"], malicious_tool);
    assert_eq!(sent["approval"]["critical_reason"], malicious_reason);
    assert_eq!(sent["approval"]["operator_hint"], malicious_hint);
    assert!(!sent.to_string().contains("apv_"));
    assert!(!sent.to_string().contains("x-tentacle-approval-handle"));

    // 无自动请求：等待超过多个 refresh 周期，chat 仍 1 次、resume 0 次。
    std::thread::sleep(Duration::from_millis(350));
    assert_eq!(stub.recorded("/v1/chat").len(), 1);
    assert_eq!(stub.recorded("/v1/approvals/resume").len(), 0);

    // /api/state 刷新恢复 pending。
    let state = get_json(port, "/api/state");
    assert_eq!(state["approval"]["pending"]["request_id"], "req_1");
    assert_eq!(state["approval"]["pending"]["operator_hint"], malicious_hint);
    assert!(state["approval"]["last_result"].is_null());

    // 2) 显式续接：额外参数在 live-agent 侧拒绝，不发 HTTP。
    let bad_param = post_action(
        port,
        serde_json::json!({
            "action_id": "resume_approval",
            "parameters": { "request_id": "req_1", "extra": "x" }
        }),
    );
    assert_eq!(bad_param["ok"], false);
    assert!(bad_param["error"].as_str().unwrap_or("").starts_with("bad_request:"), "{bad_param}");
    assert_eq!(stub.recorded("/v1/approvals/resume").len(), 0);

    // 3) 200 tool_completed：展示工具结果（JSON 原样保真；转义由 WebUI 负责）。
    let tool_payload = "<img src=x onerror=alert(2)>done";
    stub.push_resume((
        200,
        "application/json",
        serde_json::json!({
            "runtime": "foundation", "status": "tool_completed", "done": true,
            "success": true, "ok": true, "resumed": true, "executed": true, "pending": false,
            "request_id": "req_1", "tool": malicious_tool, "period_id": "run-p0002",
            "journal_path": "/tmp/resume.jsonl",
            "result": { "ok": true, "data": tool_payload, "error": "", "duration_ms": 7 }
        })
        .to_string(),
    ));
    let resumed = post_action(
        port,
        serde_json::json!({ "action_id": "resume_approval", "parameters": { "request_id": "req_1" } }),
    );
    assert_eq!(resumed["ok"], true, "{resumed}");
    assert_eq!(resumed["status"], "tool_completed");
    let outcome = &resumed["approval_result"];
    assert_eq!(outcome["http_status"], 200);
    assert_eq!(outcome["success"], true);
    assert_eq!(outcome["executed"], true);
    assert_eq!(outcome["resumed"], true);
    assert_eq!(outcome["result"]["ok"], true);
    assert_eq!(outcome["result"]["data"], tool_payload);
    let resumes = stub.recorded("/v1/approvals/resume");
    assert_eq!(resumes.len(), 1);
    assert_eq!(resumes[0], r#"{"request_id":"req_1"}"#);
    assert_eq!(stub.recorded("/v1/chat").len(), 1, "resume 不得触发 chat");

    let state = get_json(port, "/api/state");
    assert!(state["approval"]["pending"].is_null());
    assert_eq!(state["approval"]["last_result"]["status"], "tool_completed");
    assert_eq!(state["approval"]["last_result"]["result"]["data"], tool_payload);

    // 4) 500 + executed=true 的 journal 失败必须保真且不是成功。
    stub.push_chat((
        428,
        "application/json",
        pending_json("req_2", "shell.exec", "critical_again", "/abs/tentacle-operator hint2").to_string(),
    ));
    let sent2 = post_action(
        port,
        serde_json::json!({ "action_id": "send_message", "parameters": { "message": "again" } }),
    );
    assert_eq!(sent2["approval"]["request_id"], "req_2");
    assert!(get_json(port, "/api/state")["approval"]["last_result"].is_null(), "新 pending 清掉旧结果");
    stub.push_resume((
        500,
        "application/json",
        serde_json::json!({
            "runtime": "foundation", "status": "approval_resume_journal_failed", "done": true,
            "success": false, "ok": false, "resumed": true, "executed": true, "pending": false,
            "request_id": "req_2", "tool": "shell.exec", "period_id": "run-p0003",
            "journal_path": "/tmp/resume2.jsonl",
            "journal_error": "journal write failed: <b>EACCES</b>",
            "error": "approval_resume_journal_failed",
            "detail": "post-exec journal failure",
            "result": { "ok": true, "data": "already executed <i>result</i>", "error": "", "duration_ms": 8 }
        })
        .to_string(),
    ));
    let journal_failed = post_action(
        port,
        serde_json::json!({ "action_id": "resume_approval", "parameters": { "request_id": "req_2" } }),
    );
    assert_eq!(journal_failed["ok"], false, "500 不能显示成功：{journal_failed}");
    assert_eq!(journal_failed["status"], "approval_resume_journal_failed");
    let jo = &journal_failed["approval_result"];
    assert_eq!(jo["http_status"], 500);
    assert_eq!(jo["executed"], true);
    assert_eq!(jo["success"], false);
    assert_eq!(jo["journal_error"], "journal write failed: <b>EACCES</b>");
    assert_eq!(jo["result"]["data"], "already executed <i>result</i>");
    let state = get_json(port, "/api/state");
    assert!(state["approval"]["pending"].is_null(), "已消费后清 pending");
    assert_eq!(state["approval"]["last_result"]["http_status"], 500);
    assert_eq!(state["approval"]["last_result"]["executed"], true);
    assert_eq!(state["approval"]["last_result"]["journal_error"], "journal write failed: <b>EACCES</b>");

    // 5) resume 仍返回 428 pending：保留 pending 卡，不伪造成功。
    stub.push_chat((
        428,
        "application/json",
        pending_json("req_3", "shell.exec", "critical_third", "/abs/hint3").to_string(),
    ));
    let sent3 = post_action(
        port,
        serde_json::json!({ "action_id": "send_message", "parameters": { "message": "third" } }),
    );
    assert_eq!(sent3["approval"]["request_id"], "req_3");
    stub.push_resume((
        428,
        "application/json",
        pending_json("req_3", "shell.exec", "critical_third", "/abs/hint3").to_string(),
    ));
    let still = post_action(
        port,
        serde_json::json!({ "action_id": "resume_approval", "parameters": { "request_id": "req_3" } }),
    );
    assert_eq!(still["ok"], false);
    assert_eq!(still["status"], "approval_pending");
    assert_eq!(still["approval_result"]["http_status"], 428);
    assert_eq!(still["approval_result"]["pending"], true);
    assert_eq!(still["approval_result"]["pending_approval"]["request_id"], "req_3");
    let state = get_json(port, "/api/state");
    assert_eq!(state["approval"]["pending"]["request_id"], "req_3", "428 后 pending 仍在");
    assert_eq!(state["approval"]["last_result"]["http_status"], 428);

    // 6) 403 denied：具名失败，清 pending；全程无自动 chat/resume 额外请求。
    stub.push_resume((
        403,
        "application/json",
        serde_json::json!({
            "runtime": "foundation", "status": "tentacle_approval_denied", "done": true,
            "success": false, "ok": false, "resumed": true, "executed": false, "pending": false,
            "request_id": "req_3", "tool": "shell.exec",
            "error": "tentacle_approval_denied", "detail": "approval_denied_by_operator"
        })
        .to_string(),
    ));
    let denied = post_action(
        port,
        serde_json::json!({ "action_id": "resume_approval", "parameters": { "request_id": "req_3" } }),
    );
    assert_eq!(denied["ok"], false);
    assert_eq!(denied["status"], "tentacle_approval_denied");
    assert_eq!(denied["approval_result"]["success"], false);
    assert_eq!(denied["approval_result"]["executed"], false);
    let state = get_json(port, "/api/state");
    assert!(state["approval"]["pending"].is_null());
    assert_eq!(state["approval"]["last_result"]["status"], "tentacle_approval_denied");

    // 没有一键批准/拒绝/freeze 动作：未声明的动作在 serve 白名单被 403 拒绝，且不发上游。
    for action_id in ["approve", "deny", "freeze"] {
        let (status, body) = http_request(
            port,
            "POST",
            "/api/action",
            Some(&serde_json::json!({ "action_id": action_id, "parameters": {} }).to_string()),
        );
        assert_eq!(status, 403, "{action_id} 必须被拒绝：{body}");
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["error"], "undeclared_action");
    }

    assert_eq!(stub.recorded("/v1/chat").len(), 3, "只有用户发送的 3 次 chat");
    assert_eq!(stub.recorded("/v1/approvals/resume").len(), 4, "只有用户显式触发的 4 次有效 resume（多余参数一次不发）");
    let serve_pid = child.0.id();
    drop(child);
    // No live-agent (or other member) from this serve pid may survive teardown.
    let marker = stub.endpoint.clone();
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let out = Command::new("ps").args(["-axo", "pid=,pgid=,command="]).output().expect("ps");
        let text = String::from_utf8_lossy(&out.stdout);
        let survivors: Vec<&str> = text
            .lines()
            .filter(|l| l.contains(&marker) || l.split_whitespace().nth(1) == Some(&serve_pid.to_string()))
            .collect();
        if survivors.is_empty() {
            break;
        }
        if Instant::now() >= deadline {
            panic!("orphan process survived serve teardown: {survivors:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
