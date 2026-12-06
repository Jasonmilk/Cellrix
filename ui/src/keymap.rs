//! P2 · keymap as data (`对比V12.md:588-612`).
//!
//! The map is *view policy*: it never holds a mode. The mode itself is a fact
//! (`cellrix_protocol::InteractionMode`), so this module only answers "for this
//! mode and this chord, which action?" and "which hint should the footer show?".
//! Swapping the JSON file changes keys without touching the fact layer — that is
//! the cell's exit condition, and [`tests::swapping_the_data_changes_the_keys`]
//! proves it by loading two different documents.

use cellrix_protocol::InteractionMode;
use serde::Deserialize;

/// One row of the data file.
#[derive(Debug, Clone, Deserialize)]
pub struct Binding {
    pub mode: String,
    pub chord: String,
    pub action: String,
    #[serde(default)]
    pub hint: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct KeyMap {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub bindings: Vec<Binding>,
}

/// Default document, compiled in so a missing file degrades instead of failing.
pub const DEFAULT_JSON: &str = include_str!("../assets/keymap.json");

impl KeyMap {
    pub fn from_json(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|e| e.to_string())
    }

    pub fn default_map() -> Self {
        Self::from_json(DEFAULT_JSON).expect("built-in keymap must parse")
    }

    /// Load from a path, falling back to the built-in document.
    pub fn from_path(path: &std::path::Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::from_json(&text).unwrap_or_else(|_| Self::default_map()),
            Err(_) => Self::default_map(),
        }
    }

    /// The action a chord means **in this mode**. Mode is an argument, never state.
    pub fn resolve(&self, mode: InteractionMode, chord: &str) -> Option<&str> {
        self.bindings
            .iter()
            .find(|b| b.mode == mode.as_str() && b.chord.eq_ignore_ascii_case(chord))
            .map(|b| b.action.as_str())
    }

    /// Footer hints for a mode, generated from the data (exit condition).
    pub fn hints(&self, mode: InteractionMode) -> Vec<String> {
        self.bindings
            .iter()
            .filter(|b| b.mode == mode.as_str() && !b.hint.is_empty())
            .map(|b| b.hint.clone())
            .collect()
    }
}


/// 把一次按键翻成数据文件里的 **chord 字符串**（keymap 的词汇表，不是代码分支）。
pub fn chord_of(code: &crossterm::event::KeyCode, mods: crossterm::event::KeyModifiers) -> String {
    use crossterm::event::{KeyCode, KeyModifiers};
    let base = match code {
        KeyCode::Char(c) => {
            let mut s = c.to_string();
            if mods.contains(KeyModifiers::CONTROL) { s = format!("ctrl+{s}"); }
            if mods.contains(KeyModifiers::ALT) { s = format!("alt+{s}"); }
            return s.to_lowercase();
        }
        KeyCode::Tab => "tab".to_string(),
        KeyCode::Enter => "enter".to_string(),
        KeyCode::Esc => "esc".to_string(),
        KeyCode::Backspace => "backspace".to_string(),
        KeyCode::Up => "up".to_string(),
        KeyCode::Down => "down".to_string(),
        KeyCode::Left => "left".to_string(),
        KeyCode::Right => "right".to_string(),
        KeyCode::F(n) => format!("f{n}"),
        other => format!("{other:?}").to_lowercase(),
    };
    if mods.contains(KeyModifiers::CONTROL) { format!("ctrl+{base}") } else { base }
}

impl KeyMap {
    /// 一次按键在某模式下要做什么——**唯一入口**：键从数据来，代码不认具体键。
    pub fn action_for(
        &self,
        mode: InteractionMode,
        code: &crossterm::event::KeyCode,
        mods: crossterm::event::KeyModifiers,
    ) -> Option<&str> {
        let chord = chord_of(code, mods);
        self.resolve(mode, &chord)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SWAPPED: &str = r#"{
      "version": 1,
      "bindings": [
        { "mode": "normal", "chord": "ctrl+e", "action": "switch_view_v2", "hint": "Ctrl+E view v2" },
        { "mode": "normal", "chord": "f2", "action": "cycle_interaction_mode", "hint": "F2 mode" }
      ]
    }"#;

    #[test]
    fn pageup_is_declared_in_the_default_document() {
        use cellrix_protocol::InteractionMode;
        let km = KeyMap::default_map();
        for (code, want) in [
            (crossterm::event::KeyCode::PageUp, "scroll_back"),
            (crossterm::event::KeyCode::PageDown, "scroll_forward"),
        ] {
            assert_eq!(
                km.action_for(InteractionMode::Normal, &code, crossterm::event::KeyModifiers::NONE),
                Some(want)
            );
        }
    }

    #[test]
    fn swapping_the_data_changes_the_keys() {
        let a = KeyMap::default_map();
        let b = KeyMap::from_json(SWAPPED).unwrap();
        assert_eq!(a.resolve(InteractionMode::Normal, "ctrl+e"), Some("switch_view"));
        assert_eq!(b.resolve(InteractionMode::Normal, "ctrl+e"), Some("switch_view_v2"));
        assert_eq!(a.resolve(InteractionMode::Normal, "f2"), None, "built-in has no F2");
        assert_eq!(b.resolve(InteractionMode::Normal, "f2"), Some("cycle_interaction_mode"));
    }

