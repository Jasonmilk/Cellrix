//! CPPC v2.2.0 · 接口 1 的第一格（`docs/vision/cppc-v2.2.0.md:111` `PhysicalIntent`）。
//!
//! 这一格只做**闭环**，不做全套：人的一次操作 ⇒ 具名确认门 ⇒ 唯一写入入口 `apply()` ⇒
//! 事实层事件流（**复用既有 append-only 载体** `mode_event.rs:35-50` 的同一套写法）⇒ 可寻址。
//!
//! 三条纪律写在这里，因为它们决定了这个文件的形状：
//!
//! 1. **`apply()` 是唯一入口**：事件行只能从它出来。测试用「第二次同参 apply」证幂等，
//!    而不是用注释声称幂等。
//! 2. **拒绝必须具名**：`Refusal` 带 `reason`；没有 reason 的拒绝与静默丢弃等价。
//! 3. **图像不进事件流**：`ImageIntent` 只带 `image_ref` + `semantic`；带字节的形态在这里
//!    就被拒（`Refusal::BytesInEventStream`），而不是等到写盘后才发现。
//!
//! 事件形状沿用 `interaction/mode` 那一行的样式（`type` / `period_id` / `seq` / `time` / `data`），
//! 因为读者已经会读它；新增 `type = "intent/applied"`，不改旧行、不改旧读者。

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;

/// 事件类型名（与 `interaction/mode` 并列，不抢它的语义）。
pub const INTENT_EVENT_TYPE: &str = "intent/applied";

/// CPPC v2.2.0 接口 1：人的操作上行（`cppc-v2.2.0.md:111-121`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhysicalIntent {
    /// 用户交互的节点 id（**必须可寻址**：它要能在 grid 上被指出来）。
    pub source: String,
    /// `ACTIVATE` / `CHANGE` / `SCROLL`。只收字典里的值。
    pub action: String,
    #[serde(default)]
    pub value: serde_json::Value,
    /// 可选提示。**只影响路由优先级**（T7①），不改变业务解释的最终结论。
    #[serde(default)]
    pub intent_hint: Option<IntentHint>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IntentHint {
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub target: Option<String>,
    /// 0–1；越界不是"大概"，是坏数据。
    #[serde(default)]
    pub confidence: Option<f64>,
}

/// CPPC v2.2.0 接口 4：图像上行（`cppc-v2.2.0.md:123-129`）。
///
/// **不带字节**。`image_ref` 是存储引用，`semantic` 是可寻址的形状描述；
/// 谁想把 `bytes` 塞进来，`apply_image` 会具名拒绝。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageIntent {
    pub source: String,
    pub image_ref: String,
    #[serde(default)]
    pub semantic: serde_json::Value,
    /// 只有显式带上这个键的载荷才会被拒 —— 让"混进来了"这件事本身可测。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<serde_json::Value>,
}

/// 拒绝：**必须带 reason**。没有 reason 的拒绝与静默丢弃同义。
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub gate: String,
    pub reason: String,
}

/// 一次成功写入的回执。`id` 是行的地址（`period#index`），供展示层指认。
#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    pub id: String,
    pub seq: u64,
    /// 写了还是没写（同参重放 ⇒ `false`，幂等而非重复）。
    pub appended: bool,
}

/// 确认门：人可以拒，拒了要说为什么。
pub trait ConfirmGate {
    fn confirm(&self, intent: &PhysicalIntent) -> Result<(), Refusal>;
}

/// 总是放行的门（**不是**默认值：装配方要显式选它）。
pub struct AllowAll;
impl ConfirmGate for AllowAll {
    fn confirm(&self, _intent: &PhysicalIntent) -> Result<(), Refusal> {
        Ok(())
    }
}

const ACTIONS: [&str; 3] = ["ACTIVATE", "CHANGE", "SCROLL"];

