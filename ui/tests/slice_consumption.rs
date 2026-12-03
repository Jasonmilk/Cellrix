//! 条件 3② · 展示层消费 `slice` —— 2026-12-03 重裁授权的第一次兑现。
//!
//! 承载登记（`CONVERGENCE-M0-M7.md:123` 重裁注的登记制，逐条）：
//!   · 路径：`ui/tests/slice_consumption.rs`（**既有** `cellrix-ui` crate 内新增测试文件）
//!   · 面计数：**不变** —— 无新监听端口 / 无新 route / 无新代理 / 无新常驻进程 / 无新对外 URL
//!   · 登记位置：本文件头 + 提交说明（未新建状态文件，`HANDOFF:48`）
//!
//! 输入来源（真 slice 语义，不是名字里带 slice 的假对象）：
//! `anaphase` 的 `slice_of` / `slice_from`（`src/session_events/convergence.rs:627` / `:704`），
//! 出口为既有已登记面 `GET /v1/sessions?root=<id>`（`src/main.rs:176`）。
//! 下面的 `REAL_SLICE` 是活端点一次真实取回的**逐字截取**（前 6 条，字段未改）：
//! `curl 'http://127.0.0.1:50061/v1/sessions?root=run-78175309ad0c2285-p006ac19c53000000'`
//! 想跑全量（161 条）：`SLICE_JSON=<path> cargo test -p cellrix-ui --test slice_consumption --all-features`
//!
//! 判据（`VISION:438-442`）：① 每个切片元素 → 一个可寻址 grid 节点；② 同源双投影 diff 空；
//! ③ 注入时钟 ⇒ 必须红。后三条各带反样本，证明判据不是恒真。

use cellrix_protocol::{IntentApplier, NodeType, SemanticSnapshot};
use cellrix_ui::{grid_hash, paint_a, paint_b, paint_a_with_clock, rows};

/// 活端点真实取回的前 6 条 `periods[]`（逐字，未改字段）。
const REAL_SLICE: &str = r#"[
{"conversation_id":"run-78175309ad0c2285-p006ac19c53000000","count":195,"first_ts":"2026-10-04T00:22:43Z","gist":"S303 验证第一句","job_id":"run-78175309ad0c2285","last_ts":"2026-10-09T07:59:30Z","model":"coder-7b","name":null,"parent":null,"period_id":"run-78175309ad0c2285-p006ac19c53000000","preview":"S303 验证第一句","rejected":false,"rejection_log":[],"reply":"好的，请问有什么问题或需要我帮助的？","status":null},
{"conversation_id":"run-78175309ad0c2285-p006ac19c53000000","count":26,"first_ts":"2026-10-04T00:22:45Z","gist":null,"job_id":"run-ca0a14a490c14edf","last_ts":"2026-10-04T00:52:03Z","model":"coder-7b","name":null,"parent":"run-78175309ad0c2285-p006ac19c53000000","period_id":"run-ca0a14a490c14edf-p006ac19c55000001","preview":"S303 验证第二句","rejected":false,"rejection_log":[],"reply":"好的，请问需要我继续验证第二句吗？","status":null},
{"conversation_id":"run-78175309ad0c2285-p006ac19c53000000","count":26,"first_ts":"2026-10-04T00:26:36Z","gist":null,"job_id":"run-d46f06724ec6995e","last_ts":"2026-10-04T01:12:28Z","model":"coder-7b","name":null,"parent":"run-78175309ad0c2285-p006ac19c53000000","period_id":"run-d46f06724ec6995e-p006ac19d3c000000","preview":"S303 判据：从中间那一段继续","rejected":false,"rejection_log":[],"reply":"S303 判据：从中间那一段继续","status":null},
{"conversation_id":"run-78175309ad0c2285-p006ac19c53000000","count":25,"first_ts":"2026-10-04T00:27:19Z","gist":null,"job_id":"run-d46f06724ec6995e","last_ts":"2026-10-04T01:12:03Z","model":"coder-7b","name":null,"parent":"run-78175309ad0c2285-p006ac19c53000000","period_id":"run-d46f06724ec6995e-p006ac19d67000001","preview":"S303 判据：从中间那一段继续","rejected":false,"rejection_log":[],"reply":"no calls planned — answered directly","status":null},
{"conversation_id":"run-78175309ad0c2285-p006ac19c53000000","count":26,"first_ts":"2026-10-04T00:28:07Z","gist":null,"job_id":"run-d46f06724ec6995e","last_ts":"2026-10-04T01:12:04Z","model":"coder-7b","name":null,"parent":"run-78175309ad0c2285-p006ac19c53000000","period_id":"run-d46f06724ec6995e-p006ac19d97000002","preview":"S303 判据：从中间那一段继续","rejected":false,"rejection_log":[],"reply":"no calls planned — answered directly","status":null},
{"conversation_id":"run-78175309ad0c2285-p006ac19c53000000","count":23,"first_ts":"2026-10-04T00:28:20Z","gist":null,"job_id":"run-7603b1978c8ffece","last_ts":"2026-10-04T01:12:05Z","model":"coder-7b","name":null,"parent":"run-78175309ad0c2285-p006ac19c53000000","period_id":"run-7603b1978c8ffece-p006ac19da4000003","preview":"探针","rejected":false,"rejection_log":[],"reply":"探针","status":null}
]"#;

/// 一个切片元素在展示层关心的事实（只读切片字段，不发明）。
struct Elem {
    period_id: String,
    job_id: String,
    line: String,
}

