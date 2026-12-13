//! **绘制层不得自己读系统时钟**（2026-12-04）。
//!
//! 理由：画面要可重放。`grid.rs` 的画家只认传入的状态；一旦某个 widget 自己取 `SystemTime::now()`
//! 或 `Instant::now()`，同一状态画两次就不同字，而判据（视图身份）看不见这件事 —— 屏幕会「自己变」。
//! 时间不是不能显示：**它必须作为数据传进来**（`ChatEntry.ts` 就是这种形状：写的时候取值，画的时候只是字符串）。
//!
//! 已知唯一例外（具名，非永久允许）：
//!   `ui/src/widgets/security_notification.rs` —— 该模块**尚未接入产品路径**
//!   （`grep -rn SecurityEvent ui/src` 除自身与 re-export 外 0 引用），里面的 `SystemTime::now()`
//!   用于「事件创建」与「过期清理」，不在绘制函数里。
//!   出口条件：要么接入（届时必须改成注入时钟），要么按既有裁定处理该模块。**在那之前它是例外，不是许可。**

use std::path::{Path, PathBuf};

const ALLOWED: &[&str] = &["ui/src/widgets/security_notification.rs"];

const CLOCK_PATTERNS: &[&str] = &[
    "SystemTime::now",
    "Instant::now",
    "chrono::Local::now",
    "chrono::Utc::now",
    "now_hhmm(",
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("ui crate lives under the repo root")
        .to_path_buf()
}

fn rs_files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            rs_files_under(&p, out);
        } else if p.extension().map(|e| e == "rs").unwrap_or(false) {
            out.push(p);
        }
    }
}

#[test]
fn nobody_in_the_paint_layer_reads_the_clock_on_its_own() {
    let root = repo_root();
    // **范围声明（2026-12-13 量的）**：本轮量了 ui/src 里所有"构造 Line/Span"的文件：
    // widgets 目录 11 个文件 + grid.rs（24 处）+ renderer.rs（24 处）**已在范围内**；
    // app.rs 也有 21 处构造点，但它读时钟是为了**状态**（点击时间戳、心跳、思考计时），
    // 不是为了绘制 ⇒ **语义子集，有意排除**（把状态层拉进来只能靠豁免，豁免一多就没人守）。
    // 这是"哪些文件算画家"的判断，不是"哪些 crate 算扫描范围"——所以不随目录推导。
    let mut files = Vec::new();
    rs_files_under(&root.join("ui/src/widgets"), &mut files);
    /* 2026-12-13 试扩：`grid.rs` 自述是"two painters"之一 */
    rs_files_under(&root.join("ui/src/grid.rs"), &mut files);
    // 画家的两个直接入口也一并管住
    for extra in ["ui/src/renderer.rs", "ui/src/grid.rs"] {
        let p = root.join(extra);
        if p.exists() {
            files.push(p);
        }
    }

    assert!(files.len() >= 5, "只扫到 {} 个画家文件 ⇒ 判据失效", files.len());
    let mut offenders: Vec<String> = Vec::new();
    for f in &files {
        let rel = f.strip_prefix(&root).unwrap_or(f).to_string_lossy().replace('\\', "/");
        if ALLOWED.contains(&rel.as_str()) {
            continue;
        }
        let text = std::fs::read_to_string(f).unwrap_or_default();
        // 只看**代码**，注释里提到这些名字不算（本仓文档习惯直接在注释里写理由）
        for (lineno, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if CLOCK_PATTERNS.iter().any(|pat| code.contains(pat)) {
                offenders.push(format!("{rel}:{} {}", lineno + 1, code.trim()));
            }
        }
    }

    assert!(
        offenders.is_empty(),
        "绘制层自己读时钟会让「同一状态两次画不同」：时间必须作为数据传入。命中：\n{}",
        offenders.join("\n")
    );
}

/// 反样本常驻：本判据**真的会红** —— 把允许清单清空后，那个例外文件必须被点出来。
#[test]
fn the_check_actually_catches_a_clock_reader() {
    let root = repo_root();
    let target = root.join("ui/src/widgets/security_notification.rs");
    let text = std::fs::read_to_string(&target).expect("例外文件必须存在（否则清掉本例外）");
    let hit = text
        .lines()
        .map(|l| l.split("//").next().unwrap_or(""))
        .filter(|code| CLOCK_PATTERNS.iter().any(|pat| code.contains(pat)))
        .count();
    assert!(
        hit > 0,
        "反样本失效：例外文件里已经没有时钟读取了 ⇒ 把 ALLOWED 里的这条删掉"
    );
}
