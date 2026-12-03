//! CPPC v2.2.0 第一/二格的正反样本：每条判据都能红，且**每条都有变异实测**。
//!
//! 载体登记（`CONVERGENCE:123` 重裁注）：
//!   · 路径：`protocol/tests/physical_intent.rs`（既有 `cellrix-protocol` crate 内）
//!   · 面计数：**不变**（无端口 / route / 代理 / 常驻进程 / 对外 URL）
//!   · 登记位置：本文件头 + 提交说明
//!
//! 一次性产物只落 `/tmp`。

use cellrix_protocol::physical_intent::{
    apply, apply_image, degradation, interpret, project, route_priority, ConfirmGate, ImageIntent,
    IntentHint, PhysicalIntent, Refusal, Semantic,
};

fn tmp(name: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("cppc-g2-{}-{}", std::process::id(), name));
    let _ = std::fs::remove_file(&p);
    p
}

/// T7③：category 用**动作描述**，不是业务结论。
fn intent() -> PhysicalIntent {
    PhysicalIntent {
        direction: None,
        source: "n3".into(),
        action: "CHANGE".into(),
        value: serde_json::json!({"to": "y"}),
        intent_hint: Some(IntentHint {
            category: Some("drag".into()),
            target: Some("canvas".into()),
            confidence: Some(0.9),
        }),
    }
}

fn no_hint() -> PhysicalIntent {
    PhysicalIntent { intent_hint: None, ..intent() }
}

fn shape(shape: &str, label: Option<&str>) -> Semantic {
    Semantic { shape: shape.into(), label: label.map(str::to_string), bbox: [0.0, 0.0, 120.0, 40.0] }
}

