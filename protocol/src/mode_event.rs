//! P2-1 · 交互模式进事件流（成文 `对比V12.md:588-612`：**mode 不在事件流 ⇒ agent 读不到 ⇒ 红**）。
//!
//! 交互模式是**事实层状态**（owner = ②），所以它必须能被 agent 从账本里读到，
//! 而不是只存在于某个视图进程的内存里。这里的形状是追加一行：
//!
//! ```json
//! {"type":"interaction/mode","period_id":"…","seq":N,"time":"…","data":{"mode":"pane"}}
//! ```
//!
//! 读者取**最后一行**（后写覆盖前写）；没有任何行 ⇒ `None`（**不可用默认值冒充"读到 normal"**）。

use crate::InteractionMode;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;

/// 事件类型名（与 anaphase 的事件族并列，不抢它的语义）。
pub const MODE_EVENT_TYPE: &str = "interaction/mode";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModeEvent {
    #[serde(rename = "type")]
    pub kind: String,
    pub period_id: String,
    pub seq: u64,
    pub time: String,
    pub data: ModeData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModeData {
    pub mode: String,
}

/// 追加一条模式事实（append-only：只许新增，不改旧行）。
pub fn append_mode_event(
    path: &Path,
    period_id: &str,
    seq: u64,
    time: &str,
    mode: InteractionMode,
) -> std::io::Result<()> {
    let ev = ModeEvent {
        kind: MODE_EVENT_TYPE.into(),
        period_id: period_id.into(),
        seq,
        time: time.into(),
        data: ModeData { mode: mode.as_str().into() },
    };
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(f, "{}", serde_json::to_string(&ev).map_err(std::io::Error::other)?)?;
    Ok(())
}

/// 读当前模式：**最后一条**有效行；没有 ⇒ `None`（不返回默认值）。
pub fn read_mode(path: &Path) -> std::io::Result<Option<InteractionMode>> {
    let text = std::fs::read_to_string(path)?;
    let mut out = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        if v.get("type").and_then(|t| t.as_str()) != Some(MODE_EVENT_TYPE) {
            continue;
        }
        if let Some(m) = v.get("data").and_then(|d| d.get("mode")).and_then(|m| m.as_str()) {
            out = match m {
                "normal" => Some(InteractionMode::Normal),
                "pane" => Some(InteractionMode::Pane),
                "tab" => Some(InteractionMode::Tab),
                "locked" => Some(InteractionMode::Locked),
                _ => out, // 未知模式不猜：忽略该行（读者拒绝脏数据）
            };
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join("cellrix-p21");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join(name);
        let _ = std::fs::remove_file(&p);
        p
    }

    #[test]
    fn a_mode_switch_is_readable_by_an_agent() {
        let p = tmp("a.jsonl");
        append_mode_event(&p, "run-a-p21", 0, "2026-11-25T00:00:00Z", InteractionMode::Normal).unwrap();
        assert_eq!(read_mode(&p).unwrap(), Some(InteractionMode::Normal));
        append_mode_event(&p, "run-a-p21", 1, "2026-11-25T00:00:01Z", InteractionMode::Pane).unwrap();
        assert_eq!(read_mode(&p).unwrap(), Some(InteractionMode::Pane), "last write wins");
        append_mode_event(&p, "run-a-p21", 2, "2026-11-25T00:00:02Z", InteractionMode::Tab).unwrap();
        append_mode_event(&p, "run-a-p21", 3, "2026-11-25T00:00:03Z", InteractionMode::Locked).unwrap();
        assert_eq!(read_mode(&p).unwrap(), Some(InteractionMode::Locked));
    }

    /// 反样本（本判据的核心）：**没有该行 ⇒ 读不到**（不是"默认 normal"）。
    #[test]
    fn without_the_row_there_is_nothing_to_read() {
        let p = tmp("b.jsonl");
        std::fs::write(&p, "{\"type\":\"turn/start\",\"period_id\":\"x\",\"seq\":0,\"data\":{}}\n").unwrap();
        assert_eq!(read_mode(&p).unwrap(), None, "没有 mode 行 ⇒ None（不得用默认值冒充读到）");
        std::fs::remove_file(&p).unwrap();
        append_mode_event(&p, "x", 0, "t", InteractionMode::Pane).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        std::fs::write(&p, text.lines().filter(|l| !l.contains(MODE_EVENT_TYPE)).collect::<Vec<_>>().join("\n")).unwrap();
        assert_eq!(read_mode(&p).unwrap(), None, "把行删掉 ⇒ 又读不到（判据有分辨力）");
    }

    #[test]
    fn the_row_is_plain_json_a_foreign_reader_can_parse() {
        let p = tmp("c.jsonl");
        append_mode_event(&p, "run-a-p21", 7, "2026-11-25T00:00:07Z", InteractionMode::Tab).unwrap();
        let line = std::fs::read_to_string(&p).unwrap();
        let v: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(v["type"], MODE_EVENT_TYPE);
        assert_eq!(v["data"]["mode"], "tab");
        assert_eq!(v["seq"], 7);
        assert_eq!(v["period_id"], "run-a-p21");
    }
}
