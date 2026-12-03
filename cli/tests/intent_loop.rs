//! 产品路径回归保护（2026-12-03）：闭环六判据在**真实二进制**上自动化。
//!
//! 载体登记（`CONVERGENCE:123` 重裁注）：
//!   · 路径：`cli/tests/intent_loop.rs`（既有 `cellrix-cli` crate 内新增测试文件）
//!   · 面计数：**不变**（无端口 / route / 代理 / 常驻进程 / 对外 URL）
//!   · 登记位置：本文件头 + 提交说明
//!
//! 每条判据都配了"去掉它就会红"的变异（见提交说明）：只加恒真断言不算保护。

use std::path::PathBuf;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_cellrix-cli")
}

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("cli-loop-{}-{}", std::process::id(), name));
    let _ = std::fs::remove_file(&p);
    p
}

fn write_intent(dir: &PathBuf, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    p
}

/// 跑一条意图进流（返回 stdout + 状态码）。
fn apply(stream: &PathBuf, intent: &PathBuf, period: &str, confirm: Option<&str>) -> (String, bool) {
    let mut c = Command::new(bin());
    c.args(["action", "--mode", "stdio", "--intent-file"])
        .arg(intent)
        .arg("--intent-stream")
        .arg(stream)
        .args(["--intent-period", period, "--intent-time", "2026-12-03T12:00:00Z"]);
    if let Some(spec) = confirm {
        c.arg("--intent-confirm").arg(spec);
    }
    let out = c.output().expect("run cli");
    // 错误走 stderr；两条流都收，判据看的是"说了什么"，不是"说在哪个 fd"。
    let mut text = String::from_utf8_lossy(&out.stdout).to_string();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    (text, out.status.success())
}

fn render(stream: &PathBuf, clock: Option<&str>) -> String {
    let mut c = Command::new(bin());
    c.args(["snapshot", "--mode", "stdio", "--intent-stream"])
        .arg(stream);
    if let Some(k) = clock {
        c.args(["--slice-clock", k]);
    }
    let out = c.output().expect("run cli");
    String::from_utf8_lossy(&out.stdout).to_string()
}

const INTENT: &str = r#"{"source":"n3","action":"CHANGE","value":{"to":"y"},"intent_hint":{"category":"reorder","target":"canvas","confidence":0.9}}"#;
const INTENT2: &str = r#"{"source":"n4","action":"ACTIVATE"}"#;

