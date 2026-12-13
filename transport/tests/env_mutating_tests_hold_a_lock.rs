//! **改 `std::env` 的测试必须持锁**（2026-12-12 实测的并行坑）。
//!
//! cargo 默认在**同一个测试二进制内并行跑测试**。`std::env::set_var` 是**进程级**的
//! ⇒ 同一文件里两条用例改同一个键、取值不同时，谁后写谁生效：
//! `transport/tests/uds_test.rs` 过去就是这样——一条要 `CELLRIX_HEARTBEAT_TIMEOUT=1`（看门狗预算），
//! 另一条设 5 ⇒ 前者可能拿着 5 秒的预算在跑（或反之），**时好时坏**。
//!
//! 规矩（本判据守它）：**凡在测试里 `std::env::set_var` 的文件，必须声明同一把锁并在每条用例里持有**。
//!
//! 判据两向：文件里既有 `set_var` 又有 `static … Mutex` 且每条用例里都有 `lock()`
//! ⇒ 绿；只 `set_var` 不持锁 ⇒ 红。
//! 变异真跑：把 `uds_test.rs` 里的 `lock()` 去掉 ⇒ 红。

use std::path::{Path, PathBuf};

/// **仓内所有带 `src/` 的目录**（2026-12-13）：判据的扫描范围**从真实目录推导**，不靠手写清单
/// ——手写清单在加 crate 时必漏（本轮就漏过 `live-agent` 整整一个 crate）。
fn source_crates(root: &std::path::Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(root)
        .expect("read repo root")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.join("src").is_dir())
        .filter_map(|p| p.file_name().and_then(|n| n.to_str()).map(str::to_string))
        .collect();
    out.sort();
    out
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

/// 去掉 `//` 行注释、`/* */` 块注释与字符串字面量内容（最小词法，够用即可）。
fn strip_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '/' {
            match chars.peek() {
                Some('/') => {
                    for n in chars.by_ref() {
                        if n == '\n' {
                            out.push('\n');
                            break;
                        }
                    }
                    continue;
                }
                Some('*') => {
                    chars.next();
                    let mut prev = '\0';
                    for n in chars.by_ref() {
                        if prev == '*' && n == '/' {
                            break;
                        }
                        prev = n;
                    }
                    continue;
                }
                _ => {}
            }
        }
        if c == '"' {
            /* 跳过字符串内容（转义用 `peek` 处理，避免重复可变借用）。 */
            while let Some(n) = chars.next() {
                if n == '\\' {
                    let _ = chars.next();
                    continue;
                }
                if n == '"' {
                    break;
                }
            }
            out.push_str("\"\"");
            continue;
        }
        out.push(c);
    }
    out
}

/// 某文件里所有"测试函数体"的文本片段（按行取窗，不做字节切片）。
fn test_bodies(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Option<String> = None;
    for line in src.lines() {
        let is_test_attr = line.trim_start().starts_with("#[test]")
            || line.trim_start().starts_with("#[tokio::test]");
        if is_test_attr {
            if let Some(c) = cur.take() {
                out.push(c);
            }
            cur = Some(String::new());
            continue;
        }
        if let Some(c) = cur.as_mut() {
            /* 下一个 `#[…]` 属性或文件结束之前都算这条用例的体（够用：我们不解析语法树）。 */
            if line.starts_with("#[") && !line.contains("allow(") {
                out.push(std::mem::take(c));
                cur = None;
                continue;
            }
            c.push_str(line);
            c.push('\n');
        }
    }
    if let Some(c) = cur {
        out.push(c);
    }
    out
}

/// **一条规则，两问**（2026-12-13 抽成纯函数便于自证）：
/// 这个文件**需要**持锁吗？—— 只有"同二进制里有 ≥2 条用例"时，并行互改环境才可能发生。
/// 单条用例的文件（如 `live-agent/tests/bridge_roundtrip.rs`）不要求锁。
fn needs_lock(test_count: usize, writes_env: bool) -> bool {
    writes_env && test_count >= 2
}

