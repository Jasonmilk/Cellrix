//! CPPC v2.2.0 第一格的正反样本：六条判据，每条都能红。
//!
//! 载体登记（`CONVERGENCE:123` 重裁注的登记制）：
//!   · 路径：`protocol/tests/physical_intent.rs`（**既有** `cellrix-protocol` crate 内新增测试文件）
//!   · 面计数：**不变**（无端口 / 无 route / 无代理 / 无常驻进程 / 无对外 URL）
//!   · 登记位置：本文件头 + 提交说明
//!
//! 一次性产物只落 `/tmp`（`std::env::temp_dir()`），跑完即弃。

use cellrix_protocol::physical_intent::{
    apply, apply_image, project, ConfirmGate, ImageIntent, IntentHint, PhysicalIntent, Refusal,
};
use std::path::PathBuf;

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("cppc-cell1-{}-{}", std::process::id(), name));
    let _ = std::fs::remove_file(&p);
    p
}

fn intent(source: &str, action: &str) -> PhysicalIntent {
    PhysicalIntent {
        source: source.into(),
        action: action.into(),
        value: serde_json::json!({"to": "x"}),
        intent_hint: Some(IntentHint { category: Some("reorder".into()), target: None, confidence: Some(0.9) }),
    }
}

/// 具名拒绝门：拒绝时带自己的名字与理由（不是静默丢弃）。
struct DenyWith(&'static str);

impl ConfirmGate for DenyWith {
    fn confirm(&self, _i: &PhysicalIntent) -> Result<(), Refusal> {
        Err(Refusal { gate: "confirm".into(), reason: self.0.into() })
    }
}

/* ───────── ① PhysicalIntent 带 source / action / value / intent_hint ───────── */

#[test]
fn an_intent_carries_the_four_fields_through_the_wire() {
    let i = intent("n3", "ACTIVATE");
    let text = serde_json::to_string(&i).expect("serialize");
    let back: PhysicalIntent = serde_json::from_str(&text).expect("deserialize");
    assert_eq!(back, i, "四个字段必须原样过线");
    assert_eq!(back.intent_hint.as_ref().unwrap().confidence, Some(0.9));
}

/* ───────── ② 确认门具名（拒绝必须有 reason） ───────── */

#[test]
fn a_refusal_names_the_gate_and_the_reason() {
    let path = tmp("refuse.jsonl");
    let err = apply(&path, "p1", &intent("n3", "ACTIVATE"), &DenyWith("人拒绝了这次拖拽")).expect_err("必须拒");
    assert_eq!(err.gate, "confirm");
    assert!(err.reason.contains("人拒绝了这次拖拽"), "理由必须逐字带出：{err:?}");
    assert!(!path.exists() || std::fs::read_to_string(&path).unwrap().trim().is_empty(), "被拒时不得落行");
}

/* ───────── ③ apply() 唯一入口 + 同参幂等 ───────── */

#[test]
fn applying_the_same_intent_twice_appends_once() {
    let path = tmp("idem.jsonl");
    let i = intent("n3", "ACTIVATE");
    let gate = cellrix_protocol::physical_intent::AllowAll;
    let a = apply(&path, "p1", &i, &gate).expect("first");
    let b = apply(&path, "p1", &i, &gate).expect("second");
    assert!(a.appended, "第一次必须写");
    assert!(!b.appended, "同参第二次不得再写：{b:?}");
    let lines = std::fs::read_to_string(&path).unwrap().lines().count();
    assert_eq!(lines, 1, "事件流里只能有一行，实得 {lines}");
}

/* ───────── ④ append-only：旧行字节不动，只加新行 ───────── */

#[test]
fn a_second_different_intent_appends_without_rewriting_the_first() {
    let path = tmp("append.jsonl");
    let gate = cellrix_protocol::physical_intent::AllowAll;
    apply(&path, "p1", &intent("n3", "ACTIVATE"), &gate).expect("first");
    let before = std::fs::read_to_string(&path).unwrap();
    apply(&path, "p1", &intent("n4", "CHANGE"), &gate).expect("second");
    let after = std::fs::read_to_string(&path).unwrap();
    assert!(after.starts_with(&before), "旧行必须逐字节是前缀（append-only）");
    assert_eq!(after.lines().count(), 2);
}

/* ───────── ⑤ 图像：0 字节，只有 image_ref + semantic ───────── */

#[test]
fn an_image_intent_carries_a_reference_not_bytes() {
    let path = tmp("image.jsonl");
    let ok = ImageIntent {
        source: "n2".into(),
        image_ref: "blob:abc".into(),
        semantic: serde_json::json!({"shape": "circle"}),
        bytes: None,
    };
    assert!(apply_image(&path, "p1", &ok).expect("image ok").appended);

    let bad = ImageIntent { bytes: Some(serde_json::json!([137, 80, 78, 71])), ..ok.clone() };
    let err = apply_image(&path, "p1", &bad).expect_err("带字节必须拒");
    assert_eq!(err.gate, "T8");
    assert!(err.reason.contains("bytes"), "理由必须指名 bytes：{err:?}");

    // image_ref 失效 ⇒ 具名缺席，不当成"没有图"
    let missing = ImageIntent { image_ref: String::new(), ..ok };
    let err2 = apply_image(&path, "p1", &missing).expect_err("空引用必须拒");
    assert!(err2.reason.contains("image_ref"), "{err2:?}");
}

/* ───────── ⑥ 可寻址 + 同源双投影 diff 空；注入时钟 ⇒ 红 ───────── */

#[test]
fn the_projection_is_addressable_and_repeatable() {
    let path = tmp("project.jsonl");
    let gate = cellrix_protocol::physical_intent::AllowAll;
    let a = apply(&path, "p1", &intent("n3", "ACTIVATE"), &gate).expect("apply");
    assert_eq!(a.id, "p1#0", "回执 id 就是地址（period#index）");

    let p1 = project(&path, None);
    let p2 = project(&path, None);
    assert_eq!(p1, p2, "同源两次投影必须逐行相同");
    assert!(p1[0].starts_with("p1#0 "), "每行以地址开头，可被指认：{p1:?}");

    // 变异：注入时钟 ⇒ 必须红（不是"自带状态"那种红）
    let poisoned = project(&path, Some(1_796_000_000));
    assert_ne!(p1, poisoned, "注入时钟后投影必须不同");
}

/* ───────── 反例 1：source 为空 ⇒ 不可寻址，必须拒 ───────── */

#[test]
fn an_intent_without_an_addressable_source_is_refused() {
    let path = tmp("nosource.jsonl");
    let mut i = intent("n3", "ACTIVATE");
    i.source.clear();
    let err = apply(&path, "p1", &i, &cellrix_protocol::physical_intent::AllowAll).expect_err("必须拒");
    assert_eq!(err.gate, "shape");
    assert!(err.reason.contains("source"), "{err:?}");
}

/* ───────── 反例 2：action 不在字典 ⇒ 必须拒（T8 同族） ───────── */

#[test]
fn an_action_outside_the_dictionary_is_refused() {
    let path = tmp("badaction.jsonl");
    let err = apply(&path, "p1", &intent("n3", "MOVE"), &cellrix_protocol::physical_intent::AllowAll)
        .expect_err("必须拒");
    assert!(err.reason.contains("action"), "{err:?}");
}

/* ───────── 反例 3：confidence 越界 ⇒ 坏数据，不是"低置信" ───────── */

#[test]
fn a_confidence_outside_zero_to_one_is_refused() {
    let path = tmp("badconf.jsonl");
    let mut i = intent("n3", "ACTIVATE");
    i.intent_hint = Some(IntentHint { category: None, target: None, confidence: Some(1.8) });
    let err = apply(&path, "p1", &i, &cellrix_protocol::physical_intent::AllowAll).expect_err("必须拒");
    assert!(err.reason.contains("confidence"), "{err:?}");
}

/* ───────── 反例 4+5：无 intent_hint 仍可写（T7① 具名降级）、中间轨迹不得进流 ───────── */

#[test]
fn no_hint_is_a_named_degradation_not_a_failure() {
    let path = tmp("nohint.jsonl");
    let mut i = intent("n3", "CHANGE");
    i.intent_hint = None;
    let a = apply(&path, "p1", &i, &cellrix_protocol::physical_intent::AllowAll).expect("无 hint 必须仍能写");
    assert!(a.appended);
    let row = std::fs::read_to_string(&path).unwrap();
    assert!(row.contains("\"hint_present\":false"), "无 hint 这件事要在行里看得见：{row}");
}

#[test]
fn an_intermediate_trace_row_is_not_written_by_apply() {
    // 中间轨迹（拖拽途经的坐标）没有字段可以承载 ⇒ 想塞进去只能自己加键，而 apply 只写固定键。
    let path = tmp("leak.jsonl");
    let mut v = serde_json::to_value(intent("n3", "SCROLL")).unwrap();
    v["drag_path"] = serde_json::json!([[1, 2], [3, 4]]);
    let i: PhysicalIntent = serde_json::from_value(v).expect("未知键应被忽略而不是炸");
    apply(&path, "p1", &i, &cellrix_protocol::physical_intent::AllowAll).expect("apply");
    let row = std::fs::read_to_string(&path).unwrap();
    assert!(!row.contains("drag_path"), "中间轨迹不得落进事件流：{row}");
    assert!(!row.contains("[1,2]") && !row.contains("1,\n"), "{row}");
}
