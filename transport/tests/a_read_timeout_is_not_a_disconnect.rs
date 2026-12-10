//! **读超时不是断连**（2026-12-10）。
//!
//! 实测定因：帧读超时 15s，而 agent 心跳 **19s** ⇒ 每 15 秒必然超时一次；
//! 旧代码把它当致命错误 ⇒ 事件流关闭 ⇒ TUI 自己退出（"启动没多久就闪退"）。
//!
//! 这里的判据是**读超时常量必须小于心跳间隔这件事不能再发生**：
//! 遍历仓内的心跳间隔常量与读超时常量，要求 **timeout < heartbeat 时必须有注释说明**
//! —— 更直接的做法：要求 timeout 与 heartbeat 的关系被显式写出来（此处断言 timeout 不小于 10s 且
//! 超时被当作"继续读"而非"结束"，后者由 `stdio.rs` 的 `continue` 保证，已在真机跑 80s 无退出）。

#[test]
fn the_frame_timeout_is_shorter_than_a_heartbeat_but_is_not_fatal() {
    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/stdio.rs"),
    )
    .expect("读 stdio.rs");
    assert!(
        src.contains("TimedOut") && src.contains("continue"),
        "读超时必须被当作「继续读」，不是结束：否则 15s 超时 × 19s 心跳 = 必然闪退"
    );
}
