//! P1 · 崩溃/重启重建 + 跨客户端一致（成文 `对比V12.md:558-588`）。
//!
//! 判据原文：「重启后状态由事件流重建（接 P0b）」「重连后 hash 与断开前一致」，且**hash 必须用 P0a 的域**
//! （边界型排除项本就该不等，不限定会假红）。
//!
//! 这里只做**只读重建**：把一份 tape 按序重放成"域内状态"，再算一个确定性 hash。
//! 不执行任何意图（成文 v4.2 硬约束：重放 ≠ 重做外部副作用）。

use std::collections::BTreeMap;
use std::path::Path;

/// 重建出来的域内状态（**只含 P0a 域字段**：status / 节点 label·content·focused）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Replayed {
    pub status: String,
    /// 节点顺序即渲染顺序（Vec，不用 HashMap：那会把迭代序引进 hash）。
    pub nodes: Vec<(String, String, bool)>,
}

impl Replayed {
    /// 确定性 hash：域内字段按固定分隔符拼接，FNV-1a。
    pub fn hash(&self) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        let mut feed = |s: &str| {
            for b in s.as_bytes() {
                h ^= *b as u64;
                h = h.wrapping_mul(0x100000001b3);
            }
            h ^= b'\n' as u64;
            h = h.wrapping_mul(0x100000001b3);
        };
        feed(&self.status);
        for (label, content, focused) in &self.nodes {
            feed(label);
            feed(content);
            feed(if *focused { "1" } else { "0" });
        }
        h
    }
}

/// 从一份 tape 重建。坏行跳过（半行拒绝），不 panic。
pub fn rebuild(tape: &Path) -> std::io::Result<Replayed> {
    let text = std::fs::read_to_string(tape)?;
    let mut st = Replayed::default();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        match v.get("type").and_then(|t| t.as_str()).unwrap_or("") {
            "turn/start" => st.status = "running".into(),
            "turn/end" => {
                let success = v.get("data").and_then(|d| d.get("success")).and_then(|s| s.as_bool());
                st.status = if success == Some(false) { "failed".into() } else { "done".into() };
                if let Some(reply) = v.get("data").and_then(|d| d.get("reply")).and_then(|r| r.as_str()) {
                    st.nodes.push(("答复".into(), reply.to_string(), false));
                }
            }
            "tool/call" => {
                let tool = v.get("data").and_then(|d| d.get("tool")).and_then(|t| t.as_str()).unwrap_or("?");
                st.nodes.push((format!("call:{tool}"), String::new(), false));
            }
            _ => {}
        }
    }
    Ok(st)
}

/// 一次"重启"：重新从磁盘重建并返回 hash（同一个 tape ⇒ 同一个 hash）。
pub fn rebuild_hash(tape: &Path) -> std::io::Result<u64> {
    Ok(rebuild(tape)?.hash())
}

/// 两个"客户端"同时看同一个 session：各自重建，hash 必须相同。
pub fn two_clients_agree(tape: &Path) -> std::io::Result<(u64, u64)> {
    Ok((rebuild_hash(tape)?, rebuild_hash(tape)?))
}

/// 域内/域外的分界用得上：把事件计数暴露出来，便于断言"确实重放了东西"。
pub fn event_count(tape: &Path) -> std::io::Result<usize> {
    Ok(std::fs::read_to_string(tape)?.lines().filter(|l| !l.trim().is_empty()).count())
}

#[allow(dead_code)]
fn _unused(_: BTreeMap<String, String>) {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write_tape(dir: &Path, name: &str, lines: &[&str]) -> std::path::PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let p = dir.join(name);
        let mut f = std::fs::File::create(&p).unwrap();
        for l in lines {
            writeln!(f, "{l}").unwrap();
        }
        p
    }

    fn sample() -> Vec<&'static str> {
        vec![
            r#"{"type":"turn/start","period_id":"run-a-p1","data":{}}"#,
            r#"{"type":"tool/call","period_id":"run-a-p1","data":{"tool":"calc","index":0}}"#,
            r#"{"type":"turn/end","period_id":"run-a-p1","data":{"success":true,"reply":"ok"}}"#,
        ]
    }

    #[test]
    fn restart_rebuilds_the_same_hash() {
        let dir = std::env::temp_dir().join("cellrix-p1-replay");
        let tape = write_tape(&dir, "a.events.jsonl", &sample());
        let (h1, h2) = two_clients_agree(&tape).unwrap();
        assert_eq!(h1, h2, "两客户端看同一 session ⇒ 同一个域 hash");
        assert_eq!(rebuild_hash(&tape).unwrap(), h1, "重启重建 ⇒ 同一个 hash");
        assert!(event_count(&tape).unwrap() >= 3, "确实重放了事件");
    }

    #[test]
    fn dropping_an_in_domain_event_changes_the_hash() {
        let dir = std::env::temp_dir().join("cellrix-p1-replay2");
        let full = write_tape(&dir, "b.events.jsonl", &sample());
        let shorter = write_tape(&dir, "c.events.jsonl", &sample()[..2]);
        assert_ne!(rebuild_hash(&full).unwrap(), rebuild_hash(&shorter).unwrap(),
            "少一条域内事件（turn/end）⇒ hash 必变（判据有分辨力）");
    }

    #[test]
    fn boundary_events_do_not_enter_the_hash() {
        let dir = std::env::temp_dir().join("cellrix-p1-replay3");
        let mut with_usage = sample();
        with_usage.push(r#"{"type":"assistant/usage","period_id":"run-a-p1","data":{"prompt_tokens":9}}"#);
        let a = write_tape(&dir, "d.events.jsonl", &sample());
        let b = write_tape(&dir, "e.events.jsonl", &with_usage);
        assert_eq!(rebuild_hash(&a).unwrap(), rebuild_hash(&b).unwrap(),
            "usage 属边界/非域事件 ⇒ 不影响域 hash（成文作用域限定）");
    }
}
