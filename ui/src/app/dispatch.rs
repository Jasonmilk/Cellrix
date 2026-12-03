//! P2-2 · 把「按键 → 动作 → 行为」接上 TUI 键循环（成文 `对比V12.md:588-612`）。
//!
//! 约定：**代码只认动作名，不认具体键**。动作名来自 keymap 数据文件（`ui/assets/keymap.json`），
//! 因此换文件即换键；这个模块只负责"动作名 → 谁来处理"的映射，不读任何按键常量。

use cellrix_protocol::InteractionMode;

/// 一次按键被谁消化了（决定后续是否还要交给默认处理器）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handled {
    /// 切换视图（Cockpit ⇄ ProveTrack）。
    SwitchView,
    /// 交互模式循环一格（同时把模式写进事件流）。
    CycleMode,
    /// 框/容器选择域：以当前焦点所在的框为寻址单位（命名避开 lane，ADR-0048）。
    SelectFrame,
    /// 其它动作：本模块不接管，交回默认处理器。
    Passthrough,
}

/// 动作名 → 处理器。未知动作一律 `Passthrough`（**不猜、不吞**）。
pub fn route(action: &str) -> Handled {
    match action {
        "switch_view" => Handled::SwitchView,
        "cycle_interaction_mode" => Handled::CycleMode,
        "select_frame" => Handled::SelectFrame,
        _ => Handled::Passthrough,
    }
}

/// 模式循环 + 该写进事件流的下一格（纯函数，便于断言"写的就是切出来的"）。
pub fn next_mode(current: InteractionMode) -> InteractionMode {
    current.next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_actions_are_routed_and_unknown_ones_pass_through() {
        assert_eq!(route("switch_view"), Handled::SwitchView);
        assert_eq!(route("cycle_interaction_mode"), Handled::CycleMode);
        assert_eq!(route("select_frame"), Handled::SelectFrame);
        assert_eq!(route("execute_focused"), Handled::Passthrough);
        assert_eq!(route(""), Handled::Passthrough, "空动作名不得被当默认动作");
    }

    #[test]
    fn cycling_matches_the_fact_layer_transition() {
        let mut m = InteractionMode::Normal;
        for expected in [InteractionMode::Pane, InteractionMode::Tab, InteractionMode::Locked, InteractionMode::Normal] {
            m = next_mode(m);
            assert_eq!(m, expected);
        }
    }

    /// 反样本：若把动作名写死成"switch_view"（忽略数据），`cycle_interaction_mode` 就路由不到。
    #[test]
    fn a_hardcoded_route_would_miss_the_data_driven_action() {
        fn hardcoded(action: &str) -> Handled {
            if action == "switch_view" { Handled::SwitchView } else { Handled::Passthrough }
        }
        assert_eq!(route("cycle_interaction_mode"), Handled::CycleMode);
        assert_eq!(hardcoded("cycle_interaction_mode"), Handled::Passthrough, "写死动作名 ⇒ 数据里的新动作失效（红样本）");
    }
}
