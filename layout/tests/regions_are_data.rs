//! **S6 / M-2：区域是数据，不是代码**（`docs/PLAN-interactive-surface.md` §3 S6）。
//!
//! 先取读数再动手：协议里**早就有**显式网格契约——
//! `LayoutHints.grid: Option<GridDefinition>`（`protocol/src/manifest.rs:38-60`），
//! `GridSlot { id, constraint: Percentage|FixedLines|Min }`；布局引擎也**早就有**显式路径
//! `LayoutSpec::Explicit(grid)` + `build_slots_from_grid`（`layout/src/layout_engine.rs:258`）。
//!
//! ⇒ 所以「五区」不需要发明新契约：**加一个区域 = 往数据里加一个 `GridSlot`**。
//! 反样本：同样的代码只声明 4 个 ⇒ 必须只得到 4 个（证明读的是数据，不是常量）。
//!
//! 具名局限：只证**布局层**由数据决定；**让 agent 真发这份数据**属 M-2 另一半（改 manifest 产出方 ⇒ ②）。

use cellrix_layout::{LayoutEngine, LayoutRequest};
use cellrix_layout::LayoutConfig;
use cellrix_protocol::SlotConstraint;
use cellrix_protocol::{CapabilityManifest, GridDefinition, GridSlot, LayoutHints, SemanticSnapshot};

fn slots_for(rows: Vec<(&str, SlotConstraint)>) -> Vec<(String, cellrix_layout::LayoutRect)> {
    let mut engine = LayoutEngine::new();
    let hints = LayoutHints {
        preferred_panels: vec![],
        grid: Some(GridDefinition {
            rows: rows
                .into_iter()
                .map(|(id, constraint)| GridSlot { id: id.to_string(), constraint, columns: Vec::new() })
                .collect(),
        }),
    };
    let manifest = CapabilityManifest {
        agent_name: "grid-probe".into(),
        version: "0".into(),
        actions: vec![],
        layout_hints: Some(hints),
    };
    let req = LayoutRequest {
        snapshot: SemanticSnapshot::new(0, "ok".into()),
        manifest: Some(manifest),
        terminal_width: 100,
        terminal_height: 40,
        zen_focus_node_id: None,
        active_overrides: Default::default(),
        config: LayoutConfig::default(),
    };
    engine
        .compute(&req)
        .expect("显式网格必须能算出布局")
        .slot_rects
}

#[test]
fn five_regions_come_from_data_and_the_engine_is_untouched() {
    let five = slots_for(vec![
        ("sidebar", SlotConstraint::Percentage(25.0)),
        ("conversation", SlotConstraint::Percentage(50.0)),
        ("trajectory", SlotConstraint::Percentage(25.0)),
        ("chat", SlotConstraint::FixedLines(9)),
        ("status", SlotConstraint::FixedLines(1)),
    ]);
    let ids: Vec<&str> = five.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids.len(), 5, "声明 5 个区域就应得到 5 个槽位（引擎未改一行）：{ids:?}");
    for want in ["sidebar", "conversation", "trajectory", "chat", "status"] {
        assert!(ids.contains(&want), "缺失声明过的区域 {want}：{ids:?}");
    }
    let chat = five.iter().find(|(id, _)| id == "chat").unwrap().1;
    let status = five.iter().find(|(id, _)| id == "status").unwrap().1;
    assert_eq!(chat.height, 9, "chat 声明 FixedLines(9)");
    assert_eq!(status.height, 1, "status 声明 FixedLines(1)");

    let four = slots_for(vec![
        ("sidebar", SlotConstraint::Percentage(25.0)),
        ("conversation", SlotConstraint::Percentage(75.0)),
        ("chat", SlotConstraint::FixedLines(9)),
        ("status", SlotConstraint::FixedLines(1)),
    ]);
    assert_eq!(four.len(), 4, "区域数量必须跟着数据走，而不是跟着常量走");
}

