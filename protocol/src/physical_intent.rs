//! CPPC v2.2.0 · 接口 1 的第一格（`docs/vision/cppc-v2.2.0.md:111` `PhysicalIntent`）+
//! T7 语义解释权（`:299`）+ T8①（`:300`）+ 两层字典（`:205` / `:209`）。
//!
//! 三条纪律决定这个文件的形状：
//!
//! 1. **`apply()` 是唯一入口**：事件行只能从它出来；同参第二次不写，回执自己说写没写。
//! 2. **拒绝必须具名**：`Refusal` 带 `gate` 与 `reason`。没有 reason 的拒绝与静默丢弃同义。
//! 3. **只收字典里的符号**（法则 I `:51`）：自由文本在结构层就被拒，而不是"存进去再说"。
//!    三个载荷类型都带 `deny_unknown_fields` ⇒ **不认识的键不是被忽略，是解析失败**。
//!
//! 图像（T8① `:300`）：只有 `image_ref` + `semantic`，`semantic` 是受控结构且**逐字段校验**，
//! 所以字节数组/base64 塞进 `semantic` 也过不来 —— 不是"只查 `bytes` 键"那种缝。
//!
//! 事件行沿用 `mode_event.rs:35-50` 的**同一套写法与行形状**（`type` / `period_id` / `seq` /
//! `time` / `data`，`create + append(true)`），不另造事件机制、不改旧行。

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;

/// 事件类型名（与 `interaction/mode` 并列，不抢它的语义）。
pub const INTENT_EVENT_TYPE: &str = "intent/applied";

/// 第一层：**12 个核心保留字**（`cppc:195-201`：6 结构 + 5 布局 + 1 触发）。
pub const CORE_RESERVED: [&str; 12] = [
    "CONTAINER", "ACTION", "INPUT", "DISPLAY", "SCOPE", "SPACER",
    "AXIS_H", "AXIS_V", "AXIS_Z", "ALIGN_CENTER", "FILL",
    "ACTIVATE",
];

/// 第二层：接口枚举白名单（`cppc:205` / `:209`）。只许这些值，不许自由文本。
pub const SHAPES: [&str; 4] = ["circle", "rect", "arrow", "freehand"];
/// `intent_hint.category`：**动作描述**，不是业务结论（T7③ `:299`）。
pub const CATEGORIES: [&str; 6] = ["drag", "reorder", "scroll", "resize", "focus", "select"];
/// `intent_hint.target` 与 `ImageIntent.semantic.label`：同一套预定义符号。
pub const LABELS: [&str; 8] = ["header", "body", "footer", "sidebar", "button", "input", "list", "canvas"];

/// 业务结论的样例词 —— 出现在 `category` 里必须**具名拒**（T7③）。
const BUSINESS_CONCLUSION_MARKERS: [&str; 5] =
    ["approve", "refund", "delete_user", "grant", "verdict"];

/// 拒绝：**必须带 reason**。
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
    pub appended: bool,
    /// 路由优先级（T7②：hint **只**影响这个）。
    pub route_priority: u8,
    /// 业务解释（T7②：**带不带 hint 都一样**）。
    pub interpretation: String,
}

/// 人的操作上行（`cppc:111-121`）。未知键 ⇒ 解析失败，不是被忽略。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhysicalIntent {
    /// 方向域（`cppc-v2.2.0.md:273`：`Intent.Inbound` 上行 / `Intent.Outbound` 下行）。
    /// 值域 `{inbound, outbound}`；**字段名用 `direction`**，因为 `kind` 在本文件已指事件类型
    /// （`IntentEvent.kind = "intent/applied"`）——一名一义（VISION §三 判例 #7/#8）。
    /// 缺省 = 未声明（旧载荷不带此键，`deny_unknown_fields` 下必须显式列出才能收）。
    #[serde(default)]
    pub direction: Option<String>,
    pub source: String,
    pub action: String,
    #[serde(default)]
    pub value: serde_json::Value,
    #[serde(default)]
    pub intent_hint: Option<IntentHint>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntentHint {
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub confidence: Option<f64>,
}

/// 图像上行（`cppc:123-129`）：引用 + 受控语义，**没有字节**。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageIntent {
    /// 同 `PhysicalIntent::direction`（`cppc:273` 的域前缀）。
    #[serde(default)]
    pub direction: Option<String>,
    pub source: String,
    pub image_ref: String,
    pub semantic: Semantic,
}

