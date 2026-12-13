//! **S1 必须自称是"临时桥"**（2026-12-13）。
//!
//! 风险：S1（面进 `run`、读 `chat_history`）能让对话上 Web，但它**不是终态**——
//! 终态方向是 S4（对话成为协议事实，两个只读投影读同一份快照）。若 S1 不带标记，
//! 下一轮会有人把它当结构基础继续叠，届时"临时桥"变成承重墙。
//!
//! 判据（两段，缺一即红）：
//! 1. **判据文件本身**必须写明"临时桥"、"S4"、以及**"拆除"条件**（意图声明与判据同址，不靠口头约定）；
//! 2. **任何实现了这扇面的源文件**（`cli/src` 下出现 `serve-port` 的文件）也必须同时带这两个词。
//!    实现落地那一刻，这条会自动开始管它——不需要有人记得去补。
//!
//! 变异：删掉判据文件里的字样 ⇒ 红；新增一个带 `--serve-port` 却不带标记的源文件 ⇒ 红。

use std::path::Path;

/// 纯检测器：一段源码是否**缺**临时桥标记。返回 true = 缺（应报）。
fn missing_bridge_label(src: &str) -> bool {
    /* 三个词缺一即报：`临时桥`（身份）+ `S4`（长期方向）+ `拆除`（退出条件）。
     * 只写"临时"不够——没有退出条件的临时，等于永久。 */
    !(src.contains("临时桥") && src.contains("S4") && src.contains("拆除"))
}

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

#[test]
fn s1_declares_itself_a_temporary_bridge() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");

    // ① 判据文件本身必须带标记（这是非空转的锚点：它现在就存在）
    let crit = std::fs::read_to_string(root.join("cli/tests/chat_reaches_the_browser_face.rs"))
        .expect("读 S1 判据文件");
    assert!(
        !missing_bridge_label(&crit),
        "S1 判据文件必须写明「临时桥」与「S4」（长期方向）——否则下一轮会把它当终态"
    );

    // ② 实现落地后自动被管：凡是出现 `serve-port` 的源文件，都必须带标记
    let mut files = Vec::new();
    rs_files_under(&root.join("cli/src"), &mut files);
    assert!(!files.is_empty(), "cli/src 一个文件都没扫到 ⇒ 判据失效");
    let mut offenders: Vec<String> = Vec::new();
    for f in &files {
        let src = std::fs::read_to_string(f).unwrap_or_default();
        if !src.contains("serve-port") {
            continue;
        }
        let rel = f
            .strip_prefix(&root)
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| f.display().to_string());
        if missing_bridge_label(&src) {
            offenders.push(rel);
        }
    }
    assert!(
        offenders.is_empty(),
        "这些文件实现了 S1 的面却没有自称「临时桥 / 长期方向 S4」：{offenders:?}"
    );
}

/// **反样本常驻**：检测器两向都要会响。
#[test]
fn the_bridge_label_detector_speaks_both_ways() {
    assert!(missing_bridge_label("// 面进 run"), "无标记 ⇒ 应报缺");
    assert!(missing_bridge_label("// 临时桥"), "只写临时桥、没写 S4 ⇒ 仍报缺");
    assert!(missing_bridge_label("// 长期方向 S4"), "只写 S4、没写临时桥 ⇒ 仍报缺");
    assert!(
        missing_bridge_label("// 临时桥：长期方向 S4"),
        "没有「拆除」⇒ 仍报缺（没有退出条件的临时等于永久）"
    );
    assert!(
        !missing_bridge_label("// 临时桥：长期方向 S4；满足条件即拆除"),
        "三个词都在 ⇒ 不报缺"
    );
}
