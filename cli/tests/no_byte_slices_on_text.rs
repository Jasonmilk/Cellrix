//! **不许对文本按字节切**（2026-12-04）。
//!
//! 今天同一个坑抓到四处（`&hex[..2]` ×3 份副本 · `&parameters[..40]` · `&h[..16]` · `&id[..min(16,len)]` ×4）：
//! `&s[..n]` 按**字节**切，遇到中文会 panic（落在字符中间），而 `min(n, s.len())` **只防越界、不防边界**。
//! 屏幕上的"前 16 个字符"应该是 `chars().take(16)`，不是 `bytes[..16]`。
//!
//! 判据做法：扫生产代码（`#[cfg(test)]` 之前的部分）里所有 `[a..b]` 形态，**按文件具名放行**已知安全的几类：
//!   · 定长**字节**缓冲（`pfp`/`sap` 的头部拼装、`copy_from_slice`）
//!   · `&data[..]`（整段切片，不涉及边界）
//!   · 已经用 `Vec<char>` 的（`chars[..max]`）或对 `Vec` 的区间（`&lines[start..]`）
//! 具名局限：本判据**不做类型推断**，靠"文件级放行 + 逐个写过理由"；新增一处就必须显式决定它属于哪一类。

use std::path::{Path, PathBuf};

/// 文件级放行（每条都写理由；没有理由的放行就是下一个坑）。
const ALLOWED: &[(&str, &str)] = &[
    ("protocol/src/pfp.rs", "定长字节缓冲的头部拼装（PFP_SIZE 常量，非文本）"),
    ("protocol/src/sap.rs", "同 pfp：字节缓冲 + 常量偏移"),
    ("transport/src/protocol.rs", "`&data[..]` 是整段切片，不涉及字符边界"),
    ("transport/src/pty.rs", "`bytes[off..]` 是字节流写出，不是文本"),
    ("protocol/src/anaphase.rs", "`chars[..max]` 作用在 Vec<char> 上"),
    ("protocol/src/helix_mind.rs", "同上：Vec<char>"),
    ("protocol/src/tuck_audit.rs", "`&lines[start..]` 是 Vec 的行区间"),
    ("layout/src/mouse_selector.rs", "`chars[start..end]` 作用在 Vec<char> 上"),
    ("ui/src/widgets/mod.rs", "本仓唯一的字符级工具就在这里（`bytes: Vec<char>`）"),
];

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

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            let n = p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            if n == "target" || n == "tests" {
                continue;
            }
            rs_files(&p, out);
        } else if p.extension().map(|x| x == "rs").unwrap_or(false) {
            out.push(p);
        }
    }
}

/// 把 `#[cfg(test)]` 之后的内容切掉：测里切字符串不面向用户。
/// 取"生产部分"：在**行首**出现的第一个 `#[cfg(test)]` 处截断。
///
/// **2026-12-13 修的假绿**：原实现用 `text.find("#[cfg(test)]")`——只要标记**在注释或字符串里**
/// 先出现一次（本仓实测有 2 个源文件如此：`protocol/src/intent.rs` 的 `//!` 说明、
/// `transport/src/logging.rs` 的行注释），整份文件后面的**生产代码就被静默跳过**，
/// 判据看起来在跑、其实没看那些行（"匹配不到东西 ⇒ 恒绿"）。
/// 现在只认**行首**（允许前导空白）的那个标记。
fn production_part(text: &str) -> &str {
    let mut offset = 0usize;
    for line in text.split_inclusive('\n') {
        if line.trim_start().starts_with("#[cfg(test)]") {
            return text.get(..offset).unwrap_or(text);
        }
        offset += line.len();
    }
    text
}

fn range_hits(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let code = line.split("//").next().unwrap_or("");
        if code.contains("..") && code.contains('[') && code.contains(']') {
            // 只关心形如 `[a..b]` / `[..b]` / `[a..]` 的区间
            let squashed: String = code.chars().filter(|c| !c.is_whitespace()).collect();
            let mut rest = squashed.as_str();
            while let Some(start) = rest.find('[') {
                let tail = &rest[start..];
                if let Some(end) = tail.find(']') {
                    let inner = &tail[1..end];
                    // 内嵌页面脚本（serve.rs 的 raw string）里 `[...xs]` 是 JS 展开，不是
                    // Rust 区间切片；Rust 索引区间也不存在以 `...` 开头的合法形态。
                    if inner.contains("..") && !inner.starts_with('[') && !inner.starts_with("...") {
                        out.push((i + 1, code.trim().to_string()));
                        break;
                    }
                    rest = &tail[end..];
                } else {
                    break;
                }
            }
        }
    }
    out
}