/// `semantic` 的受控形状：`shape` 在白名单里，`label` 在符号表里，几何是有限数值。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Semantic {
    pub shape: String,
    #[serde(default)]
    pub label: Option<String>,
    /// `[x, y, w, h]`，有限数且落在 `0..=1_000_000`。
    pub bbox: [f64; 4],
}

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

fn refuse(gate: &str, reason: impl Into<String>) -> Refusal {
    Refusal { gate: gate.into(), reason: reason.into() }
}

fn in_dict(dict: &[&str], v: &str) -> bool {
    dict.contains(&v)
}

/// T7②：业务解释**不看 hint**。两个读者（带 / 不带 hint）必须得到同一个结论。
pub fn interpret(intent: &PhysicalIntent) -> String {
    format!("{}@{}", intent.action, intent.source)
}

/// T7②：hint 只抬路由优先级（0 = 无 hint 的默认档，1 = 有 hint）。
pub fn route_priority(intent: &PhysicalIntent) -> u8 {
    u8::from(intent.intent_hint.is_some())
}

/// T7①：无 hint ⇒ 具名「解释置信度降级」。**空串 = 没降级**（不是"没填"与"正常"同义）。
pub fn degradation(intent: &PhysicalIntent) -> Option<&'static str> {
    if intent.intent_hint.is_none() {
        Some("解释置信度降级")
    } else {
        None
    }
}

const DIRECTIONS: [&str; 2] = ["inbound", "outbound"];

fn check_direction(direction: Option<&str>) -> Result<(), Refusal> {
    if let Some(k) = direction {
        if !in_dict(&DIRECTIONS, k) {
            return Err(refuse("dict", format!("direction 不在域白名单 {:?}：{k:?}", DIRECTIONS)));
        }
        if k == "outbound" {
            return Err(refuse(
                "domain",
                "上行入口只收 inbound：outbound 是逻辑侧下发，不经本入口",
            ));
        }
    }
    Ok(())
}

fn check_symbols(intent: &PhysicalIntent) -> Result<(), Refusal> {
    check_direction(intent.direction.as_deref())?;
    if intent.source.trim().is_empty() {
        return Err(refuse("shape", "source 为空：无法在 grid 里寻址"));
    }
    if !in_dict(&CORE_RESERVED, &intent.action) && !["CHANGE", "SCROLL"].contains(&intent.action.as_str()) {
        return Err(refuse("dict", format!("action 不在字典里：{:?}", intent.action)));
    }
    if let Some(h) = &intent.intent_hint {
        if let Some(c) = &h.category {
            // T7③：业务结论不是"另一个 category"，是**物理层越权**。
            if BUSINESS_CONCLUSION_MARKERS.iter().any(|m| c.contains(m)) {
                return Err(refuse(
                    "T7-3",
                    format!("物理层不得写业务结论：category={c:?}"),
                ));
            }
            if !in_dict(&CATEGORIES, c) {
                return Err(refuse("dict", format!("category 不在符号字典里：{c:?}")));
            }
        }
        if let Some(t) = &h.target {
            if !in_dict(&LABELS, t) {
                return Err(refuse("dict", format!("target 不在符号字典里：{t:?}")));
            }
        }
        if let Some(c) = h.confidence {
            if !(0.0..=1.0).contains(&c) {
                return Err(refuse("shape", format!("intent_hint.confidence 越界：{c}")));
            }
        }
    }
    Ok(())
}

/// **唯一入口**：校验 → 确认门 → append-only 写入。
pub fn apply(
    path: &Path,
    period_id: &str,
    time: &str,
    intent: &PhysicalIntent,
    gate: &dyn ConfirmGate,
) -> Result<Applied, Refusal> {
    check_symbols(intent)?;
    gate.confirm(intent)?;

    let key = intent_key(intent);
    let rows = read_rows(path);
    if let Some(prev) = rows.iter().find(|r| r.period_id == period_id && r.key == key) {
        return Ok(Applied {
            id: format!("{period_id}#{}", prev.seq),
            seq: prev.seq,
            appended: false,
            route_priority: route_priority(intent),
            interpretation: interpret(intent),
        });
    }
    let seq = rows.iter().filter(|r| r.period_id == period_id).count() as u64;
    let row = IntentEvent {
        kind: INTENT_EVENT_TYPE.into(),
        period_id: period_id.into(),
        seq,
        time: time.into(),
        data: Data {
            source: intent.source.clone(),
            action: intent.action.clone(),
            value: intent.value.clone(),
            key: key.clone(),
            degradation: degradation(intent).map(str::to_string),
        },
    };
    append_row(path, &row)?;
    Ok(Applied {
        id: format!("{period_id}#{seq}"),
        seq,
        appended: true,
        route_priority: route_priority(intent),
        interpretation: interpret(intent),
    })
}

