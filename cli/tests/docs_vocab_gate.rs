//! **契约文档不得残留已删词，且必须带子集声明**（2026-12-11 · 门）。
//!
//! owner 裁定「子集声明」后接线，采用**零状态**：`①a == 0`（无残留旧词）。
//! 判据两条同时成立才绿：① `①a == 0`；② 文档含「子集声明」。
//!
//! 反样本（已在 extractor 自证里验过）：文档塞入代码没有的词 ⇒ `①a` 增加 ⇒ 红。

use std::path::PathBuf;
use std::process::Command;

#[test]
fn the_contract_document_keeps_no_retired_words_and_declares_its_subset() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let script = root.join("tools/docs_vocab_readout.py");
    let out = Command::new("python3")
        .arg(&script)
        .arg("--check")
        .arg("--root")
        .arg(&root)
        .output()
        .expect("必须能跑抽取器");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "契约文档门未过（残留旧词或缺少子集声明）：\n{text}"
    );
}
