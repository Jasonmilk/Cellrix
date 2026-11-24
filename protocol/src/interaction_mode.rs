//! P2 · 交互模式（owner = **② 事实层**，`对比V12.md:588-612`）。
//!
//! 两种 mode 必须分清，否则这一格自相矛盾：
//! * **运行模式**（drive/partner/survive）＝ ① 契约层的**声明**，agent **不能**在运行时切换 ⇒
//!   没有切换动词（A4：不存在的操作不给名字）；
//! * **交互模式**（normal / pane / tab / locked）＝ ② 事实层的**状态**，可以切换 ⇒ `SwitchMode` 合法。
//!
//! 因此这个 enum 住在事实层：视图层只读它渲染，不得自己保存一份（落视图层本地＝agent 失去事实源）。

/// 交互模式。顺序即 Tab 循环顺序（`next()` 一次一格）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractionMode {
    Normal,
    Pane,
    Tab,
    Locked,
}

impl InteractionMode {
    /// 循环的下一格。`SwitchMode` 是**唯一**合法的模式切换入口。
    pub fn next(self) -> Self {
        match self {
            Self::Normal => Self::Pane,
            Self::Pane => Self::Tab,
            Self::Tab => Self::Locked,
            Self::Locked => Self::Normal,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Pane => "pane",
            Self::Tab => "tab",
            Self::Locked => "locked",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_interaction_mode_cycles_through_all_four() {
        let mut m = InteractionMode::Normal;
        let mut seen = vec![m.as_str()];
        for _ in 0..3 {
            m = m.next();
            seen.push(m.as_str());
        }
        assert_eq!(seen, vec!["normal", "pane", "tab", "locked"], "four states, one cycle");
        assert_eq!(m.next(), InteractionMode::Normal, "cycle closes");
    }
}
