//! **`tools/` 清单必须覆盖目录里的每一个文件**（2026-12-13）。
//!
//! 由来：`tools/` 44 个条目里，3 个有 `--selftest`、5 个"可红但没接线"、10 个三处都没提到。
//! 这些事实只活在一次探针输出里 ⇒ 下一次就要重跑、重猜。清单落成 `tools/README.md`（事实单源），
//! 本判据守它：**目录里出现清单外的文件就红**（否则清单会悄悄过期，比没有更坏）。
//!
//! 两向：清单外的文件 ⇒ 红；清单里点了名但文件已删 ⇒ 也红（清理过的条目要一起删）。
//! 纪律：只认文件名出现在清单的表格行里（`| `name` |`），不做模糊匹配。

use std::path::Path;

fn names_in_inventory(md: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in md.lines() {
        let t = line.trim();
        if !t.starts_with("| `") {
            continue;
        }
        let rest = &t[3..];
        if let Some(end) = rest.find('`') {
            out.push(rest[..end].to_string());
        }
    }
    out
}

#[test]
fn every_file_in_tools_is_listed_and_every_listed_file_exists() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let md = std::fs::read_to_string(root.join("tools/README.md")).expect("读 tools/README.md");
    let listed = names_in_inventory(&md);
    assert!(listed.len() >= 20, "清单只解析出 {} 行 ⇒ 判据失效（不是在判「没有缺项」）", listed.len());

    let mut actual: Vec<String> = Vec::new();
    for entry in std::fs::read_dir(root.join("tools")).expect("读 tools 目录") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            continue;
        }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        if name == "README.md" {
            continue;
        }
        actual.push(name);
    }
    assert!(actual.len() >= 20, "tools/ 只读到 {} 个文件 ⇒ 判据失效", actual.len());

    let mut missing: Vec<&String> = actual.iter().filter(|n| !listed.contains(n)).collect();
    let mut stale: Vec<&String> = listed.iter().filter(|n| !actual.contains(n)).collect();
    missing.sort();
    stale.sort();
    assert!(missing.is_empty(), "tools/ 里有清单外的文件（清单过期）：{missing:?}");
    assert!(stale.is_empty(), "清单里点名但文件已不存在（该删条目）：{stale:?}");
}

/// **反样本常驻**：解析器必须认表格行、且不吃普通段落。
#[test]
fn the_inventory_parser_reads_table_rows_only() {
    let md = "| 文件 | 类别 |\n|---|---|\n| `a.js` | 门 |\n| `b.sh` | 探针 |\n\n普通段落里的 `c.py` 不算。\n";
    assert_eq!(names_in_inventory(md), vec!["a.js".to_string(), "b.sh".to_string()]);
}
