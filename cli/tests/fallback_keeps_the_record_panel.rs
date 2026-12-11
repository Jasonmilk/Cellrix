//! **上游不可达时的回落路径必须仍然有对话记录面板**（2026-12-11 实测缺口）。
//!
//! 现场：把 `live-agent` 指向一个**没有服务的端口**（上游不可达 ⇒ 走回落快照），
//! 当时的 `snapshot` 读数是
//! ```
//! Slot active nodes:
//!   chat: chat_1
//!   sidebar: tree_1
//! ```
//! ——**没有 `conversation`**。也就是说：上游一抖，屏上就只剩一个写着 `[ Dialogue ]` 的空框，
//! 记录面板整个消失，而"上游不可达"正是最需要看得见记录的时刻。
//!
//! 根因是回落 grid 与真链投影不同形：真链把右列给 `conversation`（记录），回落把它给了 `chat`（输入行）。
//!
//! 判据两向：
//! 1. 回落路径：`conversation` 槽必须存在且活动节点是 `history`（记录面板）；
//! 2. 反向：**输入区仍必须在**（把 `chat` 挤掉同样是错的——那是把"记录"换成"不能打字"）。

use std::process::Command;

/// `live-agent` 不在 `cellrix-cli` 的包里 ⇒ 单目标 `cargo test` **不会**重建它。
/// 不处理这一点，改完源码跑用例仍是旧二进制（2026-12-11 已因此吃过一次假绿）。
fn fresh_live_agent() -> std::path::PathBuf {
    let agent = std::path::Path::new(env!("CARGO_BIN_EXE_cellrix-cli")).with_file_name("live-agent");
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../live-agent/src/main.rs");
    let stale = match (std::fs::metadata(&agent), std::fs::metadata(&src)) {
        (Ok(bin), Ok(src_meta)) => match (src_meta.modified(), bin.modified()) {
            (Ok(s), Ok(b)) => s > b,
            _ => true,
        },
        _ => true,
    };
    if stale {
        let ok = std::process::Command::new(env!("CARGO"))
            .args(["build", "-q", "-p", "live-agent"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        assert!(ok, "无法构建 live-agent ⇒ 本用例**未执行**");
    }
    agent
}

fn snapshot_with_dead_upstream() -> String {
    let bin = env!("CARGO_BIN_EXE_cellrix-cli");
    let agent = fresh_live_agent();
    let out = Command::new(bin)
        .args([
            "snapshot",
            "--mode",
            "stdio",
            "--exec",
            agent.to_string_lossy().as_ref(),
            "--width",
            "120",
            "--height",
            "34",
        ])
        /* 端口关着 ⇒ 连接立刻被拒 ⇒ 走回落快照（不需要真的 anaphase）。 */
        .env("ANAPHASE_ENDPOINT", "http://127.0.0.1:59999")
        .output()
        .expect("run snapshot");
    assert!(out.status.success(), "snapshot 必须成功");
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        text.contains("Nodes:"),
        "读数必须真的跑出快照（否则本用例未执行）：\n{text}"
    );
    text
}

#[test]
fn the_fallback_chain_still_declares_the_record_panel() {
    let text = snapshot_with_dead_upstream();
    assert!(
        text.contains("conversation: history"),
        "回落路径必须把 `conversation` 槽绑到 `history`（记录面板）：\n{text}"
    );
    assert!(
        text.contains("history -> "),
        "`history` 节点必须拿到矩形（否则记录区不占位）：\n{text}"
    );
}

#[test]
fn the_fallback_chain_still_has_a_place_to_type() {
    let text = snapshot_with_dead_upstream();
    assert!(
        text.contains("chat: chat_1"),
        "回落路径必须仍有输入区（否则修好记录却打不了字）：\n{text}"
    );
}
