//! **"连上了但形状不对"不得被读成"连不上"**（2026-12-11）。
//!
//! 缺口：`upstream_bundle` 过去把"请求失败"与"响应缺字段"都返回 `None`
//! ⇒ 一律按"上游不可达"处理（回落夹具 / 累加不可达计数）⇒ 两种病一处读法：
//! 上游明明 200 了，屏上却说"上游暂不可达"。
//!
//! 判据三向（读事件流）：
//!   projection **缺 metrics** ⇒ 状态行出现 `[upstream:malformed]`，**不得**出现"上游暂不可达"；
//!   projection **缺 semantic_tree** ⇒ 同上；
//!   `/v1/agent/snapshot` 500 ⇒ **不得**出现 `[upstream:malformed]`（那是不可达那条线）。

use futures_util::StreamExt;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

use cellrix_protocol::AgentEvent;
use cellrix_transport::{CapTransport, StdioTransport};

fn serve(snapshot_body: &'static str, snapshot_status: &'static str) -> String {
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
            let (status, payload) = match path.as_str() {
                "/v1/agent/snapshot" => (snapshot_status, snapshot_body.to_string()),
                "/v1/sessions" => ("200 OK", r#"{"periods":[]}"#.to_string()),
                _ => ("404 Not Found", "no".to_string()),
            };
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                payload.len()
            );
            let _ = s.write_all(resp.as_bytes());
            let _ = s.flush();
        }
    });
    format!("http://{addr}")
}

/// 启动后读一小段事件流，返回 `(是否见到 malformed 提示, 是否见到"上游暂不可达")`。
async fn startup_signals(url: &str) -> (bool, bool) {
    let bin = env!("CARGO_BIN_EXE_live-agent");
    let mut t = StdioTransport::new(bin, &["--mode".into(), "stdio".into(), url.to_string()])
        .await
        .expect("spawn live-agent");
    let (_m, mut events) = t.connect().await.expect("connect");
    let mut malformed = false;
    let mut unreachable = false;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_millis(1200);
    while tokio::time::Instant::now() < deadline {
        match tokio::time::timeout(std::time::Duration::from_millis(150), events.next()).await {
            Ok(Some(Ok(AgentEvent::TextMessageContent { message_id, delta })))
                if message_id == cellrix_protocol::stream_ids::MSG_SYSTEM =>
            {
                if delta.contains("[upstream:malformed]") {
                    malformed = true;
                }
                if delta.contains("暂不可达") {
                    unreachable = true;
                }
            }
            Ok(Some(Err(e))) => panic!("事件流报错：{e}"),
            Ok(None) => break,
            _ => continue,
        }
    }
    (malformed, unreachable)
}

#[tokio::test]
async fn a_projection_without_metrics_is_named_as_malformed() {
    let url = serve(
        r#"{"projection":{"semantic_tree":[]}}"#,
        "200 OK",
    );
    let (malformed, unreachable) = startup_signals(&url).await;
    assert!(malformed, "缺 metrics ⇒ 必须具名 [upstream:malformed]");
    assert!(!unreachable, "上游明明答了 200，不得说成不可达");
}

#[tokio::test]
async fn a_projection_without_a_tree_is_named_as_malformed() {
    let url = serve(r#"{"projection":{"metrics":{"degraded":0}}}"#, "200 OK");
    let (malformed, unreachable) = startup_signals(&url).await;
    assert!(malformed, "缺 semantic_tree ⇒ 必须具名 [upstream:malformed]");
    assert!(!unreachable, "不得说成不可达");
}

#[tokio::test]
async fn a_500_is_not_reported_as_a_malformed_shape() {
    let url = serve("boom", "500 Internal Server Error");
    let (malformed, _unreachable) = startup_signals(&url).await;
    assert!(!malformed, "500 属于不可达那条线，不得报成形状问题");
}