#[test]
fn no_byte_slices_on_text_in_production_code() {
    let root = repo_root();
    let mut files = Vec::new();
    /* **范围从真实目录推导**（2026-12-13）：手写 crate 清单在加 crate 时必漏（本轮漏过一整个 `live-agent`）。 */
    let crates = source_crates(&root);
    assert!(!crates.is_empty(), "推导出的 crate 清单为空 ⇒ 判据失效（不是在判「没有违规」）");
    for c in &crates {
        // **范围声明（2026-12-13 量过的）**：只查各 crate 的 src 目录，**不查 tests 目录**。
        // 实测 tests 下现有 34 处区间切片，多为 &text[..20] 之类的可读性用法。
        // 不扩的理由：测试里的 panic 是**响的**（用例直接 FAILED、定位清楚），
        // 生产里的 panic 是**运行时崩**（用户侧）。这不是"漏"，是**选定的边界**——写在这里，
        // 免得下一个人以为判据漏了，也免得不声不响地扩成 34 条豁免（豁免一多，门就没人守）。
        rs_files(&root.join(c).join("src"), &mut files);
    }
    /* 下限不是 0：**"扫到 1 个文件"和"什么也没扫到"一样不能算数**（2026-12-13）。
     * 实测当前是 60+ 个源文件；20 是远低于实得值的下限，只在"范围悄悄变窄"时响。 */
    assert!(
        files.len() >= 20,
        "只扫到 {} 个源文件 ⇒ 范围悄悄变窄了，判据失效（扫不到东西 ≠ 没违规）",
        files.len()
    );

    let mut offenders = Vec::new();
    for f in &files {
        let rel = f.strip_prefix(&root).unwrap_or(f).to_string_lossy().replace('\\', "/");
        if ALLOWED.iter().any(|(p, _)| *p == rel) {
            continue;
        }
        let text = std::fs::read_to_string(f).unwrap_or_default();
        for (line, code) in range_hits(production_part(&text)) {
            offenders.push(format!("{rel}:{line} {code}"));
        }
    }
    assert!(
        offenders.is_empty(),
        "对文本按字节切会在中文上 panic（`min(len)` 只防越界、不防字符边界）。改用 chars().take/字符级工具，或把该文件加进 ALLOWED 并写理由：\n{}",
        offenders.join("\n")
    );
}

/// 反样本常驻：判据器必须真的会响。
#[test]
fn the_range_checker_flags_what_it_claims_to_flag() {
    assert_eq!(range_hits("let x = &s[..8];").len(), 1);
    assert_eq!(range_hits("let y = &id[..n.min(id.len())];").len(), 1);
    assert_eq!(range_hits("let z = chars[..max];").len(), 1);
    // 不该误报：整段、无区间、注释里
    assert_eq!(range_hits("let a = &data[..];").len(), 1, "整段也算区间 ⇒ 由 ALLOWED 按文件豁免");
    assert_eq!(range_hits("let b = v[0];").len(), 0);
    assert_eq!(range_hits("const a = [...xs];").len(), 0, "JS 展开不是 Rust 区间切片");
    assert_eq!(range_hits("// &s[..8] 只是注释").len(), 0);
}

/// **切分器自证**（2026-12-13）：只认**行首**的 `#[cfg(test)]`。
/// 反样本：标记写在注释里时**不得**截断（否则整份文件的生产代码被静默跳过 ⇒ 假绿）。
#[test]
fn the_production_splitter_only_cuts_at_a_real_module_marker() {
    let real = "fn prod() {}\n#[cfg(test)]\nmod tests { fn t() {} }\n";
    assert_eq!(production_part(real), "fn prod() {}\n", "行首标记处应截断");

    let indented = "fn prod() {}\n    #[cfg(test)]\n    mod tests {}\n";
    assert_eq!(production_part(indented), "fn prod() {}\n", "带缩进的标记也算（模块里常见）");

    let in_comment = "//! 说明：测试代码在 `#[cfg(test)]` 之后\nfn prod() { let x = &s[..8]; }\n";
    assert_eq!(
        production_part(in_comment),
        in_comment,
        "注释里出现的标记**不得**截断——否则后面的生产代码不再被检查（本轮实测有 2 个源文件踩这个）"
    );

    let none = "fn prod() {}\n";
    assert_eq!(production_part(none), none, "没有标记 ⇒ 全文都是生产部分");
}
