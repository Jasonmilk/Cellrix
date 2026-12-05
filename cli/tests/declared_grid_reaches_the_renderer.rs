//! **agent 声明的 grid 必须真的到达布局引擎**（2026-12-06 实测的两个漏传点）。
//!
//! 现场：`snapshot` 子命令传 `manifest: None`；TUI 的 `renderer.render(f, snap, None, …)` 同样丢掉了它。
//! 后果：**声明过的五区从未生效**，屏幕一直是隐式三槽（侧栏 / 主区 / 底栏），而"看起来差不多"掩盖了它。
//!
//! 判据（用**离屏**路径，不需要 TTY）：`snapshot --exec mock-agent` 的 Layout 段必须
//! ① 出现声明的区域名 `conversation` / `trajectory`；② **不出现**隐式三槽的 `main` / `bottom`。
//! 反样本：把 manifest 改回 `None` ⇒ 这两条必然失败。

use std::process::Command;

#[test]
fn the_manifest_grid_reaches_the_layout_engine() {
    let bin = env!("CARGO_BIN_EXE_cellrix-cli");
    let agent = std::path::Path::new(env!("CARGO_BIN_EXE_cellrix-cli"))
        .parent()
        .expect("target/debug")
        .join("mock-agent");
    assert!(agent.exists(), "需要 mock-agent 二进制：{}", agent.display());

    let out = Command::new(bin)
        .args([
            "snapshot", "--mode", "stdio",
            "--exec", agent.to_string_lossy().as_ref(),
            "--width", "100", "--height", "30",
        ])
        .output()
        .expect("run snapshot");
    assert!(out.status.success(), "snapshot 必须成功");
    let text = String::from_utf8_lossy(&out.stdout).to_string();

    for want in ["conversation:", "trajectory:", "sidebar:", "chat:"] {
        assert!(
            text.contains(want),
            "布局必须使用 agent 声明的区域 {want}（否则 manifest 又丢了）：\n{text}"
        );
    }
    for implicit in ["main:", "bottom:"] {
        assert!(
            !text.contains(implicit),
            "不得退回隐式三槽 {implicit}：\n{text}"
        );
    }
}
