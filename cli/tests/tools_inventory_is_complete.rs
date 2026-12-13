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

/// **人跑工具必须回答「谁 / 何时 / 记录什么」，且不得进 CI 常驻门**（2026-12-13）。
///
/// 由来：`可红·未接线` 曾被读成"坏掉了/该接线"。实测它们的共同点是**输入要人来准备**或
/// **产出是给人看的读数** ⇒ 正确的身份是"人跑工具 + 留痕"，不是常驻门。
/// 本判据把身份钉住：缺任一项 ⇒ 红；偷偷接进 CI/gates ⇒ 红。
#[test]
fn human_run_tools_name_someone_sometime_and_a_record() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let md = std::fs::read_to_string(root.join("tools/README.md")).expect("读 tools/README.md");
    let ci = std::fs::read_to_string(root.join(".github/workflows/ci.yml")).unwrap_or_default();
    let gates = std::fs::read_to_string(root.join("../helix-mind/tools/gates.sh")).unwrap_or_default();

    // 只取「人跑工具」那一节的表格行：| `name` | 谁 | 何时 | 记录什么 |
    let section = md
        .split("## 人跑工具")
        .nth(1)
        .expect("tools/README.md 必须有「人跑工具」一节");
    let section = section.split("## 不做清单").next().unwrap_or(section);

    let mut rows = 0usize;
    let mut problems: Vec<String> = Vec::new();
    for line in section.lines() {
        let t = line.trim();
        if !t.starts_with("| `") {
            continue;
        }
        rows += 1;
        let cols: Vec<&str> = t.trim_matches('|').split('|').map(|c| c.trim()).collect();
        let name = cols[0].trim_matches('`').to_string();
        if cols.len() < 4 {
            problems.push(format!("{name}：这一行不足 4 列"));
            continue;
        }
        for (i, label) in [(1, "谁"), (2, "何时"), (3, "记录什么")] {
            let v = cols[i];
            if v.is_empty() || v == "—" || v == "-" {
                problems.push(format!("{name}：缺「{label}」"));
            }
        }
        if ci.contains(&name) {
            problems.push(format!("{name}：出现在 CI 里 —— 人跑工具不得进常驻门"));
        }
        if gates.contains(&name) {
            problems.push(format!("{name}：出现在 gates.sh 里 —— 同上"));
        }
    }
    assert!(rows >= 5, "「人跑工具」一节只解析出 {rows} 行 ⇒ 判据失效");
    assert!(problems.is_empty(), "人跑工具的身份没写全或越界：{problems:?}");

    // 该节必须说明"非阻断"，并把留痕目的地写死（否则"跑完无痕迹"仍是常态）
    assert!(section.contains("非阻断"), "该节必须写明**非阻断**");
    assert!(
        section.contains("docs/observations/"),
        "必须写明留痕去哪儿（docs/observations/<日期>/）"
    );
}

/// **存活变异不得变成硬门**（2026-12-13）：`cellrix_mutants.py` 只允许在**元检查**失败时退出 1
/// （白名单吃掉整个维度那种），存活本身是 advisory。
///
/// 判据是**代理量**（`sys.exit(1)` 的出现次数），故意写得能被两边打红：
/// 若有人加一句 `if real: sys.exit(1)`，次数变 2 ⇒ 红；若把元检查也删了，次数变 0 ⇒ 也红。
#[test]
fn the_mutation_probe_does_not_fail_on_survivors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let src = std::fs::read_to_string(root.join("tools/cellrix_mutants.py")).expect("读变异探针");
    let n = src.matches("sys.exit(1)").count();
    assert_eq!(
        n, 1,
        "`sys.exit(1)` 出现 {n} 次：应只有 1 处（元检查：白名单吃掉整个维度）。\
         存活变异是 advisory，不得改成硬门；也不得把元检查删掉。"
    );
}