/// 图像上行：受控 `Semantic`，**任何字节都过不来**（T8①）。
pub fn apply_image(
    path: &Path,
    period_id: &str,
    time: &str,
    intent: &ImageIntent,
) -> Result<Applied, Refusal> {
    check_direction(intent.direction.as_deref())?;
    if intent.image_ref.trim().is_empty() {
        return Err(refuse("T8", "图像引用失效：image_ref 为空（不得静默跳过）"));
    }
    /* 2026-12-03：T8②③ 在**产品路径**上也要可判 —— 引用必须能解析成本地文件。
     * 不接这一步的话，"引用指向不存在的资源"只会在库层被拒，产品二进制照写不误。 */
    resolve_image(&intent.image_ref)?;
    if !in_dict(&SHAPES, &intent.semantic.shape) {
        return Err(refuse(
            "dict",
            format!("semantic.shape 不在白名单 {:?}：{:?}", SHAPES, intent.semantic.shape),
        ));
    }
    if let Some(l) = &intent.semantic.label {
        if !in_dict(&LABELS, l) {
            return Err(refuse("dict", format!("semantic.label 不在符号字典里：{l:?}")));
        }
    }
    for v in intent.semantic.bbox {
        if !v.is_finite() || !(0.0..=1_000_000.0).contains(&v) {
            return Err(refuse("shape", format!("bbox 越界或非有限：{v}")));
        }
    }
    let key = format!("image:{}:{}", intent.source, intent.image_ref);
    let rows = read_rows(path);
    if let Some(prev) = rows.iter().find(|r| r.period_id == period_id && r.key == key) {
        return Ok(Applied {
            id: format!("{period_id}#{}", prev.seq),
            seq: prev.seq,
            appended: false,
            route_priority: 0,
            interpretation: format!("IMAGE shape={}", intent.semantic.shape),
        });
    }
    let seq = rows.iter().filter(|r| r.period_id == period_id).count() as u64;
    let row = IntentEvent {
        kind: INTENT_EVENT_TYPE.into(),
        period_id: period_id.into(),
        seq,
        time: time.into(),
        data: Data {
            source: intent.source.clone(),
            action: "IMAGE".into(),
            value: serde_json::json!({
                "image_ref": intent.image_ref,
                "shape": intent.semantic.shape,
                "label": intent.semantic.label,
                "bbox": intent.semantic.bbox,
            }),
            key,
            degradation: None,
        },
    };
    append_row(path, &row)?;
    Ok(Applied {
        id: format!("{period_id}#{seq}"),
        seq,
        appended: true,
        route_priority: 0,
        interpretation: format!("IMAGE shape={}", intent.semantic.shape),
    })
}

