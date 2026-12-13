//! **脚本必须带上限地等**（2026-12-13）。
//!
//! 由来：我上一轮把 `accept_all.sh` / `run_one_cycle.sh` 列成"该体检超时"——**实测两道都已有上限**
//! （`curl -m` 全带、等服务是 `seq 1 60` 且超时具名 `★ FAIL: anaphase 60s 内没起来`、还有
//! `trap cleanup EXIT` 杀子进程）。我的怀疑是**推演**，被实践推翻。
//! 那么该留下的不是怀疑，而是这条**防腐判据**：别让"无上限的等待"长回来。
//!
//! 判据（两向）：`tools/*.sh` 里每条 `curl` 必须带 `-m`/`--max-time`；
//! 不得出现 `while true` / `while :` 这种与外部状态无关的无限循环。

use std::path::Path;

/// 纯检测器①：哪些行的 `curl` 没带超时。
fn curls_without_timeout(text: &str) -> Vec<usize> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let code = line.split('#').next().unwrap_or("");
        let mut rest = code;
        let mut has_curl = false;
        while let Some(pos) = rest.find("curl ") {
            has_curl = true;
            rest = &rest[pos + 5..];
        }
        if has_curl && !code.contains("-m ") && !code.contains("--max-time") {
            out.push(i + 1);
        }
    }
    out
}

/// 纯检测器②：与外部状态无关的无限循环。
fn endless_loops(text: &str) -> Vec<usize> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let code = line.split('#').next().unwrap_or("");
        let t = code.trim();
        if t.starts_with("while true") || t.starts_with("while :") || t.starts_with("until false") {
            out.push(i + 1);
        }
    }
    out
}

#[test]
fn every_script_wait_has_a_ceiling() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tools");
    let mut problems: Vec<String> = Vec::new();
    let mut scanned = 0usize;
    for entry in std::fs::read_dir(&dir).expect("读 tools 目录") {
        let path = entry.expect("entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("sh") {
            continue;
        }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        scanned += 1;
        for n in curls_without_timeout(&text) {
            problems.push(format!("{name}:{n} 的 curl 没有 -m/--max-time"));
        }
        for n in endless_loops(&text) {
            problems.push(format!("{name}:{n} 出现与外部状态无关的无限循环"));
        }
    }
    assert!(scanned > 0, "tools/*.sh 一个都没扫到 ⇒ 判据失效");
    assert!(problems.is_empty(), "脚本等待必须有上限：{problems:?}");
}

/// **反样本常驻**：两个检测器都必须会响，也必须不误伤。
#[test]
fn the_detectors_flag_and_spare() {
    assert_eq!(curls_without_timeout("curl -s http://x/v1/health\n"), vec![1], "无 -m ⇒ 命中");
    assert!(curls_without_timeout("curl -s -m 3 http://x/v1/health\n").is_empty(), "-m 3 ⇒ 不命中");
    assert!(
        curls_without_timeout("curl -s --max-time 5 http://x\n").is_empty(),
        "--max-time ⇒ 不命中（两种写法都算有上限）"
    );
    assert!(curls_without_timeout("# curl -s http://x 只是注释\n").is_empty(), "注释不算");
    assert_eq!(endless_loops("while true; do sleep 1; done\n"), vec![1], "无限循环 ⇒ 命中");
    assert!(
        endless_loops("for i in $(seq 1 60); do sleep 1; done\n").is_empty(),
        "有次数的等待 ⇒ 不命中"
    );
}
