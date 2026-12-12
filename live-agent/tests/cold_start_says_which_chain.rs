//! **冷启动连不上上游时，桥说的是"哪条链"**（2026-12-11 · 两向端到端）。
//!
//! 为什么需要：`[src:fixture]` / `[src:live]` 是状态栏的**必活读数**（I.22 的三族之一），
//! 它的值来自快照自己的 `metrics.fixture`。这条判据钉住**桥侧**那一半：
//!   · 上游不可达（冷启动）⇒ 首帧快照必须自报 `fixture: true`，且**不得**发"连续不可达"提示
//!     （那条提示属于"真链曾经走通又断"的场景；冷启动没走过真链，报它会误导）；
//!   · 上游可达 ⇒ 首帧快照**不得**带 `fixture`（否则 `[src:live]` 永远亮不起来）。
//!
//! 读事件流（不是终端字节流）⇒ 可以直接断言字段。

use futures_util::StreamExt;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::Arc;

use cellrix_protocol::AgentEvent;
use cellrix_transport::{CapTransport, StdioTransport};

/// 取第一帧 `Snapshot` 的 `metrics.fixture`，以及窗口内是否收到过系统提示。
async fn first_snapshot(
    events: &mut (impl futures_util::Stream<Item = Result<AgentEvent, cellrix_transport::TransportError>> + Unpin),
    window: std::time::Duration,
) -> (Option<bool>, bool) {
    let deadline = tokio::time::Instant::now() + window;
    let mut fixture = None;
    let mut noticed = false;
    while tokio::time::Instant::now() < deadline {
        match tokio::time::timeout(std::time::Duration::from_millis(200), events.next()).await {
            Ok(Some(Ok(AgentEvent::Snapshot(s)))) => {
                if fixture.is_none() {
                    fixture = Some(
                        s.metrics()
                            .get("fixture")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                    );
                }
            }
            Ok(Some(Ok(AgentEvent::TextMessageContent { message_id, .. })))
                if message_id == cellrix_protocol::stream_ids::MSG_SYSTEM =>
            {
                noticed = true;
            }
            Ok(Some(Err(_))) | Ok(None) => break,
            _ => continue,
        }
    }
    (fixture, noticed)
}

fn serve_ok() -> String {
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
            let (ctype, payload) = match path.as_str() {
                "/v1/agent/snapshot" => (
                    "application/json",
                    r#"{"projection":{"semantic_tree":[],"metrics":{"degraded":0}}}"#.to_string(),
                ),
                "/v1/sessions" => ("application/json", r#"{"periods":[]}"#.to_string()),
                _ => ("text/plain", "no".to_string()),
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                payload.len()
            );
            let _ = s.write_all(resp.as_bytes());
            let _ = s.flush();
        }
    });
    format!("http://{addr}")
}

async fn starts_with(url: &str) -> (Option<bool>, bool) {
    let bin = env!("CARGO_BIN_EXE_live-agent");
    let mut t = StdioTransport::new(bin, &["--mode".into(), "stdio".into(), url.to_string()])
        .await
        .expect("spawn live-agent");
    let (_m, mut events) = t.connect().await.expect("connect");
    first_snapshot(&mut events, std::time::Duration::from_secs(4)).await
}

/// **冷启动不可达** ⇒ 自报 `fixture: true`，且**不**发"连续不可达"提示（那属于"曾经走通又断"）。
#[tokio::test]
async fn a_cold_start_without_upstream_declares_the_fixture_and_stays_quiet() {
    /* 9 号端口在本地约定为"没人听"（与既有夹具同法）。 */
    let (fixture, noticed) = starts_with("http://127.0.0.1:9").await;
    assert_eq!(
        fixture,
        Some(true),
        "冷启动连不上上游时，首帧快照必须自报 `fixture: true`（否则状态栏会把夹具读数当直链）"
    );
    assert!(
        !noticed,
        "冷启动没走过真链 ⇒ 不得发「连续不可达」提示（那是另一条路的信号）"
    );
}

/// 反向：上游可达 ⇒ 首帧快照**不得**带 `fixture`（否则 `[src:live]` 永远亮不起来）。
#[tokio::test]
async fn a_reachable_upstream_does_not_claim_the_fixture() {
    let url = serve_ok();
    let (fixture, noticed) = starts_with(&url).await;
    assert_eq!(
        fixture,
        Some(false),
        "上游可达时快照不得带 `fixture` 标记（状态栏据此显示 [src:live]）"
    );
    assert!(!noticed, "首帧不该有不可达提示");
}