/// **五区必须能用数据表达**（2026-12-06）。纯竖行表达不了"侧栏 + 主区"——实测只能把 sidebar
/// 变成上面一条。`GridSlot.columns` 让一行在自己的高度里再横向切分：
/// 侧栏与主区并排，下方是证轨条 / 聊天 / 状态。
///
/// 判据：① 五个区域都出现且**互不重叠**（x 区间两两不相交，除非 y 不同）；
///      ② 侧栏在左、主区在右；③ 反样本：把 `columns` 清空 ⇒ 侧栏与主区变成同一个整行（挤在一起）。
#[test]
fn five_regions_can_be_expressed_as_sidebar_plus_main() {
    use cellrix_protocol::{CapabilityManifest, GridDefinition, GridSlot, LayoutHints, SemanticSnapshot};

    let slot = |id: &str, constraint: SlotConstraint, columns: Vec<GridSlot>| GridSlot {
        id: id.to_string(),
        constraint,
        columns,
    };
    let mid = slot(
        "middle",
        SlotConstraint::Percentage(100.0),
        vec![
            slot("sidebar", SlotConstraint::Percentage(25.0), vec![]),
            slot("conversation", SlotConstraint::Percentage(75.0), vec![]),
        ],
    );
    let rows = vec![
        mid,
        slot("trajectory", SlotConstraint::FixedLines(6), vec![]),
        slot("chat", SlotConstraint::FixedLines(9), vec![]),
        slot("status", SlotConstraint::FixedLines(1), vec![]),
    ];

    let compute = |rows: Vec<GridSlot>| {
        let mut engine = LayoutEngine::new();
        let manifest = CapabilityManifest {
            agent_name: "grid5".into(),
            version: "0".into(),
            actions: vec![],
            layout_hints: Some(LayoutHints {
                preferred_panels: vec![],
                grid: Some(GridDefinition { rows }),
            }),
        };
        engine
            .compute(&LayoutRequest {
                snapshot: SemanticSnapshot::new(0, "ok".into()),
                manifest: Some(manifest),
                terminal_width: 100,
                terminal_height: 40,
                zen_focus_node_id: None,
                active_overrides: Default::default(),
                config: LayoutConfig::default(),
            })
            .expect("五区布局必须算得出来")
            .slot_rects
    };

    let slots = compute(rows);
    let get = |id: &str| slots.iter().find(|(n, _)| n == id).map(|(_, r)| *r).expect(id);
    let ids: Vec<&str> = slots.iter().map(|(n, _)| n.as_str()).collect();
    for want in ["sidebar", "conversation", "trajectory", "chat", "status"] {
        assert!(ids.contains(&want), "缺区域 {want}：{ids:?}");
    }

    // ② 侧栏在左、主区在右，且两者并排（同一 y、不同 x）
    let (side, conv) = (get("sidebar"), get("conversation"));
    assert_eq!(side.y, conv.y, "侧栏与主区必须同高起（并排）");
    assert!(side.x < conv.x, "侧栏必须在主区左边：{side:?} vs {conv:?}");
    assert_eq!(side.x + side.width, conv.x, "两者必须紧挨，不重叠不留缝");

    // ① 下方的三条依次在下面
    assert!(get("trajectory").y > side.y, "证轨条在主区下方");
    assert!(get("chat").y >= get("trajectory").y + get("trajectory").height, "聊天在证轨下方");
    assert!(get("status").y >= get("chat").y + get("chat").height, "状态栏在聊天下方");

    // ③ 反样本：没有 columns 时，这一行只能给出一个整行槽位（侧栏/主区挤成一条）
    let flat = compute(vec![
        slot("middle", SlotConstraint::Percentage(100.0), vec![]),
        slot("status", SlotConstraint::FixedLines(1), vec![]),
    ]);
    let flat_ids: Vec<&str> = flat.iter().map(|(n, _)| n.as_str()).collect();
    assert!(!flat_ids.contains(&"sidebar"), "无 columns 时不该凭空出现 sidebar：{flat_ids:?}");
}

