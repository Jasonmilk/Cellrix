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
    fn swapping_the_data_changes_the_keys() {
        let a = KeyMap::default_map();
        let b = KeyMap::from_json(SWAPPED).unwrap();
        assert_eq!(a.resolve(InteractionMode::Normal, "ctrl+e"), Some("switch_view"));
        assert_eq!(b.resolve(InteractionMode::Normal, "ctrl+e"), Some("switch_view_v2"));
        assert_eq!(a.resolve(InteractionMode::Normal, "f2"), None, "built-in has no F2");
        assert_eq!(b.resolve(InteractionMode::Normal, "f2"), Some("cycle_interaction_mode"));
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