/* ① 追加一条 ⇒ 流 +1 行，且旧行逐字节前缀 */
#[test]
fn c1_appending_a_row_keeps_the_old_bytes_as_a_prefix() {
    let dir = std::env::temp_dir().join(format!("cli-loop-d1-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let stream = tmp("c1.jsonl");
    let i1 = write_intent(&dir, "i1.json", INTENT);
    let i2 = write_intent(&dir, "i2.json", INTENT2);
    assert!(apply(&stream, &i1, "p1", None).1);
    let before = std::fs::read(&stream).unwrap();
    assert!(apply(&stream, &i2, "p1", None).1);
    let after = std::fs::read(&stream).unwrap();
    assert!(after.starts_with(&before), "旧行必须是逐字节前缀");
    assert_eq!(after.iter().filter(|b| **b == b'\n').count(), 2);
}

/* ② 展示层读该流：两 painter 同 hash，且每行地址可指认 */
#[test]
fn c2_the_display_path_agrees_with_itself_and_every_row_is_addressable() {
    let dir = std::env::temp_dir().join(format!("cli-loop-d2-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let stream = tmp("c2.jsonl");
    apply(&stream, &write_intent(&dir, "i1.json", INTENT), "p1", None);
    apply(&stream, &write_intent(&dir, "i2.json", INTENT2), "p1", None);
    let out = render(&stream, None);
    assert!(out.contains("two_painters_agree = true"), "{out}");
    assert!(out.contains("row=1 addr=p1#0 ok=true"), "{out}");
    assert!(out.contains("row=2 addr=p1#1 ok=true"), "{out}");
}

/* ③ 确认门具名拒：rc≠0、gate=confirm、一行不写 */
#[test]
fn c3_a_named_refusal_writes_nothing() {
    let dir = std::env::temp_dir().join(format!("cli-loop-d3-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let stream = tmp("c3.jsonl");
    let i1 = write_intent(&dir, "i1.json", INTENT);
    apply(&stream, &i1, "p1", None);
    let before = std::fs::read_to_string(&stream).unwrap();
    let (_, ok) = apply(&stream, &i1, "p9", Some("reject:人没有点确认"));
    assert!(!ok, "被拒必须非零退出");
    assert_eq!(std::fs::read_to_string(&stream).unwrap(), before, "被拒不得写行");
}

/* ④ 同参幂等：第二次不写 */
#[test]
fn c4_the_same_intent_twice_appends_once() {
    let dir = std::env::temp_dir().join(format!("cli-loop-d4-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let stream = tmp("c4.jsonl");
    let i1 = write_intent(&dir, "i1.json", INTENT);
    apply(&stream, &i1, "p1", None);
    let (_, ok) = apply(&stream, &i1, "p1", None);
    assert!(ok);
    let rows = std::fs::read_to_string(&stream).unwrap().lines().count();
    assert_eq!(rows, 1, "同参第二次不得再写");
}

/* ⑤ 未知键 ⇒ 解析失败（不是被忽略） */
#[test]
fn c5_an_unknown_key_fails_the_parse() {
    let dir = std::env::temp_dir().join(format!("cli-loop-d5-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let stream = tmp("c5.jsonl");
    let bad = write_intent(&dir, "bad.json", r#"{"source":"n1","action":"CHANGE","drag_path":[[1,2]]}"#);
    let (out, ok) = apply(&stream, &bad, "p1", None);
    assert!(!ok, "未知键必须失败");
    assert!(out.contains("unknown field") || out.contains("解析失败"), "{out}");
    assert!(!stream.exists(), "解析失败不得建流");
}

/* ⑥ 注入时钟 ⇒ 展示侧 hash 必变（显式注入口） */
#[test]
fn c6_an_injected_clock_changes_the_hash() {
    let dir = std::env::temp_dir().join(format!("cli-loop-d6-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let stream = tmp("c6.jsonl");
    apply(&stream, &write_intent(&dir, "i1.json", INTENT), "p1", None);
    let clean = render(&stream, None);
    let poisoned = render(&stream, Some("1796000000"));
    let h = |s: &str| {
        s.lines()
            .find(|l| l.starts_with("grid_hash(paint_a)"))
            .map(str::to_string)
            .unwrap_or_default()
    };
    assert_ne!(h(&clean), h(&poisoned), "注入时钟必须改 hash");
}

/* ⑦ 空理由 ⇒ 具名拒，且一行不写 */
#[test]
fn c7_an_empty_refusal_reason_is_refused() {
    let dir = std::env::temp_dir().join(format!("cli-loop-d7-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let stream = tmp("c7.jsonl");
    let i1 = write_intent(&dir, "i1.json", INTENT);
    for spec in ["reject:", "reject:   "] {
        let (out, ok) = apply(&stream, &i1, "p1", Some(spec));
        assert!(!ok, "空理由必须非零退出（spec={spec:?}）");
        assert!(out.contains("不得为空"), "必须具名说理由为空（spec={spec:?}）：{out}");
        assert!(!stream.exists(), "空理由不得建流（spec={spec:?}）");
    }
}

/* ═══ M2.2：T8④「仅凭 semantic 说清形状与位置」在**产品路径**上可读 ═══ */
#[test]
fn the_display_path_states_what_an_image_intent_drew() {
    let dir = std::env::temp_dir().join(format!("cli-sem-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let img = dir.join("dot.png");
    std::fs::write(&img, [137u8, 80, 78, 71]).unwrap();
    let stream = tmp("sem.jsonl");
    let intent = write_intent(
        &dir,
        "img.json",
        &format!(
            r#"{{"source":"n2","image_ref":"{}","semantic":{{"shape":"circle","label":"canvas","bbox":[10,20,120,40]}}}}"#,
            img.display()
        ),
    );
    let (_, ok) = apply(&stream, &intent, "p1", None);
    assert!(ok, "图像意图应当能写");

    let out = {
        let o = Command::new(bin())
            .args(["snapshot", "--mode", "stdio", "--intent-stream"])
            .arg(&stream)
            .output()
            .expect("run cli");
        String::from_utf8_lossy(&o.stdout).to_string()
    };
    assert!(out.contains("Semantic (image intent)"), "必须有一段语义描述：{out}");
    assert!(out.contains("shape=circle"), "{out}");
    assert!(out.contains("label=canvas"), "{out}");
    assert!(out.contains("at=(10,20)") && out.contains("size=120x40"), "位置与尺寸必须逐字带出：{out}");
}
