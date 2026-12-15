//! **拆 S1 的前提：对话成为 CI-144 协议事实**（2026-12-13 重写 · 判据先行，现在红）。
//!
//! **不看的、也不要对齐的**：Helix-Mind 的内部形状（它要大改，Cellrix 不依赖它长什么样）。
//! Cellrix 只依赖**一个**边界：`cellrix_protocol::SemanticSnapshot` 里有没有 `conversation` 字段。
//! 有 ⇒ 对话是协议事实，`presentation::conversation_from_projection()` 改一处即通，
//! TUI 与 WebUI 同时点亮，S1（临时桥）可拆且行为不变。
//!
//! 判据三态（不得互相冒充）：
//! - 字段存在 ⇒ 绿（打印"可从投影读到"）；
//! - 字段不存在 ⇒ **红**（今天就是这一态：拆了 S1 就没地方读对话）；
//! - 判据器自己读不到 `snapshot.rs` ⇒ **红并说明是量具坏**（不许读成"字段不存在"）。
//!
//! 纪律：只看**协议**（Cellrix 自己的 crate），不 grep 兄弟仓。
//! 变异：往 `SemanticSnapshot` 加一个 `conversation` 字段 ⇒ 应转绿。

use std::path::Path;

/// 去注释：判据不能被注释里的字面量骗（本会话踩过 4 次）。
fn strip_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut block = 0usize;
    let mut it = src.chars().peekable();
    while let Some(c) = it.next() {
        if c == '/' && it.peek() == Some(&'*') {
            it.next();
            block += 1;
            continue;
        }
        if c == '*' && it.peek() == Some(&'/') && block > 0 {
            it.next();
            block -= 1;
            continue;
        }
        if block > 0 {
            continue;
        }
        if c == '/' && it.peek() == Some(&'/') {
            while let Some(&n) = it.peek() {
                it.next();
                if n == '\n' {
                    out.push('\n');
                    break;
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// 快照里有没有 `conversation` 字段（去注释后的代码里出现 `conversation:`）。
fn snapshot_has_conversation(snapshot_src: &str) -> bool {
    let code = strip_comments(snapshot_src);
    code.contains("conversation:")
}

#[test]
#[ignore = "拆 S1 的前提：对话成为 CI-144 协议事实。当前必红（字段不存在），红就是待办凭据"]
fn removing_s1_requires_conversation_to_be_a_protocol_fact() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let path = root.join("protocol/src/snapshot.rs");
    let src = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("判据失效（量具坏，不是产品红）：读不到 {}：{e}", path.display()));

    if snapshot_has_conversation(&src) {
        println!("OK SemanticSnapshot 有 conversation 字段 ⇒ 可从投影读对话，S1 可拆");
        return;
    }
    panic!(
        "`SemanticSnapshot` 里没有 `conversation` 字段 ⇒ 对话还不是协议事实。\n\
         现状：TUI 的五条后门已封（屏上显示 `[chat:unprojected]`），对话只能等协议字段。\n\
         提议见 `docs/decisions/S1-CI144-conversation-field-proposal.md`（字段/shape/版本/两面判据）。\n\
         ⚠️ 本判据**只看协议**，不要求 Helix-Mind 保留任何现有形状——它的内部结构可以任意重做。"
    );
}

/// **反样本常驻**：检测器两向都会响（注释里提到不算；真字段算）。
#[test]
fn the_snapshot_field_detector_speaks_both_ways() {
    assert!(snapshot_has_conversation("pub struct S { conversation: Option<Vec<C>>, }"));
    assert!(!snapshot_has_conversation("// conversation: 以后再说\npub struct S { status: String }"));
    assert!(!snapshot_has_conversation("/* conversation: 注释块里 */ pub struct S {}"));
    assert!(!snapshot_has_conversation("pub struct S { status: String }"));
}