    #[test]
    fn f3_chord_resolves_to_the_frame_selection_action() {
        use cellrix_protocol::InteractionMode;
        // 不用 f2：既有两条判据把 f2 保留给「自定义数据才有」的默认不退化断言
        // (`swapping_the_data_changes_the_keys` / `the_same_key_follows_the_data_file`)。
        let m = KeyMap::default_map();
        assert_eq!(
            m.action_for(InteractionMode::Normal, &crossterm::event::KeyCode::F(3), crossterm::event::KeyModifiers::NONE),
            Some("select_frame"),
            "chord 必须由数据解析出来，不写死在代码里"
        );
        // 默认逐行/字符入口一条不退化：Enter 仍是 execute_focused。
        assert_eq!(
            m.action_for(InteractionMode::Normal, &crossterm::event::KeyCode::Enter, crossterm::event::KeyModifiers::NONE),
            Some("execute_focused")
        );
    }

    #[test]
    fn hints_follow_the_data() {
        let a = KeyMap::default_map();
        let b = KeyMap::from_json(SWAPPED).unwrap();
        assert!(a.hints(InteractionMode::Normal).iter().any(|h| h.contains("Ctrl+E")));
        assert!(b.hints(InteractionMode::Normal).iter().any(|h| h.contains("v2")));
        assert_ne!(a.hints(InteractionMode::Normal), b.hints(InteractionMode::Normal));
    }

    #[test]
    fn mode_is_an_argument_not_state() {
        let m = KeyMap::default_map();
        // 同一 chord 在两个模式下解析成不同结果 ⇒ 视图层没有本地 mode
        assert_eq!(m.resolve(InteractionMode::Normal, "ctrl+w"), None);
        assert_eq!(m.resolve(InteractionMode::Pane, "ctrl+w"), Some("detach_pane"));
    }


    /// P2-2：**换数据文件即换键**——同一个按键，两份数据给出不同动作，代码一行不改。
    #[test]
    fn the_same_key_follows_the_data_file() {
        use crossterm::event::{KeyCode, KeyModifiers};
        let a = KeyMap::default_map();
        let b = KeyMap::from_json(SWAPPED).unwrap();
        assert_eq!(a.action_for(InteractionMode::Normal, &KeyCode::Char('e'), KeyModifiers::CONTROL), Some("switch_view"));
        assert_eq!(a.action_for(InteractionMode::Normal, &KeyCode::F(2), KeyModifiers::NONE), None);
        assert_eq!(b.action_for(InteractionMode::Normal, &KeyCode::Char('e'), KeyModifiers::CONTROL), Some("switch_view_v2"),
            "同一按键在新数据下给出新动作 ⇒ 键是数据");
        assert_eq!(b.action_for(InteractionMode::Normal, &KeyCode::F(2), KeyModifiers::NONE), Some("cycle_interaction_mode"));
    }

    /// 反样本：把"查数据"换成"写死 ctrl+e"⇒ 上面的换数据判据立刻失效（这条测试证明判据有分辨力）。
    #[test]
    fn a_hardcoded_key_map_fails_the_data_driven_claim() {
        use crossterm::event::{KeyCode, KeyModifiers};
        fn hardcoded(mode: InteractionMode, code: &KeyCode, mods: KeyModifiers) -> Option<&'static str> {
            let _ = mode;
            match (code, mods) {
                (KeyCode::Char('e'), KeyModifiers::CONTROL) => Some("switch_view"),
                _ => None,
            }
        }
        let b = KeyMap::from_json(SWAPPED).unwrap();
        let data_driven = b.action_for(InteractionMode::Normal, &KeyCode::F(2), KeyModifiers::NONE);
        let hard = hardcoded(InteractionMode::Normal, &KeyCode::F(2), KeyModifiers::NONE);
        assert_eq!(data_driven, Some("cycle_interaction_mode"));
        assert_eq!(hard, None, "写死键的实现读不到 f2 ⇒ 与数据驱动结果不同（红样本成立）");
        assert_ne!(data_driven, hard, "两者必须可分：否则判据无分辨力");
    }

    /// 变异（红）：把「运行模式切换」动词塞进来 —— 该动词**不允许存在**（A4）。
    #[test]
    fn no_run_mode_switch_verb_exists() {
        let crate_src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let protocol_src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../protocol/src");
        for dir in [crate_src, protocol_src] {
            let mut stack = vec![dir];
            while let Some(d) = stack.pop() {
                let Ok(rd) = std::fs::read_dir(&d) else { continue };
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() { stack.push(p); continue; }
                    if p.extension().and_then(|x| x.to_str()) != Some("rs") { continue; }
                    let text = std::fs::read_to_string(&p).unwrap_or_default();
                    // 字符串在运行期拼出来：否则本测试会扫到它自己（假红）
                    let forbidden_list = [
                        format!("Switch{}", "RunMode"),
                        format!("set_{}", "run_mode"),
                        format!("switch_{}", "run_mode"),
                    ];
                    for forbidden in &forbidden_list {
                        assert!(!text.contains(forbidden.as_str()), "forbidden run-mode switch verb {forbidden} in {}", p.display());
                    }
                }
            }
        }
    }
}