#[test]
fn every_file_that_sets_process_env_holds_one_lock() {
    let root = repo_root();
    let mut problems = Vec::new();
    /* **两处都要扫**（2026-12-13）：每个 crate 的 `tests` 目录之外，**库内单元测试**同样并行、
     * 同样改进程级 env（实测：`ui/src/presentation.rs` 的 22 条用例里有两条 `set_var`）。
     * 注：本注释里不能出现"星号斜杠"那个组合——会把块注释提前结束（写这段时就踩了一次）。 */
    let mut candidates: Vec<PathBuf> = Vec::new();
    let crates = source_crates(&root);
    assert!(!crates.is_empty(), "推导出的 crate 清单为空 ⇒ 判据失效");
    for crate_dir in crates.iter().map(|c| c.as_str()) {
        let tests = root.join(crate_dir).join("tests");
        if let Ok(entries) = std::fs::read_dir(&tests) {
            candidates.extend(entries.flatten().map(|e| e.path()));
        }
        let src = root.join(crate_dir).join("src");
        let mut stack = vec![src];
        while let Some(d) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&d) else { continue };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().and_then(|x| x.to_str()) == Some("rs") {
                    candidates.push(p);
                }
            }
        }
    }
    {
        for path in candidates {
            /* `src/` 里的文件只看**测试模块之后**的部分（`#[cfg(test)]` 起始）；
             * 生产代码里的 env 读不是本判据的对象。 */
            let raw = match std::fs::read_to_string(&path) {
                Ok(s) => s,
                Err(_) => continue,
            };
            let is_src = path.components().any(|c| c.as_os_str() == "src");
            let scoped = if is_src {
                match raw.find("#[cfg(test)]") {
                    Some(i) => raw.chars().skip(i).collect::<String>(),
                    None => continue,
                }
            } else {
                raw
            };
            let src = scoped;
            let src = match std::fs::read_to_string(&path) {
                Ok(s) => s,
                Err(_) => continue,
            };
            /* **先去掉注释**（2026-12-12 实测两次）：我自己的解释性**块注释**里就写着
             * `std::env::set_var`，于是判据把"说明为什么不用它"当成"用了它"。
             * 这里做一个最小的词法剥离（行注释 + 块注释 + 字符串），按**字符**扫描，不切字节。 */
            let code = strip_comments(&src);
            if !code.contains("std::env::set_var") {
                continue;
            }
            /* 只有**同二进制里有 ≥2 条用例**时才存在并行互改；单条用例的文件不要求锁。 */
            let test_count = code.matches("#[test]").count() + code.matches("#[tokio::test]").count();
            if !needs_lock(test_count, true) {
                continue;
            }
            let has_lock_decl = code.contains("Mutex::new(())");
            let bodies = test_bodies(&code);
            let unguarded: Vec<usize> = bodies
                .iter()
                .enumerate()
                .filter(|(_, b)| b.contains("std::env::set_var") && !b.contains(".lock()"))
                .map(|(i, _)| i)
                .collect();
            if !has_lock_decl || !unguarded.is_empty() {
                problems.push(format!(
                    "{}：set_var 存在但 has_lock={has_lock_decl} 无锁用例={unguarded:?}",
                    path.display()
                ));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "并行时互相改进程级 env 的用例必须持同一把锁：\n{}",
        problems.join("\n")
    );
}

/* ── **自证：切分器与阈值都真的会响**（2026-12-13） ──
 *
 * 三个部件各要一个"应该抓 / 应该不抓"的样本对，否则判据自己烂了没人知道：
 *   ① `strip_comments`：注释里的 `std::env::set_var` 不算；
 *   ② `test_bodies`：能把每条用例体切出来（用于"这条用例有没有持锁"）；
 *   ③ `needs_lock`：单条用例的文件不要求锁（`bridge_roundtrip` 就是这种）。
 */

#[test]
fn the_splitter_ignores_what_is_only_mentioned_in_comments() {
    let line_comment = "// 这里提到 std::env::set_var 只是说明\nfn f() {}\n";
    assert!(
        !strip_comments(line_comment).contains("std::env::set_var"),
        "行注释里的提及不得被当成\"用了它\""
    );
    let block_comment = "/* 说明：std::env::set_var 会让用例互相改环境 */\nfn f() {}\n";
    assert!(
        !strip_comments(block_comment).contains("std::env::set_var"),
        "块注释同理（2026-12-13 实测就在这上面错过一次）"
    );
    let real = "fn f() { std::env::set_var(\"A\", \"1\"); }\n";
    assert!(
        strip_comments(real).contains("std::env::set_var"),
        "真正的调用不得被吃掉"
    );
}

#[test]
fn the_body_splitter_finds_each_test_and_their_env_writes() {
    let src = "\
#[test]\nfn a() {\n    std::env::set_var(\"A\", \"1\");\n    let _g = LOCK.lock();\n}\n\
#[test]\nfn b() {\n    std::env::set_var(\"A\", \"2\");\n}\n";
    let bodies = test_bodies(src);
    assert_eq!(bodies.len(), 2, "两条用例都要切出来：{bodies:?}");
    assert!(bodies[0].contains(".lock()"), "第一条持锁了：{:?}", bodies[0]);
    assert!(
        !bodies[1].contains(".lock()"),
        "第二条没持锁 —— 判据必须看得到这一点：{:?}",
        bodies[1]
    );
}

#[test]
fn a_file_with_a_single_test_is_not_required_to_lock() {
    assert!(!needs_lock(1, true), "单条用例没有并行同伴 ⇒ 不要求锁");
    assert!(needs_lock(2, true), "≥2 条且改 env ⇒ 要求锁");
    assert!(!needs_lock(2, false), "不改 env ⇒ 不要求锁（否则会逼人加无用的锁）");
}
