//! **S1 拆除后，TUI 与浏览器都不许丢对话**（2026-12-13 · 判据先行，现在红）。
//!
//! 为什么需要这条：S1 读的是 `run` 进程内存里的"本轮对话"，**进程一关就没了**。
//! 作为临时桥这没问题；有问题的是"拆掉桥以后没人接"。本判据盯的就是"接的人存不存在"。
//!
//! **三态（不得互相冒充）**
//! - **有长期事实源** ⇒ 绿，并打印它是什么；
//! - **没有** ⇒ **红**，点名缺什么（今天就是这一态）；
//! - **兄弟仓不在场**（CI 只 checkout 本仓）⇒ `UNMEASURABLE`，打印后跳过——**不得读成绿，也不得读成红**。
//!
//! **跨仓测量的定位**：本判据只在本地三仓并列时作数（与 `doc-pointers` 那一族同口径）。
//! 它测的是**能力是否存在**，不是"某个函数签名对不对"，所以用实体与字段做证据，不做文本匹配式的模糊判断。
//!
//! 今天实测（2026-12-13，三仓并列）：
//! - anaphase = 身体：只留行动日志（工具调用/执行状态/错误/会话元数据），**不留对话正文**；
//! - helix-mind = 记忆：有 `NodeType::L3`（对话层）与 `Node`，但**没有会话实体**
//!   （`crates/helix-mind-core/src/graph.rs:11`、`:163`；`grep session` 在 core/api/storage 零命中），
//!   也**没有"对话正文写入 L3"的路径**（写 L3 的都是 sunset/digest/hibernate 这些归档方）。
//! ⇒ 结论：**今天没有长期对话事实源**，本判据必然红。

use std::path::Path;

const ANAPHASE: &str = "../anaphase-helix";
const MIND: &str = "../helix-mind";

fn read(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// **去注释**：判据最容易被"注释里提到的词"骗（本会话已 4 次）。证据必须是代码，不是散文。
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

/// 记忆层是否有"会话边界"的对话实体（证据：同时出现 `L3` 与按会话聚合所需的标识字段）。
fn memory_layer_has_conversation_entity(mind_root: &Path) -> Result<bool, String> {
    let graph = mind_root.join("crates/helix-mind-core/src/graph.rs");
    let Some(src) = read(&graph) else {
        return Err(format!("读不到 {}", graph.display()));
    };
    let has_l3 = src.contains("L3");
    // 会话边界：L3 节点上要有"属于哪个会话"的标识（session/conversation id 一类字段）
    let has_session_boundary = ["session_id", "conversation_id", "dialogue_id"]
        .iter()
        .any(|k| src.contains(k));
    Ok(has_l3 && has_session_boundary)
}

/// 身体（anaphase）是否保留对话正文（而不是只有行动日志）。
fn body_keeps_conversation(anaphase_root: &Path) -> Result<bool, String> {
    let dir = anaphase_root.join("src");
    if !dir.is_dir() {
        return Err(format!("读不到 {}", dir.display()));
    }
    /* 结构证据：会话事件流里存在**消息级**事件（人的原话 / 模型输出 / 最终答复）。
     * 这比"文件里出现 conversation 这个词"可靠得多——上一版就是这么被骗的
     * （`anaphase/src/main.rs` 的注释里有 conversation，另一个注释里有 persists ⇒ 假绿）。 */
    fn walk(dir: &Path, hits: &mut usize) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, hits);
            } else if p.extension().map(|x| x == "rs").unwrap_or(false) {
                let src = strip_comments(&read(&p).unwrap_or_default());
                for marker in ["UserMessage", "Attempt", "AssistantReply"] {
                    if src.contains(marker) {
                        *hits += 1;
                    }
                }
            }
        }
    }
    let mut hits = 0usize;
    walk(&dir, &mut hits);
    Ok(hits >= 2)
}

#[test]
#[ignore = "跨仓测量：只在三仓并列时作数；CI 单独 checkout 时恒 UNMEASURABLE"]
fn removing_s1_does_not_lose_the_conversation() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let ana = root.join(ANAPHASE);
    let mind = root.join(MIND);

    let (Ok(body_keeps), Ok(mem_has)) = (
        body_keeps_conversation(&ana),
        memory_layer_has_conversation_entity(&mind),
    ) else {
        eprintln!(
            "UNMEASURABLE: 兄弟仓不在场（需要 {} 与 {} 并列）——不是绿，也不是红",
            ANAPHASE, MIND
        );
        return;
    };

    if mem_has {
        println!("OK 记忆层有 L3 会话实体 ⇒ S1 拆除后可由此投影（正途）");
        return;
    }
    if body_keeps {
        /* 对话**没丢**，但放错层：长期事实源在身体里。按"身体不是记忆"的定位，这不算合法接住。 */
        panic!(
            "长期对话事实源只在**身体**里，记忆层还没有「对话」实体 ⇒ 不合法（身体≠记忆）。\n\
             实测：anaphase 会话事件流里有消息级事件（`UserMessage` / `Attempt` / `AssistantReply`，写入时脱敏）\n\
             ⇒ 对话正文今天确实落在身体里；而 helix-mind 只有 `NodeType::L3` 类型，**没有会话边界字段**\n\
             （`session_id`/`conversation_id` 零命中），也没有\"对话写入 L3\"的路径。\n\
             ⇒ 两条路选一：① 记忆层长出会话实体（S4 正途）；② 明确接受\"身体临时保管对话\"并写迁移条件。\n\
             在选定之前，S1 拆不得。"
        );
    }
    panic!(
        "S1 拆除后对话会丢：**两边都没有**长期事实源。\n\
         ⇒ 要拆 S1，先让记忆层长出「对话」这个实体（S4 的投影源应是记忆层，不是编排层）。"
    );
}
