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

/* ── 声明节的**位置**也要判（2026-12-11 · 补 SYB 指出的半格） ──
 *
 * 过去三个字段是**全文**搜索：字段搬出声明节（搬进订正段、甚至搬进代码块）仍然绿。
 * 那正是「声明在、字段在、但不在该在的地方」——人读文档时会以为节内自足。
 * 这里在**临时树**里搬位/放空，判 `--check` 必须红；再放回节内，必须绿（反向：不永久红）。
 */

const DECL_HEADING: &str = "### 子集声明 · 机器可读字段\n";
const FIELDS_IN_SECTION: &str = "\
- covers = [\"AgentEvent\", \"NodeType\"]
- authority = \"protocol/src/snapshot.rs\"
- scope = \"core words only\"
";

fn make_check_tree(doc: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "cellrix-vocab-check-{}-{}",
        std::process::id(),
        // 每个用例的文档内容不同 ⇒ 目录名跟着**内容哈希**走，避免并行用例互相覆盖
        {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            doc.hash(&mut h);
            h.finish()
        }
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("docs/spec")).unwrap();
    std::fs::create_dir_all(root.join("protocol/src")).unwrap();
    std::fs::write(root.join("docs/spec/contract.md"), format!("# 契约\n\n{doc}")).unwrap();
    std::fs::write(
        root.join("protocol/src/snapshot.rs"),
        "pub enum NodeType {\n    TextPanel,\n}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("protocol/src/agent_event.rs"),
        "pub enum AgentEvent {\n    Snapshot,\n}\n",
    )
    .unwrap();
    root
}

fn run_check(root: &PathBuf) -> (Option<i32>, String) {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tools/docs_vocab_readout.py");
    let out = Command::new("python3")
        .arg(&script)
        .arg("--check")
        .arg("--root")
        .arg(root)
        .output()
        .expect("必须能跑抽取器");
    (
        out.status.code(),
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)),
    )
}

/// 反向（证明判据不是永久红）：三字段都在节内 ⇒ rc=0。
#[test]
fn fields_inside_the_declaration_section_pass() {
    let root = make_check_tree(&format!("{DECL_HEADING}\n{FIELDS_IN_SECTION}"));
    let (code, out) = run_check(&root);
    assert_eq!(code, Some(0), "字段在节内 ⇒ 必须绿（否则判据变成永久红）：\n{out}");
}

/// 正向（半格本体）：`scope` 被搬到**另一节** ⇒ 必须红。
#[test]
fn a_field_moved_out_of_the_declaration_section_turns_red() {
    let doc = format!(
        "{DECL_HEADING}\n- covers = [\"AgentEvent\"]\n- authority = \"protocol/src/snapshot.rs\"\n\n### 别处（搬出来的字段不该算）\n\n- scope = \"core words only\"\n"
    );
    let root = make_check_tree(&doc);
    let (code, out) = run_check(&root);
    assert_eq!(code, Some(1), "字段搬出声明节仍判绿 ⇒ 判据看不见位置：\n{out}");
    assert!(out.contains("scope"), "必须具名说缺哪个字段：\n{out}");
}

/// 空的 `covers` 不算声明（原文写「非空即可」，机器过去放行空清单）。
#[test]
fn an_empty_covers_list_turns_red() {
    let doc = format!(
        "{DECL_HEADING}\n- covers = []\n- authority = \"protocol/src/snapshot.rs\"\n- scope = \"core words only\"\n"
    );
    let root = make_check_tree(&doc);
    let (code, out) = run_check(&root);
    assert_eq!(code, Some(1), "空 covers 仍判绿 ⇒ 「非空即可」这句是空话：\n{out}");
}

/// 声明节整节消失 ⇒ 必须红（不得静默退回全文搜索）。
#[test]
fn a_missing_declaration_section_turns_red() {
    let doc = "## 子集声明\n\n- covers = [\"AgentEvent\"]\n- authority = \"protocol/src/snapshot.rs\"\n- scope = \"core words only\"\n";
    let root = make_check_tree(doc);
    let (code, out) = run_check(&root);
    assert_eq!(code, Some(1), "没有「机器可读字段」这一节 ⇒ 字段不算声明：\n{out}");
}