/// 最简实现：结构校验 + 确认门 + append-only 写入。**唯一入口**。
pub fn apply(
    path: &Path,
    period_id: &str,
    intent: &PhysicalIntent,
    gate: &dyn ConfirmGate,
) -> Result<Applied, Refusal> {
    // ① source 必须可寻址：空 id 的意图在 grid 上指不出来。
    if intent.source.trim().is_empty() {
        return Err(Refusal {
            gate: "shape".into(),
            reason: "source 为空：无法在 grid 里寻址".into(),
        });
    }
    // ② action 必须在字典里（T8 的同类纪律：不认识的值不是"大概"）。
    if !ACTIONS.contains(&intent.action.as_str()) {
        return Err(Refusal {
            gate: "shape".into(),
            reason: format!("action 不在字典里：{:?}", intent.action),
        });
    }
    // ③ intent_hint 的置信度越界 ⇒ 坏数据，不是"低置信"。
    if let Some(h) = &intent.intent_hint {
        if let Some(c) = h.confidence {
            if !(0.0..=1.0).contains(&c) {
                return Err(Refusal {
                    gate: "shape".into(),
                    reason: format!("intent_hint.confidence 越界：{c}"),
                });
            }
        }
    }
    // ④ 确认门。**拒绝要带门的名字与它自己的理由。**
    gate.confirm(intent)?;

    // ⑤ 幂等：同参（同一 period + 同一意图）已写过 ⇒ 不重复写。
    let key = intent_key(intent);
    let existing = read_applied(path).unwrap_or_default();
    if existing.iter().any(|e| e.period_id == period_id && e.key == key) {
        let seq = existing
            .iter()
            .find(|e| e.period_id == period_id && e.key == key)
            .map(|e| e.seq)
            .unwrap_or(0);
        return Ok(Applied {
            id: format!("{period_id}#{seq}"),
            seq,
            appended: false,
        });
    }

    // ⑥ 写入：append-only（同一套写法：`create + append(true)`，只加不改）。
    let seq = existing.iter().filter(|e| e.period_id == period_id).count() as u64;
    let row = IntentEvent {
        kind: INTENT_EVENT_TYPE.into(),
        period_id: period_id.into(),
        seq,
        data: Data {
            source: intent.source.clone(),
            action: intent.action.clone(),
            value: intent.value.clone(),
            hint_present: intent.intent_hint.is_some(),
            key: key.clone(),
        },
    };
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| Refusal {
            gate: "io".into(),
            reason: format!("打不开事件流：{e}"),
        })?;
    writeln!(f, "{}", serde_json::to_string(&row).map_err(|e| Refusal {
        gate: "io".into(),
        reason: format!("序列化失败：{e}"),
    })?)
    .map_err(|e| Refusal {
        gate: "io".into(),
        reason: format!("写入失败：{e}"),
    })?;
    Ok(Applied {
        id: format!("{period_id}#{seq}"),
        seq,
        appended: true,
    })
}

/// 图像上行：**只带引用**。带字节 ⇒ 具名拒绝，绝不落盘。
pub fn apply_image(
    path: &Path,
    period_id: &str,
    intent: &ImageIntent,
) -> Result<Applied, Refusal> {
    if intent.bytes.is_some() {
        return Err(Refusal {
            gate: "T8".into(),
            reason: "图像载荷带 bytes：图像字节不进事件流，只收 image_ref + semantic".into(),
        });
    }
    if intent.image_ref.trim().is_empty() {
        return Err(Refusal {
            gate: "T8".into(),
            reason: "image_ref 为空：引用失效必须具名，不能当成没有图".into(),
        });
    }
    let key = format!("image:{}:{}", intent.source, intent.image_ref);
    let existing = read_applied(path).unwrap_or_default();
    if existing.iter().any(|e| e.period_id == period_id && e.key == key) {
        return Ok(Applied { id: format!("{period_id}#0"), seq: 0, appended: false });
    }
    let row = IntentEvent {
        kind: INTENT_EVENT_TYPE.into(),
        period_id: period_id.into(),
        seq: 0,
        data: Data {
            source: intent.source.clone(),
            action: "IMAGE".into(),
            value: intent.semantic.clone(),
            hint_present: false,
            key,
        },
    };
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| Refusal { gate: "io".into(), reason: format!("打不开事件流：{e}") })?;
    writeln!(f, "{}", serde_json::to_string(&row).map_err(|e| Refusal {
        gate: "io".into(),
        reason: format!("序列化失败：{e}"),
    })?)
    .map_err(|e| Refusal { gate: "io".into(), reason: format!("写入失败：{e}") })?;
    Ok(Applied { id: format!("{period_id}#0"), seq: 0, appended: true })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct IntentEvent {
    #[serde(rename = "type")]
    kind: String,
    period_id: String,
    seq: u64,
    data: Data,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Data {
    source: String,
    action: String,
    value: serde_json::Value,
    hint_present: bool,
    key: String,
}

fn intent_key(i: &PhysicalIntent) -> String {
    format!(
        "{}|{}|{}",
        i.source,
        i.action,
        serde_json::to_string(&i.value).unwrap_or_default()
    )
}

/// 读回已写行（只读；坏行跳过而不是整体失败，与 `read_mode` 同口径）。
fn read_applied(path: &Path) -> Option<Vec<Applied_>> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut out = Vec::new();
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<IntentEvent>(line) else { continue };
        if v.kind != INTENT_EVENT_TYPE {
            continue;
        }
        out.push(Applied_ { period_id: v.period_id, seq: v.seq, key: v.data.key });
    }
    Some(out)
}

#[allow(non_camel_case_types)]
struct Applied_ {
    period_id: String,
    seq: u64,
    key: String,
}

/// 投影：把事件流读成可寻址的行（**唯一投影**，两个读者共用一个核心）。
///
/// `clock` 参数的存在只有一个理由：让"注入时钟 ⇒ 红"这条判据**可测**。
pub fn project(path: &Path, clock: Option<u64>) -> Vec<String> {
    let Some(rows) = read_applied(path) else {
        return Vec::new();
    };
    let mut out: Vec<String> = rows
        .iter()
        .map(|r| format!("{}#{} {}", r.period_id, r.seq, r.key))
        .collect();
    if let Some(c) = clock {
        out.push(format!("ts:{c}"));
    }
    out
}
