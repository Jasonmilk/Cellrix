//! **会话面板必须区分"取不到 / 0 条 / 有内容"**（2026-12-11）。
//!
//! 缺口：`fetch_sessions` 过去网络失败与"真的 0 条"都返回 `Vec::new()` ⇒ 侧栏一律显示「会话（0）」
//! ⇒ "上游没配/挂了"与"确实没有会话"在屏上**完全一样**（同族：跳过必须被计数）。
//!
//! 判据（读事件流的 `Snapshot`，不是终端字节流）三向：
//!   `/v1/sessions` 500 ⇒ 标题「会话（取不到）」且条目里**写清原因**；
//!   200 + `{"periods":[]}` ⇒ 标题「会话（0）」；
//!   200 + 两条 ⇒ 标题「会话」且两条都在。

use futures_util::StreamExt;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

use cellrix_protocol::AgentEvent;
use cellrix_transport::{CapTransport, StdioTransport};

/// 假上游：`/v1/sessions` 的状态码与 body 由参数决定，其余照常。
fn serve(sessions_status: &'static str, periods: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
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
            if content_length > 0 {
                let mut body = vec![0u8; content_length];
                let _ = reader.read_exact(&mut body);
            }
            let path = request_line.split_whitespace().nth(1).unwrap_or("/").to_string();
            let (status, ctype, payload) = match path.as_str() {
                "/v1/agent/snapshot" => (
                    "200 OK",
                    "application/json",
                    r#"{"projection":{"semantic_tree":[],"metrics":{"degraded":0}}}"#.to_string(),
                ),
                "/v1/sessions" => (sessions_status, "application/json", periods.to_string()),
                _ => ("404 Not Found", "text/plain", "no".to_string()),
            };
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                payload.len()
            );
            let _ = s.write_all(resp.as_bytes());
            let _ = s.flush();
        }
    });
    format!("http://{addr}")
}

/// 取（启动后收到的）第一帧快照里的 `sessions` 节点：`(label, branches)`。
async fn sessions_node(url: &str) -> (String, Vec<String>) {
    let bin = env!("CARGO_BIN_EXE_live-agent");
    let mut t = StdioTransport::new(bin, &["--mode".into(), "stdio".into(), url.to_string()])
        .await
        .expect("spawn live-agent");
    let (_m, mut events) = t.connect().await.expect("connect");
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline {
        match tokio::time::timeout(std::time::Duration::from_millis(200), events.next()).await {
            Ok(Some(Ok(AgentEvent::Snapshot(s)))) => {
                if let Some(n) = s.semantic_tree().iter().find(|n| n.id() == "sessions") {
                    let branches = n
                        .content()
                        .get("branches")
                        .and_then(|b| b.as_array())
                        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
                        .unwrap_or_default();
                    return (n.label().to_string(), branches);
                }
            }
            Ok(Some(Err(e))) => panic!("事件流报错：{e}"),
            Ok(None) => break,
            _ => continue,
        }
    }
    panic!("窗口内没有收到带 `sessions` 节点的快照（本用例**未执行**）");
}

#[tokio::test]
async fn an_unreachable_sessions_endpoint_says_so_instead_of_claiming_zero() {
    let url = serve("500 Internal Server Error", "boom");
    let (label, branches) = sessions_node(&url).await;
    assert_eq!(label, "会话（取不到）", "取不到不得被读成 0 条：{label}");
    assert_eq!(branches.len(), 1, "面板里要写一行原因，而不是空白：{branches:?}");
    assert!(
        branches[0].contains("取不到"),
        "原因必须具名（而不是一句无语境空话）：{branches:?}"
    );
}

#[tokio::test]
async fn an_empty_sessions_list_says_zero() {
    let url = serve("200 OK", r#"{"periods":[]}"#);
    let (label, branches) = sessions_node(&url).await;
    assert_eq!(label, "会话（0）", "0 条就是 0 条：{label}");
    assert!(branches.is_empty(), "0 条不该有假条目：{branches:?}");
}

#[tokio::test]
async fn a_non_empty_sessions_list_shows_them() {
    let url = serve(
        "200 OK",
        r#"{"periods":[{"period_id":"p-000000000001","preview":"第一段","job_id":"j1"},{"period_id":"p-000000000002","preview":"第二段","job_id":"j2"}]}"#,
    );
    let (label, branches) = sessions_node(&url).await;
    assert_eq!(label, "会话", "有内容时标题不带计数：{label}");
    assert_eq!(branches.len(), 2, "两条都要在：{branches:?}");
    assert!(branches[0].contains("第一段") && branches[1].contains("第二段"), "{branches:?}");
}

/* ── 「继续第 N 条会话」失败时也要分清原因（2026-12-11） ──
 *
 * `fetch_session_jobs` 过去把失败与空列表都返回空 `Vec` ⇒ 恢复动作一律报「没有第 N 条会话」，
 * 把"上游挂了"读成"你点错了"。判据两向（读 `ActionResponse`）：
 *   `/v1/sessions` 500 ⇒ 必须说「取不到」，且**不得**说「没有第 N 条」；
 *   200 + 只有 1 条、点第 3 条 ⇒ 必须说「没有第 3 条（共 1 条）」。
 */
async fn resume_round_trip(url: &str, index: u64) -> String {
    let bin = env!("CARGO_BIN_EXE_live-agent");
    let mut t = StdioTransport::new(bin, &["--mode".into(), "stdio".into(), url.to_string()])
        .await
        .expect("spawn live-agent");
    let (_m, _events) = t.connect().await.expect("connect");
    let reply = t
        .send_action(cellrix_protocol::ActionRequest {
            action_id: "resume_session".into(),
            parameters: serde_json::json!({ "index": index }),
            view_hash: None,
        })
        .await
        .expect("response");
    match reply {
        cellrix_protocol::ActionResponse::Failure { error, .. } => error,
        other => panic!("本场景应当失败：{other:?}"),
    }
}

#[tokio::test]
async fn resuming_when_the_list_is_unreachable_says_unreachable_not_missing() {
    let url = serve("500 Internal Server Error", "boom");
    let err = resume_round_trip(&url, 0).await;
    assert!(err.contains("取不到"), "必须说清是取不到：{err}");
    assert!(!err.contains("没有第"), "不得把它读成「你点错了」：{err}");
}

#[tokio::test]
async fn resuming_a_missing_index_names_the_index_and_the_count() {
    let url = serve(
        "200 OK",
        r#"{"periods":[{"period_id":"p-1","preview":"只有一条","job_id":"j1"}]}"#,
    );
    let err = resume_round_trip(&url, 3).await;
    assert!(err.contains("没有第 3 条"), "越界要说清是哪一条：{err}");
    assert!(err.contains("共 1 条"), "并把真实条数说出来：{err}");
}
