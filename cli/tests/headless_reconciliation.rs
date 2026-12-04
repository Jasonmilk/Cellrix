//! **M-5：界面不启动也要能判定**（`docs/PLAN-interactive-surface.md` §4 / 定位 1–2）。
//!
//! owner 的定位是：生态是微服务，Cellrix 只是观察窗口之一。⇒ **界面关掉，判据必须仍然成立**。
//! 这条测试全程不建 TUI、不分配 PTY：只让 CLI 在**离屏**渲染一份快照并自证两个画家的哈希一致。
//!
//! 判据本体：`snapshot --slice-file` 的输出里
//!   ① `two_painters_agree = true`（两套画家对同一状态给出同一网格）
//!   ② 两个 `grid_hash(...)` **逐字相等**（不能只看布尔，布尔可能是常量）
//!   ③ 进程在**没有 TTY** 的情况下以 0 退出（stdout 是管道）
//!
//! 反样本：如果哪天判定必须靠界面（例如只能从 TUI 读状态），这条测试就拿不到哈希而失败。

use std::process::Command;

#[test]
fn the_grid_can_be_judged_without_any_terminal() {
    let bin = env!("CARGO_BIN_EXE_cellrix-cli");
    let dir = std::env::temp_dir().join("cellrix-headless-m5");
    std::fs::create_dir_all(&dir).unwrap();
    let slice = dir.join("one.json");
    std::fs::write(
        &slice,
        r#"[{"period_id":"p-headless","job_id":"headless","first_ts":"00:01","last_ts":"00:09","count":2}]"#,
    )
    .unwrap();

    // 注意：`Command::output()` 给的是**管道**，没有 TTY —— 这正是"界面不启动"的情形。
    let out = Command::new(bin)
        .args([
            "snapshot",
            "--mode",
            "stdio",
            "--slice-file",
            slice.to_string_lossy().as_ref(),
        ])
        .output()
        .expect("run cellrix-cli snapshot");

    assert!(
        out.status.success(),
        "离屏快照必须成功（无 TTY 也一样）：{:?} / {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout).to_string();

    assert!(
        text.contains("two_painters_agree = true"),
        "两套画家必须对同一状态给出一致网格：{text}"
    );
    let hashes: Vec<&str> = text
        .lines()
        .filter(|l| l.contains("grid_hash("))
        .collect();
    assert_eq!(hashes.len(), 2, "应有两行 grid_hash（paint_a / paint_b）：{text}");
    let a = hashes[0].split('=').nth(1).map(str::trim);
    let b = hashes[1].split('=').nth(1).map(str::trim);
    assert!(a.is_some() && a == b, "两个哈希必须逐字相等（不能只看布尔）：{a:?} vs {b:?}");
}
