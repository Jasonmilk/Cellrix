//! **上游"断了又回、回了又断"的端到端读数**（2026-12-11 · 钉住跨轮计数）。
//!
//! 为什么需要：`unreachable_streak` 曾经是**每轮归零的局部量** ⇒ "连续 3 次不可达 ⇒ 升级成 `✗`"
//! 永远触发不了（编译器 `value assigned is never read` 揭出来的）。修好后只钉了纯函数与结构，
//! **"跨轮累加"与"成功一次归零"这两件行为没有判据**。
//!
//! 做法：起一个**本地假上游**（只用到标准库 TCP），按脚本回：
//!   第 1 次快照 ⇒ 200（于是 `real_chain = true`）
//!   第 2/3/4 次 ⇒ 500（模拟连续抖动三轮）· 第 5 次 ⇒ 200（模拟恢复）· 再往后 ⇒ 500
//! `/v1/chat` 永远 200，吐两行 SSE（`delta` + `reply`）⇒ 每轮都能正常走完，
//! 于是每轮收尾那次 `upstream_bundle()` 的结果决定 streak。
//!
//! 判据（读事件流，**不是终端字节流** ⇒ 可以直接断言中文）：
//!   轮1 ⇒ "连续 1"（不得带 ✗）· 轮2 ⇒ "连续 2"（不得带 ✗）· 轮3 ⇒ **`✗` + 连续 3**（升级）
//!   轮4 ⇒ 这一轮收尾时上游**恢复** ⇒ **不发提示**（成功即归零）
//!   轮5 ⇒ 又断 ⇒ **回到"连续 1"**（归零真的生效，而不是继续 +1）

use std::io::{BufRead, BufReader, Read, Write};

use futures_util::StreamExt;
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use cellrix_protocol::{ActionRequest, AgentEvent, ActionResponse};
use cellrix_transport::{CapTransport, StdioTransport};

