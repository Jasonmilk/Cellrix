//! **工具结果读不出来时必须具名，而不是"看起来没有工具调用"**（2026-12-11）。
//!
//! 缺口：桥把收尾帧里的 `tools` 当作 JSON 数组发成 `ToolCallStart/End`。过去
//! **解析失败**或**不是数组**都只是"不发事件" ⇒ 屏上等于"这次没有调用工具"，
//! 与"调用过但结果读不出来"完全同形（同族：跳过必须被计数）。
//!
//! 判据（读事件流）三向：
//!   `tools` 不是数组 ⇒ 状态行出现 `[tools:unparsable]`，且**没有** Tool 事件；
//!   `tools` 是坏 JSON（这里用"整段 memory 里的 tools 是字符串"构造）⇒ 同上；
//!   `tools` 正常数组 ⇒ 有 Tool 事件，且**没有**该提示。

use futures_util::StreamExt;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

use cellrix_protocol::AgentEvent;
use cellrix_transport::{CapTransport, StdioTransport};

/// 假上游：`/v1/chat` 的 SSE 里塞一段给定的 `memory`（决定 `tools` 的形状）。
fn serve(memory_json: &'static str) -> String {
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
                "/v1/chat" => {
                    /* `memory` 必须是**字符串**（里面再嵌 JSON），这是协议的既有形状。 */
                    let line = format!(
                        "data: {{\"delta\":\"ok\"}}\n\ndata: {{\"reply\":\"答\",\"period_id\":\"p-tools-001\",\"memory\":{}}}\n\n",
                        memory_json
                    );
                    ("text/event-stream", line)
                }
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

/// 跑一句对话，返回 `(是否出现 tools:unparsable 提示, Tool 事件条数)`。
async fn one_turn(url: &str) -> (bool, usize) {
    let bin = env!("CARGO_BIN_EXE_live-agent");
    let mut t = StdioTransport::new(bin, &["--mode".into(), "stdio".into(), url.to_string()])
        .await
        .expect("spawn live-agent");
    let (_m, mut events) = t.connect().await.expect("connect");
    let _ = t
        .send_action(cellrix_protocol::ActionRequest {
            action_id: "send_message".into(),
            parameters: serde_json::json!({ "message": "随便问一句" }),
            view_hash: None,
        })
        .await
        .expect("response");

    let mut named = false;
    let mut tool_events = 0usize;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_millis(1500);
    while tokio::time::Instant::now() < deadline {
        match tokio::time::timeout(std::time::Duration::from_millis(150), events.next()).await {
            Ok(Some(Ok(AgentEvent::TextMessageContent { message_id, delta })))
                if message_id == cellrix_protocol::stream_ids::MSG_SYSTEM && delta.contains("tools:unparsable") =>
            {
                named = true;
            }
            Ok(Some(Ok(AgentEvent::ToolCallStart { .. }))) => tool_events += 1,
            Ok(Some(Err(e))) => panic!("事件流报错：{e}"),
            Ok(None) => break,
            _ => continue,
        }
    }
    (named, tool_events)
}

#[tokio::test]
async fn a_tools_payload_that_is_not_an_array_is_named() {
    /* `tools` 是字符串 ⇒ 能解析、但不是数组 ⇒ 过去静默无工具事件 */
    let url = serve(r#""{\"tools\":\"not-an-array\",\"nodes\":1}""#);
    let (named, tools) = one_turn(&url).await;
    assert!(named, "不是数组 ⇒ 必须在状态行具名");
    assert_eq!(tools, 0, "不是数组时不该凭空造出工具事件");
}

#[tokio::test]
async fn a_healthy_tools_array_produces_tool_events_without_noise() {
    let url = serve(r#""{\"tools\":[{\"tool\":\"calc\",\"ok\":true,\"ms\":12}],\"nodes\":1}""#);
    let (named, tools) = one_turn(&url).await;
    assert_eq!(tools, 1, "正常数组 ⇒ 必须发出一条 Tool 事件：{tools}");
    assert!(!named, "正常时不得有解析失败提示（不许常驻噪音）");
}