/// `SLICE_JSON` 指到一份端点原始响应时用真实的 `periods[]`，否则用逐字截取。
fn slice() -> (Vec<Elem>, &'static str) {
    let raw = match std::env::var("SLICE_JSON") {
        Ok(p) => std::fs::read_to_string(&p).expect("SLICE_JSON must be readable"),
        Err(_) => REAL_SLICE.to_string(),
    };
    let v: serde_json::Value = serde_json::from_str(&raw).expect("slice JSON");
    let arr = v.get("periods").cloned().unwrap_or(v.clone());
    let mut out = Vec::new();
    for p in arr.as_array().expect("periods[]") {
        let s = |k: &str| p.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let n = |k: &str| p.get(k).and_then(|x| x.as_u64()).unwrap_or(0);
        out.push(Elem {
            period_id: s("period_id"),
            job_id: s("job_id"),
            line: format!(
                "{} -> {} | {}..{} · {} events · {}",
                s("period_id"),
                s("job_id"),
                s("first_ts"),
                s("last_ts"),
                n("count"),
                s("preview")
            ),
        });
    }
    let src = if std::env::var("SLICE_JSON").is_ok() { "端点原始响应（全量）" } else { "逐字截取 6 条" };
    (out, src)
}

/// 切片 → 语义快照：**每个元素一个节点，id 就是 period_id**（可寻址的根）。
fn snapshot_of(slice: &[Elem]) -> SemanticSnapshot {
    let mut snap = IntentApplier::snapshot("slice");
    for e in slice {
        let node = IntentApplier::node(
            &e.period_id,
            NodeType::TextPanel,
            &e.job_id,
            serde_json::Value::String(e.line.clone()),
        );
        IntentApplier::push_node(&mut snap, node);
    }
    IntentApplier::set_active_focus(&mut snap, slice.first().map(|e| e.period_id.clone()));
    snap
}

/// 消费前的校验：无 id / 重复 id 必须被拒（判据 ① 的反面）。
fn validate(slice: &[Elem]) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    for e in slice {
        if e.period_id.is_empty() {
            return Err("切片元素没有 period_id：无法在 grid 里寻址".into());
        }
        if !seen.insert(&e.period_id) {
            return Err(format!("period_id 重复：{}", e.period_id));
        }
    }
    Ok(())
}

#[test]
fn every_slice_element_becomes_an_addressable_grid_node() {
    let (slice, src) = slice();
    validate(&slice).expect("真切片应通过校验");
    let snap = snapshot_of(&slice);
    let core = rows(&snap);

    assert_eq!(snap.semantic_tree().len(), slice.len(), "一个元素一个节点（{src}）");
    assert_eq!(core.len(), slice.len() + 1, "首行是状态行，之后每个元素一行");
    for (node, elem) in snap.semantic_tree().iter().zip(slice.iter()) {
        assert_eq!(node.id(), elem.period_id, "节点 id 必须就是 period_id（可寻址）");
        assert!(core.iter().any(|r| r.contains(&elem.job_id)), "该元素必须出现在 grid 行里");
    }
    let grid = paint_a(&core, 200, core.len() + 1);
    // 可寻址 = 能在 grid 上指出「这个元素在第 (行, 列) 起」。
    // `rows()` 的行格式是 `{焦点标记}{label} | {body}`，id 落在 body 开头 ⇒ 列偏移 = 1 + label 长度 + 3。
    for (i, elem) in slice.iter().enumerate() {
        let col = 1 + elem.job_id.chars().count() + 3;
        let got: String = grid[i + 1].iter().skip(col).take(elem.period_id.chars().count()).collect();
        assert_eq!(got, elem.period_id, "第 {} 行第 {} 列起必须是该 period_id", i + 1, col);
    }
}

#[test]
fn same_source_two_projections_are_byte_identical() {
    let (slice, _) = slice();
    let snap = snapshot_of(&slice);
    let (r1, r2) = (rows(&snap), rows(&snap));
    assert_eq!(r1, r2, "同一 state 的两次投影必须逐行相同");
    let (a, b) = (paint_a(&r1, 200, r1.len() + 1), paint_b(&r1, 200, r1.len() + 1));
    assert_eq!(grid_hash(&a), grid_hash(&b), "两个 painter 一个核心一个 hash");
    assert_eq!(a, b, "grid diff 必须为空");
}

#[test]
fn injected_clock_turns_it_red() {
    let (slice, _) = slice();
    let core = rows(&snapshot_of(&slice));
    let clean = paint_a(&core, 200, core.len() + 1);
    let poisoned = paint_a_with_clock(&core, 200, core.len() + 1, 1_796_000_000);
    assert_ne!(grid_hash(&clean), grid_hash(&poisoned), "注入时钟必须可被检出（不只是自带状态）");
}

#[test]
fn an_element_without_an_id_is_refused() {
    let (mut slice, _) = slice();
    slice[1].period_id.clear();
    let err = validate(&slice).expect_err("无 id 必须被拒");
    assert!(err.contains("没period_id") || err.contains("period_id"), "错误必须具名：{err}");
}

#[test]
fn a_duplicate_id_is_refused() {
    let (mut slice, _) = slice();
    slice[2].period_id = slice[0].period_id.clone();
    let err = validate(&slice).expect_err("重复 id 必须被拒");
    assert!(err.contains("重复"), "错误必须具名：{err}");
}

#[test]
fn a_leaked_intermediate_row_is_detected() {
    let (slice, _) = slice();
    let mut core = rows(&snapshot_of(&slice));
    core.push("drag: 12,34 -> 56,78".into()); // 中间轨迹泄漏进 grid
    assert_ne!(core.len(), slice.len() + 1, "多出来的行必须被行数判据抓到");
}
