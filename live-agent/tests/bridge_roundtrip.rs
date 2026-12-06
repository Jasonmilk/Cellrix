//! 桥的端到端判据：真起 `live-agent`，用**真的 transport** 说一遍协议，发一句，等回复。
//!
//! 缺输入如实说：anaphase 不可达时打印 `NEEDS-INPUT` 并返回（"没验"不等于"通过"）。

use cellrix_protocol::ActionRequest;
use cellrix_transport::{CapTransport, StdioTransport};

/// **活链判据**：需要 anaphase + 上游模型 + Tuck（可选）。全量跑时**默认跳过**，
/// 因为 CI 里没有链 ⇒ 跑它等于让 CI 依赖外部服务（本季纪律：CI 只跑单仓可复现的东西）。
/// 手动跑：`cargo test -p live-agent --test bridge_roundtrip -- --ignored --nocapture`
#[tokio::test]
#[ignore = "live chain: anaphase + model (run with --ignored)"]
async fn a_message_round_trips_through_the_real_transport() {
    let endpoint = std::env::var("ANAPHASE_ENDPOINT").unwrap_or_else(|_| "http://127.0.0.1:50061".into());
    if reqwest::get(format!("{endpoint}/v1/health")).await.is_err() {
        eprintln!("NEEDS-INPUT: anaphase 不可达（{endpoint}）⇒ 本判据此轮**未验**任何东西");
        return;
    }
    // 云端模型一次回答常 7–15s：把等待上限调到 30s（**只影响本测试进程**）
    std::env::set_var("CELLRIX_ACTION_TIMEOUT_MS", "30000");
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
    let reply_text = match reply {
        cellrix_protocol::ActionResponse::Success { message } => {
            assert!(!message.trim().is_empty(), "回复不能是空串");
            eprintln!("  回答: {message}");
            message
        }
        other => panic!("必须成功返回：{other:?}"),
    };
    /* **不上屏推理计划**（2026-12-06 决定）：delta 是 `{"calls":[…]}` 计划，答案在 `reply` 里。
     * 判据改为"回复必须是人能读的答案，不是计划 JSON"。反样本：把 answer 选择改回 `full` ⇒ 红。 */
    let text = match reply_text.as_str() {
        t if t.trim_start().starts_with('{') => panic!("回复不得是推理计划 JSON：{t}"),
        t => t,
    };
    assert!(!text.trim().is_empty());
    let _ = &mut events;
}
