//! **端到端判据不得直接 grep CJK 字节流**（2026-12-10）。
//!
//! **地位：投影**（不是通用源）。通用规则登记在
//! `helix-mind/docs/helixECO/capabilities.md` →「端到端断言里出现中文/文案搜索」。
//! 本仓只维护"哪些文件适用"（即 `spawn_isolated` / `cellrix_transport::pty` 的使用者），
//! 检测逻辑不在此处另立一套；通用检测器落 phyt 后（asks: `GROWTH.md#instrument-lies`），
//! 这里降级为配置 + 指针。**删掉这段指针它仍能独立工作 ⇒ 那才是第二事实源**（现在不是）。
//!
//! 由来：本会话我三次把"量具失真"当成产品缺陷。最贵的一次是拿 `out.contains("账本")` 去查
//! 真终端字节流——而 ratatui 逐格发光标移动，`账` 与 `本` 之间隔着转义序列，**面板明明在屏上**，
//! 搜索却返回 false ⇒ 我判"面板没上屏"，还追了两轮布局与渲染。
//!
//! 判据：`cli/tests/` 下的 `contains("<含 CJK>")` **一律红**。要证屏上有中文，请走
//! ① ASCII 身份标记（如 `[src:live]`），或 ② 终端模拟器还原后的屏幕文本。
//! 消息文本（断言失败时打印的话）不受限——它们不是判据输入。

use std::path::Path;

fn has_cjk(s: &str) -> bool {
    s.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
}

/// **纯检测器**（2026-12-13 抽出，便于自证）：某文件里哪些行出现了 `contains("…中文…")`。
///
/// 只认 `contains("` 后面那一段字面量——**断言失败时打印的消息不受限**（它们不是判据输入），
/// 所以 `assert!(ok, "屏上：账本")` 不算命中；而 `assert!(bar.contains("账本"))` 算。
fn cjk_search_lines(text: &str) -> Vec<usize> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let hit = line
            .split("contains(\"")
            .skip(1)
            .any(|rest| rest.split('"').next().map(has_cjk).unwrap_or(false));
        if hit {
            out.push(i + 1);
        }
    }
    out
}

#[test]
fn terminal_assertions_do_not_search_for_chinese_in_raw_bytes() {
    /* **范围跟着目录树走**（2026-12-13）：原先只扫 `cli/tests`，而 pty 用例在 `transport/tests`
     * 也有 3 个文件（`p3_bridge_pty.rs` 等）——在那里写 `contains("账本")` 原来**没人管**。
     * 这正是"手写范围必漏"第 3 次：改成扫**所有** `*\/tests`。 */
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    for entry in std::fs::read_dir(&root).expect("读仓根") {
        let d = entry.expect("entry").path().join("tests");
        if d.is_dir() {
            dirs.push(d);
        }
    }
    assert!(dirs.len() >= 2, "只扫到 {} 个 tests 目录 ⇒ 范围又漏了", dirs.len());
    let mut offenders: Vec<String> = Vec::new();
    for dir in dirs {
        let dirname = dir
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("?")
            .to_string();
        for entry in std::fs::read_dir(&dir).expect("读 tests 目录") {
            let path = entry.expect("entry").path();
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            // 本文件自己会写出这种形状做示例（含 CJK 字面），跳过。
            if name == "no_cjk_grep_in_terminal_assertions.rs" {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            /* 只查**真终端字节流**的判据：用到 pty 的文件。普通 `Command` 的 stdout 是行文本，
             * 中文不会被逐格光标切开，那条路不在此门范围（否则门会误伤，门一误伤就没人守）。 */
            if !text.contains("spawn_isolated") && !text.contains("cellrix_transport::pty") {
                continue;
            }
            for line_no in cjk_search_lines(&text) {
                offenders.push(format!("{dirname}/{name}:{line_no}"));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "端到端判据里出现 CJK 搜索（字节流会被逐格光标移动切开）：{offenders:?}"
    );
}

/// **反样本常驻**（2026-12-13）：检测器必须真的会响，也必须**不误伤**。
/// 之前只有一条"扫全仓"的用例 ⇒ 判据自己烂了没人知道（清点表里它是唯一没有自证的一条）。
#[test]
fn the_cjk_detector_flags_searches_and_spares_messages() {
    assert_eq!(cjk_search_lines("assert!(bar.contains(\"账本\"));"), vec![1], "中文搜索必须命中");
    assert!(cjk_search_lines("assert!(out.contains(\"[src:live]\"));").is_empty(), "ASCII 标记不得命中");
    assert!(
        cjk_search_lines("assert!(ok, \"屏上为：账本\");").is_empty(),
        "断言失败时打印的消息**不是判据输入**，不得命中（否则门会误伤、误伤就没人守）"
    );
    assert_eq!(
        cjk_search_lines("let a = 1;\nassert!(x.contains(\"中文\"));"),
        vec![2],
        "行号必须如实（便于定位）"
    );
}
