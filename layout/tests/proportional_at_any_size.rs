//! **比例适配：任何屏幕尺寸都成立**（2026-12-10 · 附录 O / VISION §二）。
//!
//! 判据（对一组尺寸扫一遍）：
//!  ① 每个 zone 都有**非零**宽高（小屏不得把某个区压成 0 而"消失"）；
//!  ② 同一行的列宽**之和 == 该行总宽**（不溢出、不丢列）；
//!  ③ 输入区仍在阅读区**下方**（小屏也必须成立）。
//!
//! 反样本：把 conversation 的百分比设成 0 ⇒ ① 或 ② 必红。

use cellrix_layout::{input_is_below, LayoutConfig, LayoutEngine, LayoutRequest};
use cellrix_protocol::{GridDefinition, GridSlot, IntentApplier, LayoutHints, SlotConstraint};

fn slot(id: &str, c: SlotConstraint, columns: Vec<GridSlot>) -> GridSlot {
    GridSlot { id: id.into(), constraint: c, columns }
}

fn hints() -> LayoutHints {
    LayoutHints {
        preferred_panels: vec![],
        grid: Some(GridDefinition {
            rows: vec![
                slot(
                    "middle",
                    SlotConstraint::Percentage(100.0),
                    vec![
                        slot("sidebar", SlotConstraint::Percentage(25.0), vec![]),
                        slot("conversation", SlotConstraint::Percentage(75.0), vec![]),
                    ],
                ),
                slot("trajectory", SlotConstraint::FixedLines(4), vec![]),
                slot("chat", SlotConstraint::FixedLines(3), vec![]),
            ],
        }),
    }
}

fn layout(w: u16, h: u16) -> std::collections::HashMap<String, (u16, u16, u16, u16)> {
    let mut e = LayoutEngine::new();
    let out = e
        .compute(&LayoutRequest {
            snapshot: IntentApplier::snapshot("ready"),
            manifest: Some(cellrix_protocol::CapabilityManifest {
                agent_name: "t".into(),
                version: "1".into(),
                actions: vec![],
                layout_hints: Some(hints()),
            }),
            terminal_width: w,
            terminal_height: h,
            zen_focus_node_id: None,
            active_overrides: Default::default(),
            config: LayoutConfig::default(),
        })
        .expect("layout");
    out.slot_rects.into_iter().map(|(id, r)| (id, (r.x, r.y, r.width, r.height))).collect()
}

#[test]
fn every_zone_survives_on_every_screen() {
    for (w, h) in [(40u16, 12u16), (60, 20), (80, 24), (120, 40), (200, 60)] {
        let r = layout(w, h);
        for id in ["sidebar", "conversation", "trajectory", "chat"] {
            let (_, _, ww, hh) = *r.get(id).unwrap_or_else(|| panic!("{id} 缺失 @ {w}x{h}"));
            assert!(ww > 0 && hh > 0, "{id} 在 {w}x{h} 被压成 0：{ww}x{hh}");
        }
        // ② 同一行的两列宽度之和 == 总宽
        let (sx, sw) = { let r = &r["sidebar"]; (r.0, r.2) };
        let (cx, cw) = { let r = &r["conversation"]; (r.0, r.2) };
        assert_eq!(sx, 0, "sidebar 从 0 开始");
        assert_eq!(sx + sw, cx, "列不得重叠：{sx}+{sw} != {cx}");
        assert_eq!(cx + cw, w, "两列之和必须等于总宽 {w}（实得 {}）", cx + cw);

        // ③ 输入区在阅读区下方
        assert!(input_is_below(&r["conversation"], &r["chat"]), "输入必须在阅读区下方 @ {w}x{h}");
    }
}

/// **侧栏不得超宽**（2026-12-11 · F2）：≤30%（可经 `CELLRIX_SIDEBAR_MAX_PCT` 覆盖）。
/// 反样本：把 sidebar 设成 35% ⇒ 红。
#[test]
fn the_sidebar_stays_within_its_share() {
    let limit: u16 = std::env::var("CELLRIX_SIDEBAR_MAX_PCT").ok().and_then(|v| v.parse().ok()).unwrap_or(30);
    let r = layout(120, 34);
    let (_, _, w, _) = r["sidebar"];
    let pct = (w as u32 * 100 / 120) as u16;
    assert!(pct <= limit, "侧栏 {pct}% > 上限 {limit}%");
}
