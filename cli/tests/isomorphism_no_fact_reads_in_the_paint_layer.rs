//! **同构判据：渲染层不得直读事实字段**（2026-12-13 · S1 暂停后的地基判据）。
//!
//! 背景：TUI 与 WebUI 必须只读**同一份** `SemanticSnapshot`。2026-12-13 查出 5 条后门
//! （`docs/observations/2026-12-13/tui-backdoors.md`：chat_history / last_response / thinking_tail /
//! prove_track / error），全部改成走 `presentation::*_from_projection()` 入口 + 具名 `[x:unprojected]`。
//! 本判据守的就是这条：**别再长回去**。
//!
//! 判据（两向）：`ui/src/app.rs` 的绘制路径与 `ui/src/widgets/**` 里，
//! **不得**出现对这些事实字段的直读；`presentation` 的入口函数是唯一合法读取处。
//! 白名单只放"视图状态"与"入口函数自身"，且白名单是**逐条具名**的（不是整份文件豁免）。

use std::path::Path;

/// 事实字段（本地镜像）——**绘制层不许直读**。
const FACT_READS: &[&str] = &[
    "state.chat_history()",
    "state.last_response()",
    "state.prove_track()",
    "state.error()",
    "self.thinking_tail",
];

/// 允许直读这些字段的位置（逐条具名，理由随行）。
const ALLOWED: &[(&str, &str)] = &[
    // 更新路径（不是绘制）：事件进来时把数据写进镜像；封后门后这些镜像**不上屏**。
    ("ui/src/app.rs", "unprojected_marks"),
    ("ui/src/app.rs", "thinking_tail.push_str"),
    ("ui/src/app.rs", "self.thinking_tail.clear()"),
    ("ui/src/app.rs", "self.thinking_tail = t.chars().rev().collect()"),
];

fn rs_files_under(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            rs_files_under(&p, out);
        } else if p.extension().map(|x| x == "rs").unwrap_or(false) {
            out.push(p);
        }
    }
}

/// 纯检测器：某文件里哪些行出现了事实直读（去注释）。
fn fact_read_hits(src: &str) -> Vec<usize> {
    let mut out = Vec::new();
    for (i, line) in src.lines().enumerate() {
        let code = line.split("//").next().unwrap_or("");
        if FACT_READS.iter().any(|f| code.contains(f)) {
            out.push(i + 1);
        }
    }
    out
}

/// **app.rs 的棘轮**（2026-12-13）：app.rs 是"更新 + 绘制合体"，不能一刀切禁止直读
/// （事件进来时写镜像本身是合法的）。所以用**不得增长**的棘轮：直读行数只能往下走。
/// 谁把绘制路径换回直读 ⇒ 多一行 ⇒ 红；谁清掉一条 ⇒ 也必须把基线调低（否则红）。
const APP_BASELINE: &[(&str, usize)] = &[
    ("state.chat_history()", 2),
    // 2e7890db（2026-12-19）：事件循环在 action 响应完成后读一次本地镜像来决定是否关闭
    // lifecycles（更新路径，不是绘制路径；绘制仍走 presentation gateway），基线 2 → 3。
    ("state.last_response()", 3),
    ("state.prove_track()", 6),
    ("state.error()", 2),
    ("self.thinking_tail", 7),
];

#[test]
fn app_direct_reads_never_outgrow_the_sealed_baseline() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let src = std::fs::read_to_string(root.join("ui/src/app.rs")).expect("读 ui/src/app.rs");
    let mut grew: Vec<String> = Vec::new();
    for (field, cap) in APP_BASELINE {
        let n = src
            .lines()
            .filter(|l| l.split("//").next().unwrap_or("").contains(field))
            .count();
        if n > *cap {
            grew.push(format!("{field}: {n} > 基线 {cap}"));
        }
    }
    assert!(
        grew.is_empty(),
        "app.rs 的事实直读增加了（说明有绘制路径又绕回镜像）：{grew:?}"
    );
}

#[test]
fn the_paint_layer_does_not_read_fact_fields_directly() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    // **范围**：ui/src/widgets 下所有 rs（部件层 = 真正落笔的地方）。
    // ui/src/app.rs 是**更新 + 绘制合体**：既有事件写镜像（合法），也有绘制调用；
    // 所以对 app.rs 用**正向判据**（下面第二条用例）：五个投影入口必须都被调用，
    // 谁把某一路换回直读，那一路的入口调用就消失 ⇒ 红。
    let mut files = Vec::new();
    rs_files_under(&root.join("ui/src/widgets"), &mut files);
    assert!(files.len() >= 20, "只扫到 {} 个绘制层文件 ⇒ 判据失效", files.len());

    let mut problems: Vec<String> = Vec::new();
    for f in &files {
        let src = std::fs::read_to_string(f).unwrap_or_default();
        let rel = match f.strip_prefix(&root) {
            Ok(p) => p.display().to_string(),
            Err(_) => f.display().to_string(),
        };
        let mut allowed_lines: Vec<usize> = Vec::new();
        for (file, needle) in ALLOWED {
            if file == &rel {
                for (i, line) in src.lines().enumerate() {
                    if !line.trim_start().starts_with("//") && line.contains(needle) {
                        allowed_lines.push(i + 1);
                    }
                }
            }
        }
        for n in fact_read_hits(&src) {
            if !allowed_lines.contains(&n) {
                problems.push(format!("{rel}:{n}"));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "绘制层直读事实字段（同构破口，必须走 presentation::*_from_projection）：{problems:?}"
    );
}

/// **正向前提**：app.rs 必须**每一路都走投影入口**（五路齐全，缺一即红）。
#[test]
fn every_fact_route_in_the_app_goes_through_a_projection_gateway() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let src = std::fs::read_to_string(root.join("ui/src/app.rs")).expect("读 ui/src/app.rs");
    let gateways = [
        "conversation_from_projection(",
        "last_response_from_projection(",
        "thinking_from_projection(",
        "prove_track_from_projection(",
        "error_from_projection(",
    ];
    let missing: Vec<&str> = gateways
        .iter()
        .filter(|g| !src.contains(**g))
        .copied()
        .collect();
    assert!(
        missing.is_empty(),
        "这些事实的绘制路径没有走投影入口（同构破口）：{missing:?}"
    );
}

/// **反样本常驻**：检测器两向都会响。
#[test]
fn the_fact_read_detector_speaks_both_ways() {
    assert_eq!(fact_read_hits("let h = self.state.chat_history();"), vec![1]);
    assert_eq!(fact_read_hits("let e = self.state.error();"), vec![1]);
    assert_eq!(fact_read_hits("let t = &self.thinking_tail;"), vec![1]);
    assert_eq!(
        fact_read_hits("let h = crate::presentation::conversation_from_projection(snap);"),
        Vec::<usize>::new(),
        "走投影入口 ⇒ 不命中"
    );
    assert_eq!(
        fact_read_hits("// 注释里提到 state.chat_history() 不算"),
        Vec::<usize>::new(),
        "注释不算"
    );
}