/// **节点声明槽位 ⇒ 落在声明的区域里**（2026-12-06）。
///
/// 显式网格的槽位名（`sidebar` / `conversation` / `chat`）与按类型启发式的默认名（`sidebar`/`main`/`bottom`）
/// 不同名；节点不声明 `slot_binding` 时会**全部落到第一个槽位**（实测过的静默降级）。
/// 这条判据把"声明了就去那儿"钉住，反样本：把 binding 去掉 ⇒ 三节点全进 sidebar。
#[test]
fn a_node_with_a_slot_binding_lands_in_that_region() {
    use cellrix_protocol::{CapabilityManifest, GridDefinition, GridSlot, IntentApplier, LayoutHints, NodeType, SemanticSnapshot};

    let slot = |id: &str, c: SlotConstraint| GridSlot { id: id.to_string(), constraint: c, columns: Vec::new() };
    let manifest = CapabilityManifest {
        agent_name: "five".into(),
        version: "0".into(),
        actions: vec![],
        layout_hints: Some(LayoutHints {
            preferred_panels: vec![],
            grid: Some(GridDefinition {
                rows: vec![
                    GridSlot {
                        id: "middle".into(),
                        constraint: SlotConstraint::Percentage(100.0),
                        columns: vec![
                            slot("sidebar", SlotConstraint::Percentage(25.0)),
                            slot("conversation", SlotConstraint::Percentage(75.0)),
                        ],
                    },
                    slot("chat", SlotConstraint::FixedLines(3)),
                ],
            }),
        }),
    };

    let build = |with_binding: bool| {
        let mut s: SemanticSnapshot = IntentApplier::snapshot("ready");
        for (id, ty, slot_name) in [
            ("tree", NodeType::StateTree, "sidebar"),
            ("text", NodeType::TextPanel, "conversation"),
            ("btn", NodeType::ActionButton, "chat"),
        ] {
            let mut n = IntentApplier::node(id, ty, id, serde_json::json!({"text": id}));
            if with_binding {
                IntentApplier::set_slot_binding(&mut n, Some(slot_name.into()));
            }
            IntentApplier::push_node(&mut s, n);
        }
        s
    };

    let run = |snap: SemanticSnapshot| {
        let mut engine = LayoutEngine::new();
        engine
            .compute(&LayoutRequest {
                snapshot: snap,
                manifest: Some(manifest.clone()),
                terminal_width: 100,
                terminal_height: 30,
                zen_focus_node_id: None,
                active_overrides: Default::default(),
                config: LayoutConfig::default(),
            })
            .expect("五区布局")
    };

    let out = run(build(true));
    let slot_of = |want: &str| {
        out.active_node_per_slot
            .iter()
            .find(|(_, n)| n.as_str() == want)
            .map(|(s, _)| s.clone())
    };
    assert_eq!(slot_of("tree").as_deref(), Some("sidebar"), "tree 应落在 sidebar");
    assert_eq!(slot_of("text").as_deref(), Some("conversation"), "text 应落在 conversation");
    assert_eq!(slot_of("btn").as_deref(), Some("chat"), "button 应落在 chat");

    // 反样本：不声明 binding ⇒ 三节点都落到第一个槽位（sidebar），不会凭空分散
    let flat = run(build(false));
    assert!(
        flat.active_node_per_slot.values().all(|n| n.as_str() != "conversation"),
        "无 binding 时不该有节点落到 conversation：{:?}",
        flat.active_node_per_slot
    );
}

