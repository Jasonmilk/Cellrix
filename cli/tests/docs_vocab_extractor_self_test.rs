//! **抽取器的变异自证**（2026-12-11）——接门前必须过的硬前提。
//!
//! 判据：在**临时树**里往文档表格塞一个代码里不存在的词 ⇒ 抽取器必须把它报进 `①a`。
//! 若抽取器漏掉注入词 ⇒ 红（那条门永远测不到真正的腐烂）。
//!
//! 反向：注入词若同时写进代码 ⇒ 不应再报（证明不是"任何词都报"）。

use std::path::PathBuf;
use std::process::Command;

fn make_tree(with_code_word: bool) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "cellrix-vocab-selftest-{}-{}",
        std::process::id(),
        with_code_word
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("docs/spec")).unwrap();
    std::fs::create_dir_all(root.join("protocol/src")).unwrap();

    // 文档：表格行里放一个**代码中没有**的词
    std::fs::write(
        root.join("docs/spec/contract.md"),
        "| 名称 | 说明 |\n|---|---|\n| `ghost_node` | 注入的假词 |\n",
    )
    .unwrap();
    let extra = if with_code_word { "    GhostNode,\n" } else { "" };
    std::fs::write(
        root.join("protocol/src/snapshot.rs"),
        format!("pub enum NodeType {{\n    TextPanel,\n{extra}}}\n"),
    )
    .unwrap();
    std::fs::write(
        root.join("protocol/src/agent_event.rs"),
        "pub enum AgentEvent {\n    Snapshot,\n}\n",
    )
    .unwrap();
    root
}

fn run(root: &PathBuf) -> String {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tools/docs_vocab_readout.py");
    let out = Command::new("python3")
        .arg(&script)
        .arg("--root")
        .arg(root)
        .output()
        .expect("必须能跑抽取器");
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

#[test]
fn an_injected_word_must_be_reported() {
    let out = run(&make_tree(false));
    assert!(
        out.contains("ghost_node"),
        "注入的假词必须被报进 ①a（否则门测不到腐烂）：\n{out}"
    );
}

#[test]
fn the_same_word_is_not_reported_when_the_code_has_it() {
    let out = run(&make_tree(true));
    assert!(
        !out.contains("'ghost_node'"),
        "代码里已存在的词不应再报为残留旧词：\n{out}"
    );
}
