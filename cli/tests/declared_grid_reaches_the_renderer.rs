//! **端到端**：`snapshot` 子命令（离屏）+ 真 `mock-agent` 进程 ⇒ 声明的 grid 必须在整条路上生效。
//!
//! 与 `layout/tests/declared_grid_reaches_the_engine.rs` 分工：
//! · 那个证明"给了 manifest，引擎就会用"（进程内，永远可跑）；
//! · 这个证明"**从命令行走到引擎**这一路没把它丢掉"（需要 `mock-agent` 二进制）。
//!
//! **具名缺输入**：`cargo test --test <单个目标>` 不会构建 `mock-agent`，此时本文件打印 `NEEDS-INPUT` 并返回，
//! 不判红 —— 但**它没验任何东西**，别把这种绿读成端到端成立。整包 `cargo test` 会构建它，那时它是真跑。

use std::process::Command;

#[test]
fn the_manifest_grid_reaches_the_layout_engine_end_to_end() {
    let bin = env!("CARGO_BIN_EXE_cellrix-cli");
    let agent = std::path::Path::new(bin)
        .parent()
        .expect("target/debug")
        .join("mock-agent");
    if !agent.exists() {
        eprintln!(
            "NEEDS-INPUT: mock-agent 二进制不存在（{}）—— 单目标跑法不会构建它；本文件此轮**未验**任何东西",
            agent.display()
        );
        return;
    }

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
        assert!(text.contains(want), "整条路上必须使用声明的区域 {want}：\n{text}");
    }
    for implicit in ["main:", "bottom:"] {
        assert!(!text.contains(implicit), "整条路上不得退回隐式三槽 {implicit}：\n{text}");
    }
}