/// **槽位声明与布局输出必须一一对上**（2026-12-13）：网格里声明的每个槽位 id 都要出现在
/// `active_node_per_slot` 的键里；反过来，`active_node_per_slot` 的每个键也必须是声明过的槽位 id。
///
/// 两向各自独立，会红的情况：
///   ① 声明 ⊆ 输出红：声明过的槽位在输出里**没有键** —— 即"这个区域声明了，却没有任何节点落进去"，
///      槽位在读数里整个消失（区域在，只是没人），声明与生效不是同一批名字。
///   ② 输出 ⊆ 声明红：输出里出现**没声明过的键** —— 即有节点被放进网格里不存在的槽位
///      （绑定名对不上时静默回落到别的名字），区域与数据脱钩。
///   两向同时红 = 声明与输出是两套名字。
///
/// **②在本引擎里是结构性保证，不是判据**（2026-12-13 复核实测）：`active_node_per_slot` 的键
/// 从**同一份 grid** 推导出来，数据侧造不出"未声明的键"。所以 ② 只为将来换实现时留一条断言，
/// **不要把它算成覆盖**。真有判据力的只有 ①（复核用两条语义变异确认：把一个节点解绑、或把它绑到
/// 不存在的槽位 ⇒ ① 都红，② 都不红）。
///
/// 夹具自足：一张 3 行平铺网格（每行都是叶子槽位，不再用 `columns` 切分），3 个各带显式
/// 绑定的节点，一个节点对一个槽位；不依赖别的用例、不依赖隐式启发式。
#[test]
fn every_declared_slot_is_keyed_in_the_output_and_nothing_else_is() {
    use cellrix_protocol::{IntentApplier, NodeType};

    let grid = GridDefinition {
        rows: vec![
            GridSlot { id: "sidebar".into(), constraint: SlotConstraint::Percentage(25.0), columns: Vec::new() },
            GridSlot { id: "conversation".into(), constraint: SlotConstraint::Percentage(75.0), columns: Vec::new() },
            GridSlot { id: "chat".into(), constraint: SlotConstraint::FixedLines(5), columns: Vec::new() },
        ],
    };
    // "声明"只从数据里读出来，不另抄一份常量，否则这条判据会退化成自证。
    // 被 `columns` 再切分的行是容器（引擎只给它的列发矩形），叶子才是槽位，所以只收叶子。
    fn leaf_ids(rows: &[GridSlot], out: &mut Vec<String>) {
        for r in rows {
            if r.columns.is_empty() {
                out.push(r.id.clone());
            } else {
                leaf_ids(&r.columns, out);
            }
        }
    }
    let mut declared: Vec<String> = Vec::new();
    leaf_ids(&grid.rows, &mut declared);

    let manifest = CapabilityManifest {
        agent_name: "slot-coverage".into(),
        version: "0".into(),
        actions: vec![],
        layout_hints: Some(LayoutHints {
            preferred_panels: vec![],
            grid: Some(grid),
        }),
    };

    let mut snapshot = IntentApplier::snapshot("ready");
    for (node_id, ty, slot_id) in [
        ("tree", NodeType::StateTree, "sidebar"),
        ("text", NodeType::TextPanel, "conversation"),
        ("btn", NodeType::ActionButton, "chat"),
    ] {
        let mut n = IntentApplier::node(node_id, ty, node_id, serde_json::json!({"text": node_id}));
        IntentApplier::set_slot_binding(&mut n, Some(slot_id.to_string()));
        IntentApplier::push_node(&mut snapshot, n);
    }

    let mut engine = LayoutEngine::new();
    let out = engine
        .compute(&LayoutRequest {
            snapshot,
            manifest: Some(manifest),
            terminal_width: 100,
            terminal_height: 30,
            zen_focus_node_id: None,
            active_overrides: Default::default(),
            config: LayoutConfig::default(),
        })
        .expect("显式网格 + 三个带绑定的节点必须算得出来");

    let mut output_keys: Vec<&String> = out.active_node_per_slot.keys().collect();
    output_keys.sort();

    // ① 声明 ⊆ 输出
    let mut missing: Vec<&String> = declared
        .iter()
        .filter(|id| !out.active_node_per_slot.contains_key(*id))
        .collect();
    missing.sort();
    assert!(
        missing.is_empty(),
        "声明过却没有出现在布局输出键里的槽位（声明 ⊆ 输出）：{missing:?}；\
         声明={declared:?}，输出键={output_keys:?}"
    );

    // ② 输出 ⊆ 声明
    let mut stray: Vec<&String> = output_keys
        .iter()
        .copied()
        .filter(|k| !declared.contains(*k))
        .collect();
    stray.sort();
    assert!(
        stray.is_empty(),
        "布局输出里有键但网格没声明过的槽位（输出 ⊆ 声明）：{stray:?}；\
         声明={declared:?}，输出键={output_keys:?}"
    );
}
