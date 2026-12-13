//! **判据里不许空转**（2026-12-04）。
//!
//! 今天在 `transport/src/health.rs` 抓到一条 `assert!(result.total_duration_ms >= 0)`：
//! 对 `u64` 恒真，等于没有断言 —— 而编译器的 `comparison is useless due to type limits`
//! 被当成噪音读过去了。**看起来有判据比没有判据更坏**，因为它会止住"这里是不是没人管"的追问。
//!
//! 本判据只抓**精确形态**（宁缺毋滥，避免启发式门乱叫）：
//!   ① `assert!(true)` / `assert!(!false)` 这类字面恒真；
//!   ② `assert_eq!(ident, ident)` —— 左右都是**同一个单标识符**（不含调用、不含字面量）。
//! 具名局限：**抓不到**"无符号类型与 0 比较"这类需要类型信息的恒真；那类只能靠编译警告
//! （`-D warnings` 或人读）。本条不假装能覆盖它。

use std::path::{Path, PathBuf};

/// 具名例外：**判据器本身**把那些形态当字面量写在代码里（它就是用来匹配它们的）。
/// 出口条件：不适用（只要它还靠字面匹配，就必须留在名单里）；它自己被反样本那条测试盯着。
const EXEMPT: &[&str] = &["cli/tests/no_vacuous_assertions.rs"];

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
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("cli 在仓根下")
        .to_path_buf()
}

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name().map(|n| n == "target").unwrap_or(false) {
                continue;
            }
            rs_files(&p, out);
        } else if p.extension().map(|x| x == "rs").unwrap_or(false) {
            out.push(p);
        }
    }
}

/// 只看**代码**（`//` 之后是注释；本仓习惯在注释里引用这些形态说明理由）。
fn vacuous_hits(text: &str) -> Vec<(usize, String)> {
    let mut hits = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let code = line.split("//").next().unwrap_or("");
        let squashed: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        if squashed.contains("assert!(true)")
            || squashed.contains("assert!(!false)")
            || squashed.contains("assert!(false==false)")
        {
            hits.push((i + 1, code.trim().to_string()));
            continue;
        }
        // assert_eq!(ident, ident) —— 同一个单标识符
        if let Some(rest) = squashed.split("assert_eq!(").nth(1) {
            if let Some(inner) = rest.split(')').next() {
                let parts: Vec<&str> = inner.split(',').collect();
                if parts.len() == 2 {
                    let (a, b) = (parts[0], parts[1]);
                    let simple = |s: &str| {
                        !s.is_empty()
                            && s.chars().all(|c| c.is_alphanumeric() || c == '_')
                    };
                    if simple(a) && a == b {
                        hits.push((i + 1, code.trim().to_string()));
                    }
                }
            }
        }
    }
    hits
}

#[test]
fn no_vacuous_assertions_in_the_repository() {
    let root = repo_root();
    let mut files = Vec::new();
    /* 同上：范围从真实目录推导（2026-12-13）。 */
    let crates = source_crates(&root);
    assert!(!crates.is_empty(), "推导出的 crate 清单为空 ⇒ 判据失效");
    for c in &crates {
        rs_files(&root.join(c), &mut files);
    }
    assert!(!files.is_empty(), "扫描范围为空 ⇒ 判据失效");

    let mut offenders: Vec<String> = Vec::new();
    for f in &files {
        let rel = f.strip_prefix(&root).unwrap_or(f).to_string_lossy().replace('\\', "/");
        if EXEMPT.contains(&rel.as_str()) {
            continue;
        }
        let text = std::fs::read_to_string(f).unwrap_or_default();
        for (line, code) in vacuous_hits(&text) {
            offenders.push(format!("{rel}:{line} {code}"));
        }
    }
    assert!(
        offenders.is_empty(),
        "判据里不许出现恒真断言（看起来有判据比没有更坏）：\n{}",
        offenders.join("\n")
    );
}

/// 反样本常驻：判据器自己**必须会响**（否则这条测试就是它要防的那种东西）。
#[test]
fn the_checker_flags_the_shapes_it_claims_to_flag() {
    assert_eq!(vacuous_hits("assert!(true);").len(), 1);
    assert_eq!(vacuous_hits("assert!(!false);").len(), 1);
    assert_eq!(vacuous_hits("assert_eq!(value, value);").len(), 1);
    // 不该误报：带调用的、字面量的、不同标识符的
    assert_eq!(vacuous_hits("assert_eq!(f(), f());").len(), 0);
    assert_eq!(vacuous_hits("assert_eq!(a, b);").len(), 0);
    assert_eq!(vacuous_hits("assert!(x == y);").len(), 0);
    assert_eq!(vacuous_hits("// assert!(true) 只是注释").len(), 0);
}