/// 一个**极简 HTTP 假上游**：一个连接一次请求，交给 `handler` 决定状态码与回包。
///
/// 为什么不引框架：这条判据要的是"链路真的按脚本走"，不是"HTTP 实现有多全"；
/// 只用标准库 ⇒ CI 里零外部依赖、端口由内核分配（`127.0.0.1:0`）。
fn serve(
    handler: Arc<dyn Fn(&str, &str) -> (&'static str, &'static str, String) + Send + Sync>,
) -> String {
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
            let mut body = vec![0u8; content_length];
            if content_length > 0 {
                let _ = reader.read_exact(&mut body);
            }
            let body = String::from_utf8_lossy(&body).to_string();
            let path = request_line.split_whitespace().nth(1).unwrap_or("/").to_string();
            let (status, ctype, payload) = handler(&path, &body);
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

/// 按调用次数决定 `/v1/agent/snapshot` 的成败（抖动脚本）。
fn spawn_fake_anaphase() -> (String, Arc<AtomicUsize>) {
    let snapshots = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&snapshots);
    let url = serve(Arc::new(move |path: &str, _body: &str| match path {
        "/v1/agent/snapshot" => {
            let n = counter.fetch_add(1, Ordering::SeqCst) + 1;
            /* 1 ⇒ 启动（real_chain 成立）· 2,3,4 ⇒ 连续失败三轮 · 5 ⇒ 恢复 · 其余 ⇒ 再断 */
            if n == 1 || n == 5 {
                (
                    "200 OK",
                    "application/json",
                    r#"{"projection":{"semantic_tree":[],"metrics":{"degraded":0}}}"#.to_string(),
                )
            } else {
                ("500 Internal Server Error", "text/plain", "boom".to_string())
            }
        }
        "/v1/sessions" => ("200 OK", "application/json", r#"{"periods":[]}"#.to_string()),
        "/v1/chat" => (
            "200 OK",
            "text/event-stream",
            "data: {\"delta\":\"ok\"}\n\ndata: {\"reply\":\"hi\",\"period_id\":\"p-degraded-001\"}\n\n".to_string(),
        ),
        _ => ("404 Not Found", "text/plain", "no".to_string()),
    }));
    (url, snapshots)
}

/// 把 1.5s 内到达的 `message_id == "system"` 文本**收集并追加**（上游不可达提示走这条流）。
///
/// 注意：**不能按条数等**（2026-12-11 实测的坑）——第一版用 `want = 已有+1`，
/// 结果每轮拿到的新提示把上一轮那份**替换**掉了，最后只看到一条。
async fn drain_system_notices(
    events: &mut (impl futures_util::Stream<Item = Result<AgentEvent, cellrix_transport::TransportError>> + Unpin),
    into: &mut Vec<String>,
    window: std::time::Duration,
) {
    let deadline = tokio::time::Instant::now() + window;
    while tokio::time::Instant::now() < deadline {
        match tokio::time::timeout(std::time::Duration::from_millis(200), events.next()).await {
            Ok(Some(Ok(AgentEvent::TextMessageContent { message_id, delta })))
                if message_id == cellrix_protocol::stream_ids::MSG_SYSTEM =>
            {
                into.push(delta);
            }
            Ok(Some(Err(e))) => panic!("事件流报错：{e}"),
            Ok(Some(Ok(_))) => continue,
            Ok(None) => return,
            Err(_) => continue,
        }
    }
}

#[tokio::test]
async fn the_streak_accumulates_across_turns_and_resets_after_recovery() {
    let (endpoint, snapshots_calls) = spawn_fake_anaphase();
    /* **地址当位置参数传**（2026-12-11 实测的隔离坑）：用 `std::env::set_var` 会让同一进程里
     * 并行跑的两个用例互相改地址 ⇒ 两个都红。`live-agent` 本来就认 argv 里的 `http…`。 */
    let bin = env!("CARGO_BIN_EXE_live-agent");
    let mut t = StdioTransport::new(bin, &["--mode".into(), "stdio".into(), endpoint.clone()])
        .await
        .expect("spawn live-agent");
    let (_manifest, mut events) = t.connect().await.expect("connect");
    assert!(
        snapshots_calls.load(Ordering::SeqCst) >= 1,
        "启动时必须取过一次快照（否则 real_chain 不成立，本用例测不到那条路）"
    );

    let mut noticed: Vec<String> = Vec::new();
    for turn in 1..=5 {
        let reply = t
            .send_action(ActionRequest {
                action_id: "send_message".into(),
                parameters: serde_json::json!({ "message": format!("第 {turn} 句") }),
                view_hash: None,
            })
            .await
            .expect("response");
        assert!(
            matches!(reply, ActionResponse::Success { .. } | ActionResponse::Failure { .. }),
            "每轮都必须有响应（否则计数的时机变了）：{reply:?}"
        );
        drain_system_notices(&mut events, &mut noticed, std::time::Duration::from_millis(1500)).await;
    }

    eprintln!("  收到的系统提示（按时间顺序）：{noticed:?}");
    assert_eq!(
        noticed.len(),
        4,
        "五轮里应当只有四句提示（第 4 轮恢复 ⇒ 不提示）：{noticed:?}"
    );
    let (n1, n2, n3, n4) = (&noticed[0], &noticed[1], &noticed[2], &noticed[3]);

    assert!(n1.contains("连续 1 轮"), "第 1 轮：{n1}");
    assert!(!n1.contains('✗'), "第 1 轮不得升级成错误：{n1}");
    assert!(n2.contains("连续 2 轮"), "第 2 轮必须累加（不能每轮归零）：{n2}");
    assert!(!n2.contains('✗'), "第 2 轮仍不该是错误：{n2}");
    assert!(n3.contains('✗') && n3.contains("连续 3 轮"), "第 3 轮必须升级：{n3}");
    assert!(
        n4.contains("连续 1 轮") && !n4.contains('✗'),
        "第 5 轮：中途恢复过一次 ⇒ 必须**归零重计**（「成功一次归零」的判据；不归零这里会是 4）：{n4}"
    );
}

/* ── **计划流一块都不进正文**（2026-12-11 · 事件流级） ──
 *
 * I.11 修的是"上游把计划当 delta 流出来时，桥不要把它当正文转发"。当时只有 `StreamGate` 的单元判据
 * （状态机对不对），**接线**没有端到端证据。这里用假上游把两种流都喂一遍：
 *   · 提示里含 `PLAN` ⇒ 上游把计划 JSON 分三块当 `delta` 吐出，收尾帧给 `reply`
 *   · 其余 ⇒ 普通答案分两块吐
 * 判据（读事件流，不是终端字节流）：
 *   ① 计划流：正文（`message_id == "stream"`）**一块都没有**；且计划 JSON 不出现在任何正文块里；
 *   ② 普通答案：**逐块**转发（≥2 块，且内容拼起来等于原文）；
 *   ③ 反样本：把闸关掉（变异）⇒ ① 会红——这一条在变异里验过。
 */
#[tokio::test]
async fn a_plan_stream_never_reaches_the_body_end_to_end() {
    let url = serve(Arc::new(|path: &str, body: &str| match path {
        "/v1/agent/snapshot" => (
            "200 OK",
            "application/json",
            r#"{"projection":{"semantic_tree":[],"metrics":{"degraded":0}}}"#.to_string(),
        ),
        "/v1/sessions" => ("200 OK", "application/json", r#"{"periods":[]}"#.to_string()),
        "/v1/chat" if body.contains("PLAN") => (
            "200 OK",
            "text/event-stream",
            /* 计划 JSON 分三块（第一块以 `{` 开头 ⇒ 闸判为计划） */
            concat!(
                "data: {\"delta\":\"{\\\"calls\\\":[\"}\n\n",
                "data: {\"delta\":\"{\\\"tool\\\":\\\"calc\\\"}\"}\n\n",
                "data: {\"delta\":\"]}\"}\n\n",
                "data: {\"reply\":\"算好了 7^9\",\"period_id\":\"p-plan-001\"}\n\n"
            )
            .to_string(),
        ),
        "/v1/chat" => (
            "200 OK",
            "text/event-stream",
            concat!(
                "data: {\"delta\":\"第一块\"}\n\n",
                "data: {\"delta\":\"第二块\"}\n\n",
                "data: {\"reply\":\"第一块第二块\",\"period_id\":\"p-answer-001\"}\n\n"
            )
            .to_string(),
        ),
        _ => ("404 Not Found", "text/plain", "no".to_string()),
    }));
    let bin = env!("CARGO_BIN_EXE_live-agent");
    let mut t = StdioTransport::new(bin, &["--mode".into(), "stdio".into(), url.clone()])
        .await
        .expect("spawn live-agent");
    let (_m, mut events) = t.connect().await.expect("connect");

    /* ① 计划流：正文块必须为空 */
    let reply = t
        .send_action(ActionRequest {
            action_id: "send_message".into(),
            parameters: serde_json::json!({ "message": "PLAN 算一下" }),
            view_hash: None,
        })
        .await
        .expect("response");
    let mut plan_body = Vec::new();
    drain_stream_deltas(&mut events, &mut plan_body, std::time::Duration::from_millis(1200)).await;
    eprintln!("  计划流 ⇒ 正文块 {plan_body:?} · 回复 {reply:?}");
    assert!(
        plan_body.is_empty(),
        "计划流的任何一块都不得进正文：{plan_body:?}"
    );
    assert!(
        matches!(&reply, ActionResponse::Success { message } if message.contains("7^9")),
        "答案必须来自收尾帧 reply：{reply:?}"
    );

    /* ② 普通答案：逐块转发 */
    let reply2 = t
        .send_action(ActionRequest {
            action_id: "send_message".into(),
            parameters: serde_json::json!({ "message": "普通一句" }),
            view_hash: None,
        })
        .await
        .expect("response");
    let mut answer_body = Vec::new();
    drain_stream_deltas(&mut events, &mut answer_body, std::time::Duration::from_millis(1200)).await;
    eprintln!("  答案流 ⇒ 正文块 {answer_body:?} · 回复 {reply2:?}");
    assert!(
        answer_body.len() >= 2,
        "普通答案必须逐块转发（攒到收尾就没有打字感）：{answer_body:?}"
    );
    assert_eq!(
        answer_body.concat(),
        "第一块第二块",
        "逐块转发的内容必须拼回原文：{answer_body:?}"
    );
}

/// 把窗口内到达的 `message_id == "stream"` 正文块**追加**到 `into`。
async fn drain_stream_deltas(
    events: &mut (impl futures_util::Stream<Item = Result<AgentEvent, cellrix_transport::TransportError>> + Unpin),
    into: &mut Vec<String>,
    window: std::time::Duration,
) {
    let deadline = tokio::time::Instant::now() + window;
    while tokio::time::Instant::now() < deadline {
        match tokio::time::timeout(std::time::Duration::from_millis(200), events.next()).await {
            Ok(Some(Ok(AgentEvent::TextMessageContent { message_id, delta })))
                if message_id == cellrix_protocol::stream_ids::MSG_STREAM =>
            {
                into.push(delta);
            }
            Ok(Some(Err(e))) => panic!("事件流报错：{e}"),
            Ok(Some(Ok(_))) => continue,
            Ok(None) => return,
            Err(_) => continue,
        }
    }
}