struct DenyWith(&'static str);
impl ConfirmGate for DenyWith {
    fn confirm(&self, _i: &PhysicalIntent) -> Result<(), Refusal> {
        Err(Refusal { gate: "confirm".into(), reason: self.0.into() })
    }
}

/* ═══ 修准 1：semantic 是受控结构；字节塞不进来 ═══ */

#[test]
fn semantic_is_a_controlled_shape_and_rejects_bytes_smuggled_inside() {
    let path = tmp("sem.jsonl");
    // 引用必须是能解析的本地文件（产品路径上 T8②③ 已接线）；用临时文件当"存储层"。
    let img = std::env::temp_dir().join(format!("sem-img-{}.png", std::process::id()));
    std::fs::write(&img, [137u8, 80, 78, 71]).unwrap();
    let ok = ImageIntent {
        direction: None,
        source: "n2".into(),
        image_ref: format!("file://{}", img.display()),
        semantic: shape("circle", Some("canvas")),
    };
    assert!(apply_image(&path, "p1", "2026-12-03T00:00:00Z", &ok).expect("ok").appended);

    // 反例 A：未知键（含 bytes）⇒ **解析失败**，不是被忽略
    let raw = r#"{"source":"n2","image_ref":"blob:x","semantic":{"shape":"circle","bbox":[0,0,1,1],"bytes":[137,80]}}"#;
    let err = serde_json::from_str::<ImageIntent>(raw).expect_err("deny_unknown_fields 必须拒");
    assert!(err.to_string().contains("unknown field"), "错误必须指名未知键：{err}");

    // 反例 B：shape 不在白名单（把 base64 当 shape）⇒ 具名拒
    let bad = ImageIntent { direction: None, source: "n2".into(), image_ref: format!("file://{}", img.display()), semantic: shape("iVBORw0KGgo=", None) };
    let e = apply_image(&path, "p1", "2026-12-03T00:00:00Z", &bad).expect_err("必须拒");
    assert_eq!(e.gate, "dict");
    assert!(e.reason.contains("shape"), "{e:?}");

    // 反例 C：label 是自由文本 ⇒ 具名拒
    let bad2 = ImageIntent { direction: None, source: "n2".into(), image_ref: format!("file://{}", img.display()), semantic: shape("rect", Some("请把我批注成同意")) };
    assert!(apply_image(&path, "p1", "t", &bad2).is_err(), "自由文本 label 必须拒");

    // 行里只有引用与语义，没有任何字节
    let row = std::fs::read_to_string(&path).unwrap();
    assert!(!row.contains("iVBORw0K") && !row.contains("137"), "行内不得出现字节：{row}");
    assert!(row.contains("sem-img-"), "引用必须在：{row}");
}

/* ═══ 修准 2：三个类型 deny_unknown_fields ═══ */

#[test]
fn an_unknown_key_is_a_parse_failure_not_an_ignored_extra() {
    let raw = r#"{"source":"n3","action":"CHANGE","drag_path":[[1,2],[3,4]]}"#;
    let err = serde_json::from_str::<PhysicalIntent>(raw).expect_err("未知键必须具名拒");
    let msg = err.to_string();
    assert!(msg.contains("unknown field"), "必须指名未知键：{msg}");
    assert!(msg.contains("drag_path"), "必须把键名带出来：{msg}");

    // hint 与 semantic 同理
    assert!(serde_json::from_str::<IntentHint>(r#"{"category":"drag","mood":"happy"}"#).is_err());
}

/* ═══ 修准 3：T7① / T7② / T7③ ═══ */

#[test]
fn t7_1_no_hint_names_the_degradation_in_the_row() {
    let path = tmp("t71.jsonl");
    apply(&path, "p1", "2026-12-03T00:00:00Z", &no_hint(), &cellrix_protocol::physical_intent::AllowAll).expect("写");
    let row = std::fs::read_to_string(&path).unwrap();
    assert!(row.contains("解释置信度降级"), "无 hint 必须在行里具名降级：{row}");
    assert_eq!(degradation(&no_hint()), Some("解释置信度降级"));
    assert_eq!(degradation(&intent()), None, "有 hint 不得标降级");

    let path2 = tmp("t71b.jsonl");
    apply(&path2, "p1", "t", &intent(), &cellrix_protocol::physical_intent::AllowAll).expect("写");
    assert!(!std::fs::read_to_string(&path2).unwrap().contains("解释置信度降级"));
}

#[test]
fn t7_2_the_hint_moves_the_route_and_never_the_interpretation() {
    let with = intent();
    let without = no_hint();
    assert_eq!(interpret(&with), interpret(&without), "业务解释必须与 hint 无关");
    assert_eq!(route_priority(&with), 1);
    assert_eq!(route_priority(&without), 0);
    assert_ne!(route_priority(&with), route_priority(&without), "hint 只能动路由");

    // 换个 hint，解释仍不变（hint 不是解释的输入）
    let mut other = intent();
    other.intent_hint = Some(IntentHint { category: Some("scroll".into()), target: None, confidence: Some(0.2) });
    assert_eq!(interpret(&other), interpret(&without), "换 hint 也不改解释");
}

#[test]
fn t7_3_a_business_conclusion_in_the_physical_layer_is_refused() {
    let path = tmp("t73.jsonl");
    for bad in ["approve_refund", "delete_user_now", "verdict:pass"] {
        let mut i = intent();
        i.intent_hint = Some(IntentHint { category: Some(bad.into()), target: None, confidence: None });
        let e = apply(&path, "p1", "t", &i, &cellrix_protocol::physical_intent::AllowAll).expect_err("必须拒");
        assert_eq!(e.gate, "T7-3", "业务结论必须走 T7③ 具名拒：{e:?}");
        assert!(e.reason.contains("业务结论"), "{e:?}");
    }
    // 反样本：动作描述照收
    apply(&path, "p1", "t", &intent(), &cellrix_protocol::physical_intent::AllowAll).expect("动作描述必须能写");
}

/* ═══ 修准 4：两层字典白名单 ═══ */

#[test]
fn both_dictionary_layers_reject_free_text() {
    let path = tmp("dict.jsonl");
    // 第一层：action 必须是核心保留字（或两个既有动作）
    let mut i = intent();
    i.action = "please_approve".into();
    let e = apply(&path, "p1", "t", &i, &cellrix_protocol::physical_intent::AllowAll).expect_err("必须拒");
    assert_eq!(e.gate, "dict");
    // 第一层正向：12 个核心保留字里任一个都收
    for ok in ["CONTAINER", "AXIS_H", "FILL", "ACTIVATE"] {
        let mut j = intent();
        j.action = ok.into();
        apply(&path, &format!("p-{ok}"), "t", &j, &cellrix_protocol::physical_intent::AllowAll)
            .unwrap_or_else(|e| panic!("核心保留字 {ok} 应当收：{e:?}"));
    }
    // 第二层：target/label 必须在预定义符号里
    let mut k = intent();
    k.intent_hint = Some(IntentHint { category: Some("drag".into()), target: Some("请把这块挪左一点".into()), confidence: None });
    assert_eq!(apply(&path, "p2", "t", &k, &cellrix_protocol::physical_intent::AllowAll).unwrap_err().gate, "dict");
}

/* ═══ 修准 5：行里有 time（注释与结构一致） ═══ */

#[test]
fn the_row_carries_time_and_old_rows_without_it_still_parse() {
    let path = tmp("time.jsonl");
    apply(&path, "p1", "2026-12-03T01:02:03Z", &intent(), &cellrix_protocol::physical_intent::AllowAll).expect("写");
    let row = std::fs::read_to_string(&path).unwrap();
    assert!(row.contains("2026-12-03T01:02:03Z"), "time 必须落行：{row}");
    // append-only 兼容：旧行没有 time 仍可读（`#[serde(default)]`）
    let old = tmp("old.jsonl");
    std::fs::write(&old, "{\"type\":\"intent/applied\",\"period_id\":\"p0\",\"seq\":0,\"data\":{\"source\":\"n1\",\"action\":\"CHANGE\",\"value\":null,\"key\":\"k\"}}\n").unwrap();
    assert_eq!(project(&old, None).len(), 1, "旧行（无 time）必须仍可投影");
}

/* ═══ 收准 1：confidence 越界（独立判据，不混在别的测试里） ═══ */

#[test]
fn a_confidence_outside_zero_to_one_is_refused() {
    let path = tmp("conf.jsonl");
    for bad in [1.8_f64, -0.1] {
        let mut i = intent();
        i.intent_hint = Some(IntentHint { category: None, target: None, confidence: Some(bad) });
        let e = apply(&path, "p1", "t", &i, &cellrix_protocol::physical_intent::AllowAll)
            .expect_err("越界必须拒");
        assert_eq!(e.gate, "shape");
        assert!(e.reason.contains("confidence"), "{e:?}");
    }
    // 反样本：边界值内必须收（0 与 1 都是合法置信度）
    for ok in [0.0_f64, 1.0] {
        let mut j = intent();
        j.intent_hint = Some(IntentHint { category: None, target: None, confidence: Some(ok) });
        apply(&path, &format!("p-{ok}"), "t", &j, &cellrix_protocol::physical_intent::AllowAll)
            .unwrap_or_else(|e| panic!("边界值 {ok} 应当收：{e:?}"));
    }
}

/* ═══ 收准 2：第一格判据拆回独立 #[test]（断言一条不少） ═══ */

#[test]
fn c1_applying_the_same_intent_twice_appends_once() {
    let path = tmp("c1-idem.jsonl");
    let gate = cellrix_protocol::physical_intent::AllowAll;
    let a = apply(&path, "p1", "t", &intent(), &gate).expect("first");
    let b = apply(&path, "p1", "t", &intent(), &gate).expect("second");
    assert!(a.appended, "第一次必须写");
    assert!(!b.appended, "同参第二次不得再写：{b:?}");
    assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 1);
}

#[test]
fn c1_append_only_keeps_the_old_bytes_as_a_prefix() {
    let path = tmp("c1-append.jsonl");
    let gate = cellrix_protocol::physical_intent::AllowAll;
    apply(&path, "p1", "t", &intent(), &gate).expect("first");
    let before = std::fs::read_to_string(&path).unwrap();
    let mut other = intent();
    other.source = "n4".into();
    apply(&path, "p1", "t", &other, &gate).expect("second");
    let after = std::fs::read_to_string(&path).unwrap();
    assert!(after.starts_with(&before), "旧行必须逐字节是前缀");
    assert_eq!(after.lines().count(), 2);
}

#[test]
fn c1_a_refusal_names_gate_and_reason_and_writes_nothing() {
    let path = tmp("c1-refuse.jsonl");
    let err = apply(&path, "p1", "t", &intent(), &DenyWith("人拒绝了这次拖拽")).expect_err("必须拒");
    assert_eq!(err.gate, "confirm");
    assert!(err.reason.contains("人拒绝了这次拖拽"));
    assert!(!path.exists() || std::fs::read_to_string(&path).unwrap().trim().is_empty());
}

#[test]
fn c1_an_empty_source_is_refused() {
    let path = tmp("c1-nosrc.jsonl");
    let mut i = intent();
    i.source.clear();
    let e = apply(&path, "p1", "t", &i, &cellrix_protocol::physical_intent::AllowAll).expect_err("必须拒");
    assert_eq!(e.gate, "shape");
    assert!(e.reason.contains("source"));
}

#[test]
fn c1_the_projection_is_identical_twice() {
    let path = tmp("c1-proj.jsonl");
    apply(&path, "p1", "t", &intent(), &cellrix_protocol::physical_intent::AllowAll).expect("写");
    assert_eq!(project(&path, None), project(&path, None), "同源双投影 diff 空");
}

#[test]
fn c1_an_injected_clock_turns_the_projection_red() {
    let path = tmp("c1-clock.jsonl");
    apply(&path, "p1", "t", &intent(), &cellrix_protocol::physical_intent::AllowAll).expect("写");
    assert_ne!(project(&path, None), project(&path, Some(1_796_000_000)), "注入时钟必须红");
}

#[test]
fn c1_every_row_is_addressable() {
    let path = tmp("c1-addr.jsonl");
    let a = apply(&path, "p1", "t", &intent(), &cellrix_protocol::physical_intent::AllowAll).expect("写");
    assert_eq!(a.id, "p1#0", "回执 id 即地址");
    assert!(project(&path, None)[0].starts_with("p1#0 "), "投影行以地址开头");
}

/* ═══ T8②③④（2026-12-03 案 b：本地文件解析 + 具名降级） ═══ */

#[test]
fn t8_2_a_local_reference_resolves_to_metadata_not_bytes() {
    use cellrix_protocol::physical_intent::{describe, resolve_image};
    let dir = std::env::temp_dir().join(format!("t8-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let img = dir.join("dot.png");
    std::fs::write(&img, [137u8, 80, 78, 71, 0, 1, 2]).unwrap();

    let r = resolve_image(&format!("file:{}", img.display())).expect("本地引用必须可解析");
    assert_eq!(r.len, 7, "只报字节数，不带内容");
    assert_eq!(r.path, img, "解析出的就是那个文件");

    // 裸路径同样收
    assert!(resolve_image(img.to_str().unwrap()).is_ok());

    // T8③：失效必须具名 —— 不存在的文件
    let missing = dir.join("nope.png");
    let e = resolve_image(missing.to_str().unwrap()).expect_err("不存在的引用必须拒");
    assert_eq!(e.gate, "T8");
    assert!(e.reason.contains("图像引用失效"), "{e:?}");

    // 空文件也是失效（不是"空图"）
    let empty = dir.join("empty.png");
    std::fs::write(&empty, b"").unwrap();
    assert!(resolve_image(empty.to_str().unwrap()).is_err());

    // 远端引用：没有凭据面 ⇒ 具名拒，不假装能取
    for remote in ["https://example.com/a.png", "blob:abc", "s3://bucket/a.png"] {
        let e = resolve_image(remote).expect_err("远端引用必须拒");
        assert!(e.reason.contains("无凭据面"), "{remote}: {e:?}");
    }

    // T8④：仅凭 semantic 能说清形状与位置
    let d = describe(&shape("circle", Some("canvas")));
    assert!(d.contains("shape=circle") && d.contains("label=canvas") && d.contains("120x40"), "{d}");
}

#[test]
fn t8_4_describing_a_semantic_needs_no_reference_at_all() {
    use cellrix_protocol::physical_intent::describe;
    // 同一份 semantic，引用是否可解析都不影响描述 ⇒ 描述不依赖存储
    let a = describe(&shape("arrow", None));
    assert!(a.contains("shape=arrow") && a.contains("label=-"), "{a}");
}

/* ═══ 5b：`apply_image` 自己必须拒失效引用（接线判据，不是 resolve_image 的判据） ═══ */

#[test]
fn apply_image_itself_refuses_an_unresolvable_reference() {
    let path = tmp("img-wired.jsonl");
    let img = std::env::temp_dir().join(format!("wired-{}.png", std::process::id()));
    std::fs::write(&img, [1u8, 2, 3]).unwrap();

    // 正常本地引用 ⇒ 照写
    let ok = ImageIntent {
        direction: None,
        source: "n2".into(),
        image_ref: format!("file://{}", img.display()),
        semantic: shape("circle", None),
    };
    assert!(apply_image(&path, "p1", "t", &ok).expect("ok").appended);

    // 指向不存在的资源 ⇒ **apply_image 自己**必须拒（不是只在 resolve_image 里拒）
    let missing = ImageIntent {
        direction: None,
        source: "n2".into(),
        image_ref: "/tmp/definitely-not-here-9f3a.png".into(),
        semantic: shape("circle", None),
    };
    let e = apply_image(&path, "p1", "t", &missing).expect_err("失效引用必须拒");
    assert_eq!(e.gate, "T8");

    // 远端引用 ⇒ 具名拒（无凭据面）
    let remote = ImageIntent {
        direction: None,
        source: "n2".into(),
        image_ref: "blob:abc".into(),
        semantic: shape("circle", None),
    };
    assert!(apply_image(&path, "p1", "t", &remote).is_err());

    // 两次被拒都不得落行
    assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 1);
}

/* ═══ 4① 类型域标签（cppc:273）═══ */

#[test]
fn q1_direction_is_whitelisted_and_outbound_is_refused_on_the_uplink() {
    let path = tmp("kind.jsonl");
    let gate = cellrix_protocol::physical_intent::AllowAll;

    // 缺省（旧载荷不带 kind）⇒ 仍可解析、仍可写：旧行/旧载荷不受影响
    apply(&path, "p1", "t", &intent(), &gate).expect("无 kind 必须仍可写");

    // inbound 照收
    let mut inbound = intent();
    inbound.direction = Some("inbound".into());
    inbound.source = "n5".into();
    apply(&path, "p1", "t", &inbound, &gate).expect("inbound 必须收");

    // outbound 是逻辑侧下发 ⇒ 上行入口必须具名拒
    let mut outbound = intent();
    outbound.direction = Some("outbound".into());
    outbound.source = "n6".into();
    let e = apply(&path, "p1", "t", &outbound, &gate).expect_err("outbound 必须拒");
    assert_eq!(e.gate, "domain");
    assert!(e.reason.contains("inbound"), "{e:?}");

    // 白名单外的域标签 ⇒ dict 拒
    let mut weird = intent();
    weird.direction = Some("sideways".into());
    weird.source = "n7".into();
    assert_eq!(apply(&path, "p1", "t", &weird, &gate).unwrap_err().gate, "dict");

    // 被拒的两条都不得落行
    assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 2);
}

#[test]
fn q1_old_event_rows_without_a_direction_still_project() {
    let path = tmp("oldkind.jsonl");
    // 旧行：Data 里本无 kind 字段（域是 2026-12-03 才加到载荷上的，行形状未变）
    std::fs::write(&path, "{\"type\":\"intent/applied\",\"period_id\":\"p0\",\"seq\":0,\"data\":{\"source\":\"n1\",\"action\":\"CHANGE\",\"value\":null,\"key\":\"k\"}}\n").unwrap();
    assert_eq!(project(&path, None).len(), 1, "旧行仍可 project()");
    // 旧载荷（不带 kind）仍可解析
    let v: PhysicalIntent = serde_json::from_str(r#"{"source":"n1","action":"CHANGE"}"#).expect("旧载荷可解析");
    assert_eq!(v.direction, None);
}
