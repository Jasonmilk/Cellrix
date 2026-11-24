//! P0.5 · two renderers, one core, one hash (`docs/Cellrix-里程碑与验收标准-对比V12.md:543-556`).
//!
//! The point of this module is *grounding*: a character grid is the thing both a
//! human and a model can point at ("this cell, that row"), so it must be a pure
//! function of state. Two independent painters consume the same core projection:
//! if they ever disagree, one of them invented something the state does not say.
//!
//! Deliberately no clock, no randomness, no IO, no map iteration order:
//! [`rows`] walks a `Vec`, painters walk that `Vec` (one forward, one backward),
//! so "same state ⇒ same grid" is structural rather than hoped-for.

use cellrix_protocol::SemanticSnapshot;

/// A character grid: rows of cells, each cell exactly one `char`.
pub type Grid = Vec<Vec<char>>;

/// The core projection: what the state actually says, row by row.
///
/// Only fields that are in the P0a hash domain are read (`label`, `content`,
/// `focused`); everything else is display policy and belongs to a painter.
pub fn rows(snap: &SemanticSnapshot) -> Vec<String> {
    let mut out = Vec::new();
    out.push(format!("status: {}", snap.status()));
    for node in snap.semantic_tree() {
        let body = match &node.content() {
            serde_json::Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        // One line per node, fixed separators: punctuation is part of the grid.
        out.push(format!(
            "{}{} | {}",
            if node.focused() { "*" } else { " " },
            node.label(),
            body
        ));
    }
    out
}

fn blank(w: usize, h: usize) -> Grid {
    vec![vec![' '; w]; h]
}

fn put(grid: &mut Grid, row: usize, text: &str) {
    if row >= grid.len() {
        return;
    }
    for (col, ch) in text.chars().enumerate() {
        if col >= grid[row].len() {
            break;
        }
        grid[row][col] = ch;
    }
}

/// Painter A — forward order.
pub fn paint_a(rows: &[String], w: usize, h: usize) -> Grid {
    let mut g = blank(w, h);
    for (i, r) in rows.iter().enumerate() {
        put(&mut g, i, r);
    }
    g
}

/// Painter B — backward order, same positions.
///
/// Independent code path on purpose: it must not share the loop (or a bug in the
/// loop would cancel out). What it *does* share is the core projection and the
/// write rule, which is exactly the "one core" claim.
pub fn paint_b(rows: &[String], w: usize, h: usize) -> Grid {
    let mut g = blank(w, h);
    for i in (0..rows.len()).rev() {
        let r = &rows[i];
        let mut col = 0usize;
        for ch in r.chars() {
            if i < h && col < w {
                g[i][col] = ch;
            }
            col += 1;
        }
    }
    g
}

/// Mutation control: a painter that lets a clock into the grid. It exists to
/// prove the criterion can go red; it is never used in production rendering.
pub fn paint_a_with_clock(rows: &[String], w: usize, h: usize, stamp: u64) -> Grid {
    let mut g = paint_a(rows, w, h);
    put(&mut g, 0, &format!("t={stamp}"));
    g
}

/// Stable 64-bit FNV-1a over the grid: no allocation, no dependency, and equal
/// grids give equal hashes by construction (order is positional).
pub fn grid_hash(g: &Grid) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for row in g {
        for &c in row {
            h ^= c as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        h ^= '\n' as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use cellrix_protocol::{SemanticNode, NodeType};

    fn fixture() -> SemanticSnapshot {
        let mut snap = SemanticSnapshot::new(0, "running".to_string());
        let mut n1 = cellrix_protocol::IntentApplier::node(
            "n1",
            NodeType::TextPanel,
            "答复",
            serde_json::Value::String("好的".into()),
        );
        cellrix_protocol::IntentApplier::set_slot_binding(&mut n1, None);
        let mut n2 = cellrix_protocol::IntentApplier::node(
            "n2",
            NodeType::ActionButton,
            "发送",
            serde_json::Value::String("send_message".into()),
        );
        cellrix_protocol::IntentApplier::set_focused(&mut n2, true);
        cellrix_protocol::IntentApplier::push_node(&mut snap, n1);
        cellrix_protocol::IntentApplier::push_node(&mut snap, n2);
        snap
    }

    #[test]
    fn same_state_renders_the_same_grid_twice() {
        let snap = fixture();
        let g1 = paint_a(&rows(&snap), 60, 12);
        let g2 = paint_a(&rows(&snap), 60, 12);
        assert_eq!(grid_hash(&g1), grid_hash(&g2), "identical state must give an identical grid");
        assert_eq!(g1, g2, "no cell may differ");
    }

    #[test]
    fn two_painters_agree_on_one_core() {
        let snap = fixture();
        let core = rows(&snap);
        let a = paint_a(&core, 60, 12);
        let b = paint_b(&core, 60, 12);
        assert_eq!(grid_hash(&a), grid_hash(&b), "two renderers, one core, one hash");
        assert_eq!(a, b, "grid diff must be empty");
    }

    #[test]
    fn injected_clock_makes_the_grid_differ() {
        let snap = fixture();
        let core = rows(&snap);
        let a = paint_a(&core, 60, 12);
        let poisoned = paint_a_with_clock(&core, 60, 12, 1_700_000_000);
        assert_ne!(grid_hash(&a), grid_hash(&poisoned), "a clock in the painter must be detectable");
    }

    #[test]
    fn dropped_node_changes_the_grid() {
        let snap = fixture();
        // 少一个节点 = 经写入者重新构造（字段已私有，不能靠改切片"删"状态）
        let mut fewer = cellrix_protocol::IntentApplier::snapshot("running");
        cellrix_protocol::IntentApplier::push_node(
            &mut fewer,
            cellrix_protocol::IntentApplier::node("n1", NodeType::TextPanel, "答复", serde_json::Value::String("好的".into())),
        );
        assert_ne!(grid_hash(&paint_a(&rows(&snap), 60, 12)), grid_hash(&paint_a(&rows(&fewer), 60, 12)));
    }
}
