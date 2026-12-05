//! **调用点也必须把 manifest 递进去**（2026-12-06）：布局层判据只能证明"给了就会用"，
//! 证明不了"调用方给了"。当初的真缺陷正是**调用方写 None** —— 两处（离屏 `snapshot`、TUI 渲染）。
//!
//! 判据打在源码上（这是结构约束）：`ui/src/app.rs` 的 `renderer.render(...)` 与
//! `cli/src/main.rs` 的 `LayoutRequest` **都不得**出现 `manifest: None` / `snap, None,`。
//!
//! 反样本：任一处改回 `None` ⇒ 红。

#[test]
fn neither_call_site_drops_the_manifest() {
    let ui = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app.rs"))
        .expect("read ui/src/app.rs");
    let mut checked_ui = 0;
    for (i, line) in ui.lines().enumerate() {
        if line.trim_end().ends_with(".render(") || (line.contains(".render(") && line.contains("snap")) {
            checked_ui += 1;
            let lines: Vec<&str> = ui.lines().collect();
            let window = lines[i..(i + 3).min(lines.len())].join("\n");
            assert!(
                window.contains("Some(&self.manifest)") || window.contains("Some(&manifest)"),
                "ui/src/app.rs:{} 的渲染调用没把 manifest 递进去：\n{window}",
                i + 1
            );
        }
    }
    assert!(checked_ui >= 1, "没找到渲染调用 ⇒ 判据失效（这不等于通过）");

    let cli_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../cli/src/main.rs");
    let cli = std::fs::read_to_string(cli_path).expect("read cli/src/main.rs");
    let mut checked_cli = 0;
    for (i, line) in cli.lines().enumerate() {
        if line.trim_start().starts_with("manifest: ") {
            checked_cli += 1;
            assert!(
                !line.contains("None"),
                "cli/src/main.rs:{} 的 LayoutRequest 丢掉了 manifest：{line}",
                i + 1
            );
        }
    }
    assert!(checked_cli >= 1, "没找到 LayoutRequest 的 manifest 字段 ⇒ 判据失效");
}