fn append_row(path: &Path, row: &IntentEvent) -> Result<(), Refusal> {
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| refuse("io", format!("打不开事件流：{e}")))?;
    writeln!(
        f,
        "{}",
        serde_json::to_string(row).map_err(|e| refuse("io", format!("序列化失败：{e}")))?
    )
    .map_err(|e| refuse("io", format!("写入失败：{e}")))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct IntentEvent {
    #[serde(rename = "type")]
    kind: String,
    period_id: String,
    seq: u64,
    /// 与 `interaction/mode` 行同形。旧行没有这个键 ⇒ 默认空串（append-only 兼容）。
    #[serde(default)]
    time: String,
    data: Data,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Data {
    source: String,
    action: String,
    value: serde_json::Value,
    key: String,
    /// T7①：无 hint 时非空（"解释置信度降级"）；有 hint 时 `None`。
    #[serde(default)]
    degradation: Option<String>,
}

struct Row {
    period_id: String,
    seq: u64,
    key: String,
}

fn intent_key(i: &PhysicalIntent) -> String {
    format!("{}|{}|{}", i.source, i.action, serde_json::to_string(&i.value).unwrap_or_default())
}

fn read_rows(path: &Path) -> Vec<Row> {
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    text.lines()
        .filter_map(|l| serde_json::from_str::<IntentEvent>(l).ok())
        .filter(|e| e.kind == INTENT_EVENT_TYPE)
        .map(|e| Row { period_id: e.period_id, seq: e.seq, key: e.data.key })
        .collect()
}

/// 投影：事件流 → 可寻址的行（**唯一投影**，两个读者共用一个核心）。
///
/// `clock` 是**显式注入口**，只在这条投影上生效；它与 VISION:442 讨论的生产渲染管线
/// 时钟污染是**两条轴**（前者证明判据可红，后者是生产约束），不互相顶替。
pub fn project(path: &Path, clock: Option<u64>) -> Vec<String> {
    let mut out: Vec<String> = read_rows(path)
        .iter()
        .map(|r| format!("{}#{} {}", r.period_id, r.seq, r.key))
        .collect();
    if let Some(c) = clock {
        out.push(format!("ts:{c}"));
    }
    out
}

/* ───────── T8②③④：引用解析与语义理解（2026-12-03 授权 · 案 (b)） ─────────
 *
 * **降级范围（逐字，必须与实现一起读）**：CPPC `:300` ② 写「按 `image_ref` 能从**存储层**拉取原图」。
 * 本实现把「存储层」降级为**本地文件**（`file:` 前缀或裸路径），因此：
 *   · 能判：引用指向的**本地文件不存在 / 不可读 / 为空** ⇒ 具名拒（T8③ 完整可判）；
 *   · 不能判：远端引用（`http(s)://`、`blob:`、`s3://` 等）—— 本仓**没有凭据面**，
 *     不假装能取，也不静默跳过：一律具名拒「无凭据面，不解析远端引用」；
 *   · 影响：这是把「存储层」缩到「物理层自己的本地盘」，**不是**引入存储服务。
 *     要恢复远端义项，需凭据面 + 访问控制（面计数会变）⇒ 另件、另授权。
 */

/// 图像引用的解析结果：只有元数据，**永远不返回字节**（T8① 另一侧的守门）。
#[derive(Debug, Clone, PartialEq)]
pub struct ImageRef {
    /// 归一化后的本地路径。
    pub path: std::path::PathBuf,
    /// 该引用指向的字节数（只报数，不带内容）。
    pub len: u64,
}

fn is_remote(reference: &str) -> bool {
    ["http://", "https://", "blob:", "s3://", "gs://", "data:"]
        .iter()
        .any(|p| reference.starts_with(p))
}

/// T8②③：把 `image_ref` 解析成本地文件。**失效必须具名**，不得静默跳过。
pub fn resolve_image(reference: &str) -> Result<ImageRef, Refusal> {
    if reference.trim().is_empty() {
        return Err(refuse("T8", "图像引用失效：image_ref 为空（不得静默跳过）"));
    }
    if is_remote(reference) {
        return Err(refuse(
            "T8",
            format!("无凭据面，不解析远端引用：{reference}（存储层降级为本地文件，见模块注）"),
        ));
    }
    /* `file:///abs` 的规范形态：先脱 `file://`（留下 `/abs`），再脱 `file:`（留下相对路径）。
     * 原实现只脱 `file:` ⇒ `file:///abs` 会变成 `///abs`（多两级斜杠），这里修掉。 */
    let raw = if let Some(rest) = reference.strip_prefix("file://") {
        rest.to_string()
    } else {
        reference.strip_prefix("file:").unwrap_or(reference).to_string()
    };
    let raw = raw.as_str();
    let path = std::path::PathBuf::from(raw);
    let meta = std::fs::metadata(&path)
        .map_err(|e| refuse("T8", format!("图像引用失效：{}（{e}）", path.display())))?;
    if !meta.is_file() {
        return Err(refuse("T8", format!("图像引用失效：{} 不是文件", path.display())));
    }
    if meta.len() == 0 {
        return Err(refuse("T8", format!("图像引用失效：{} 为空文件", path.display())));
    }
    Ok(ImageRef { path, len: meta.len() })
}

/// T8④：**仅凭 `semantic`** 说明「画了什么形状、在哪画」——不接触像素、不读引用。
pub fn describe(semantic: &Semantic) -> String {
    format!(
        "shape={} label={} at=({:.0},{:.0}) size={:.0}x{:.0}",
        semantic.shape,
        semantic.label.as_deref().unwrap_or("-"),
        semantic.bbox[0],
        semantic.bbox[1],
        semantic.bbox[2],
        semantic.bbox[3]
    )
}
