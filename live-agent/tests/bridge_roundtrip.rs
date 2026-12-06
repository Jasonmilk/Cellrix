//! 桥的端到端判据：真起 `live-agent`，用**真的 transport** 说一遍协议，发一句，等回复。
//!
//! 缺输入如实说：anaphase 不可达时打印 `NEEDS-INPUT` 并返回（"没验"不等于"通过"）。

use cellrix_protocol::ActionRequest;
use cellrix_transport::{CapTransport, StdioTransport};

#[tokio::test]
async fn a_message_round_trips_through_the_real_transport() {
    let endpoint = std::env::var("ANAPHASE_ENDPOINT").unwrap_or_else(|_| "http://127.0.0.1:50061".into());
    if reqwest::get(format!("{endpoint}/v1/health")).await.is_err() {
        eprintln!("NEEDS-INPUT: anaphase 不可达（{endpoint}）⇒ 本判据此轮**未验**任何东西");
        return;
    }
    let bin = env!("CARGO_BIN_EXE_live-agent");
    let mut t = StdioTransport::new(bin, &["--mode".into(), "stdio".into()]).await.expect("spawn");
    let (manifest, mut events) = t.connect().await.expect("connect");
    assert_eq!(manifest.agent_name, "anaphase-live");

    let reply = t
        .send_action(ActionRequest {
            action_id: "send_message".into(),
            parameters: serde_json::json!({ "message": "用一句话说明你是谁" }),
            view_hash: None,
        })
        .await
        .expect("response");
    match reply {
        cellrix_protocol::ActionResponse::Success { message } => {
            assert!(!message.trim().is_empty(), "回复不能是空串");
            eprintln!("  回答: {message}");
        }
        other => panic!("必须成功返回：{other:?}"),
    }
    // 事件流里必须出现过流式正文（不是只有收尾）
    let mut saw_text = false;
    for _ in 0..40 {
        match tokio::time::timeout(std::time::Duration::from_millis(200), futures_util::StreamExt::next(&mut events)).await {
            Ok(Some(Ok(cellrix_protocol::AgentEvent::TextMessageContent { .. }))) => saw_text = true,
            Ok(Some(Ok(_))) => {}
            _ => break,
        }
    }
    assert!(saw_text, "流式正文必须出现在事件流里");
}
