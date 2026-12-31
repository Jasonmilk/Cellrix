//! **真链 agent**：把 Cellrix 的 stdio 协议与 anaphase 的 `/v1/chat`(SSE) 接起来。
//!
//! 为什么需要它：TUI 只会跟"会说 Cellrix 协议"的进程说话（`--exec <二进制>`），而 anaphase 暴露的是
//! HTTP SSE。没有这一层，界面只能连 `mock-agent`（桩），真模型只能 curl。
//!
//! 契约（与 `mock-agent` 同）：`CIB/1.0 MSGPACK\n` 头；帧 = 4 字节长度 + msgpack(struct map)。
//! 用户消息走 `ActionRequest.parameters.message`；回复以 `TextMessage*` 流 + `ActionResponse::Success` 收尾。

use anyhow::Result;
use cellrix_protocol::{
    ActionRequest, ActionResponse, AgentEvent, ApprovalPending, ApprovalResumeOutcome,
    ApprovalToolResult, CapabilityManifest, GridDefinition, GridSlot, IntentApplier, LayoutHints,
    NodeType, SecurityClass, SlotConstraint,
};
use futures_util::StreamExt;
use rmp_serde::Serializer as MsgPackSerializer;
use serde::Serialize;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::sync::Mutex;

mod webui;

const FORMAT_HEADER: &str = "CIB/1.0 MSGPACK\n";
/// 心跳 19 秒（协议默认），但**读端 5 秒超时** ⇒ 另有 200ms 的快照节拍让流不断
/// （与 `mock-agent` 同一节奏；少了它，界面会读到 "Read timeout" 并把它显示成"无法连接 agent"）。
const HEARTBEAT_SECS: u64 = 19;
const SNAPSHOT_TICK_MS: u64 = 200;

type Writer = std::sync::Arc<Mutex<tokio::io::Stdout>>;

fn encode<T: Serialize>(msg: &T) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    msg.serialize(&mut MsgPackSerializer::new(&mut buf).with_struct_map())?;
    Ok(buf)
}

async fn write_msg<T: Serialize>(w: &Writer, msg: &T) -> Result<()> {
    let body = encode(msg)?;
    let mut out = w.lock().await;
    out.write_all(&(body.len() as u32).to_le_bytes()).await?;
    out.write_all(&body).await?;
    out.flush().await?;
    Ok(())
}

fn slot(id: &str, c: SlotConstraint) -> GridSlot {
    GridSlot { id: id.into(), constraint: c, columns: Vec::new() }
}

fn approval_resume_action() -> cellrix_protocol::Action {
    cellrix_protocol::Action {
        id: "resume_approval".into(),
        label: "Resume one pending Critical tool call (requires operator approval in a real TTY)".into(),
        security_class: SecurityClass::Normal,
        lease_ms: None,
        parameters: serde_json::json!({ "request_id": { "type": "string" } }),
    }
}

/// 暴露给 WebUI 的动作面 = live-agent 真正实现的四个动作。
///
/// 上游 manifest 里原本声明了 `status` / `steer_message`，但 live-agent 从不
/// 处理它们；保留会让 WebUI 以为可调用。这里统一替换为真实动作定义，既过滤
/// 死动作，也把 `resume_session` / `set_model_preference` 的真实参数合同写明。
/// 不提供 approve / deny / freeze：唯一批准渠道是真实 TTY operator。
fn with_resume_approval(mut manifest: CapabilityManifest) -> CapabilityManifest {
    manifest.actions = vec![
        cellrix_protocol::Action {
            id: "send_message".into(),
            label: "Send".into(),
            security_class: SecurityClass::Normal,
            lease_ms: None,
            parameters: serde_json::json!({ "message": { "type": "string" } }),
        },
        cellrix_protocol::Action {
            id: "resume_session".into(),
            label: "Select a real conversation period as the continuation anchor".into(),
            security_class: SecurityClass::Normal,
            lease_ms: None,
            parameters: serde_json::json!({
                "conversation_id": { "type": "string" },
                "period_id": { "type": "string" },
                "index": { "type": "integer", "description": "legacy compatibility; still resolves to a real period_id" }
            }),
        },
        cellrix_protocol::Action {
            id: "set_model_preference".into(),
            label: "Set the model preference for the selected conversation".into(),
            security_class: SecurityClass::Normal,
            lease_ms: None,
            parameters: serde_json::json!({
                "mode": { "type": "string", "enum": ["default", "auto", "group", "manual"] },
                "conversation_id": { "type": "string" },
                "supplier_id": { "type": "string" },
                "model_id": { "type": "string" },
                "group_id": { "type": "string" }
            }),
        },
        approval_resume_action(),
    ];
    manifest
}

fn manifest() -> CapabilityManifest {
    with_resume_approval(CapabilityManifest {
        agent_name: "anaphase-live".into(),
        version: "0.1.0".into(),
        actions: Vec::new(),
        layout_hints: Some(LayoutHints {
            preferred_panels: Vec::new(),
            grid: Some(GridDefinition {
                rows: vec![
                    GridSlot {
                        id: "middle".into(),
                        constraint: SlotConstraint::Percentage(100.0),
                        columns: vec![
                            slot("sidebar", SlotConstraint::Percentage(26.0)),
                            /* **回落的 grid 必须与真链投影同形**（2026-12-11 实测）：
                             * 这里过去把 74% 给了 `chat`（输入行），而记录面板是 `conversation` 槽 ——
                             * 于是**上游一不可达**（正是最需要看得见记录的时候）记录面板整个消失：
                             * `snapshot` 读数 `Slot active nodes: chat / sidebar` 里没有 conversation，
                             * 屏上只剩一个写着 `[ Dialogue ]` 的空框。 */
                            slot("conversation", SlotConstraint::Percentage(74.0)),
                        ],
                    },
                    slot("chat", SlotConstraint::FixedLines(3)),
                    /* 计划（`{"calls":[…]}`）**归这里**，不进对话记录 —— 一事实两处表达，各归其位。 */
                    slot("trajectory", SlotConstraint::FixedLines(4)),
                ],
            }),
        }),
    })
}

/// **真链快照**（2026-12-09）：上游可达就用它的 `semantic_tree` + `metrics`，
/// 这样 TUI 看到的是**真 anaphase 的事实**，而不是这个夹具进程的想象。
/// 不可达 ⇒ `None`，调用方回落夹具**并在日志里具名**（"回落"必须可见）。
/// 取上游那一份事实（投影 + metrics + manifest）时，**"连不上"与"连上了但形状不对"必须分开**。
///
/// 为什么（2026-12-11）：过去两者都返回 `None` ⇒ 一律按"上游不可达"处理（回落夹具 / 累加不可达计数），
/// 于是"上游 200 但 `semantic_tree` 缺字段"在屏上与"上游 500"完全同形——两种病，一处读法。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BundleErr {
    /// 请求失败：连不上 / 非 2xx / 不是 JSON。
    Unreachable,
    /// 连上了，但响应**没有我们要的形状**（缺 `projection` / `semantic_tree` / `metrics`）。
    Malformed(&'static str),
}

async fn upstream_bundle(
    endpoint: &str,
) -> Result<(serde_json::Value, serde_json::Value, Option<cellrix_protocol::CapabilityManifest>), BundleErr> {
    let resp = reqwest::Client::builder().no_proxy().build().expect("local snapshot client")
        .get(format!("{endpoint}/v1/agent/snapshot"))
        .send()
        .await
        .map_err(|_| BundleErr::Unreachable)?;
    let v: serde_json::Value = resp.json().await.map_err(|_| BundleErr::Unreachable)?;
    // 优先取 `projection`（CI-144 投影）；旧形态 `snapshot.semantic_tree` 仍兼容。
    let proj = v
        .get("projection")
        .or_else(|| v.get("snapshot"))
        .ok_or(BundleErr::Malformed("响应里没有 projection/snapshot"))?;
    let manifest = v.get("manifest").and_then(|m| serde_json::from_value(m.clone()).ok());
    let tree = proj
        .get("semantic_tree")
        .cloned()
        .ok_or(BundleErr::Malformed("projection 缺 semantic_tree"))?;
    let metrics = proj
        .get("metrics")
        .cloned()
        .ok_or(BundleErr::Malformed("projection 缺 metrics"))?;
    Ok((tree, metrics, manifest))
}

/// 拉 `/v1/sessions` 的最近 N 条（**事实单源在 anaphase**，本地不缓存）。
/// 拉会话列表。**`None` = 取不到**（网络/状态码/解析任一失败），`Some(vec![])` = 真的 0 条。
///
/// 为什么必须分开（2026-12-11）：两者过去都返回 `Vec::new()` ⇒ 侧栏一律显示"会话（0）"，
/// 于是"上游没配/挂了"与"确实没有会话"在屏上**完全一样**（同族：跳过必须被计数）。
async fn fetch_sessions(endpoint: &str, n: usize) -> Option<Vec<String>> {
    let v = reqwest::get(format!("{endpoint}/v1/sessions"))
        .await
        .and_then(|r| r.error_for_status())
        .ok()?;
    let json = v.json::<serde_json::Value>().await.ok()?;
    if std::env::var("CELLRIX_SESS_TRACE").is_ok() {
        let n = json.get("periods").and_then(|p| p.as_array()).map(|a| a.len()).unwrap_or(0);
        eprintln!("[sessions] 拉到 {n} 条");
    }
    let arr = json.get("periods").and_then(|p| p.as_array())?;
    Some(arr.iter().take(n).map(|p| {
        let preview = p.get("preview").and_then(|x| x.as_str()).unwrap_or("");
        let id = p.get("period_id").and_then(|x| x.as_str()).unwrap_or("");
        let job = p.get("job_id").and_then(|x| x.as_str()).unwrap_or("");
        /* **按字符取，不按字节切**（2026-12-13 由 `no_byte_slices_on_text` 扩范围后抓到）：
         * 旧写法用方括号区间取 `period_id` 的前 13 个**字节**——只防越界、不防字符边界，
         * `period_id` 若含非 ASCII，一进会话面板就 panic。此前这条判据**没扫 `live-agent/src`**，
         * 所以看不见。（这段注释也不敢照抄那个写法：判据是文本模式匹配，会匹配到注释自己。） */
        format!(
            "{} {} → {}",
            id.chars().take(13).collect::<String>(),
            preview.chars().take(20).collect::<String>(),
            job
        )
    }).collect())
}

/// 会话面板的**标题**（唯一实现）：取不到 ≠ 0 条 ≠ 有内容。
fn sessions_label(sessions: &Option<Vec<String>>) -> &'static str {
    match sessions {
        None => "会话（取不到）",
        Some(v) if v.is_empty() => "会话（0）",
        Some(_) => "会话",
    }
}

/// 会话面板的**条目**：取不到时也**不留空面板而无话可说**——写一行具名原因。
fn sessions_branches(sessions: &Option<Vec<String>>) -> Vec<String> {
    match sessions {
        None => vec!["（/v1/sessions 取不到：网络或状态码失败）".to_string()],
        Some(v) => v.clone(),
    }
}

fn snapshot_with_sessions(
    turn: u64,
    plan: &str,
    model: &str,
    memory: &str,
    tools: &str,
    sessions: &Option<Vec<String>>,
) -> cellrix_protocol::SemanticSnapshot {
    let mut snap = snapshot(turn, plan, model, memory, tools);
    /* **空也要发**（2026-12-11）：面板不存在与"没有会话 / 取不到"在屏上同读数。
     * 标题与条目都走同一对函数（`sessions_label` / `sessions_branches`），三处调用不许各写一套。 */
    let mut n = IntentApplier::node(
        "sessions",
        NodeType::StateTree,
        sessions_label(sessions),
        serde_json::json!({ "branches": sessions_branches(sessions) }),
    );
    IntentApplier::set_slot_binding(&mut n, Some("sidebar".into()));
    IntentApplier::push_node(&mut snap, n);
    snap
}

/// 取最近 N 条的 `(period_id?, preview)`——**继续会话**只用 `period_id` 作唯一锚点。
/// 「继续第 N 条会话」用的列表：**`None` = 取不到**，`Some(vec![])` = 真的没有会话。
///
/// `job_id` 是派生摘要/展示字段，不作为恢复句柄；`period_id` 缺失保留 `None`，
/// 由 `resume_session` 具名报错，不静默回退到可能歧义的摘要（2026-12-30）。
async fn fetch_session_jobs(endpoint: &str, n: usize) -> Option<Vec<(Option<String>, String)>> {
    let v = reqwest::get(format!("{endpoint}/v1/sessions"))
        .await
        .and_then(|r| r.error_for_status())
        .ok()?;
    let json = v.json::<serde_json::Value>().await.ok()?;
    let arr = json.get("periods").and_then(|p| p.as_array())?;
    Some(arr.iter().take(n).map(|p| {
        (p.get("period_id").and_then(|x| x.as_str()).filter(|x| !x.is_empty()).map(str::to_string),
         p.get("preview").and_then(|x| x.as_str()).unwrap_or("").chars().take(20).collect())
    }).collect())
}

/// 恢复动作失败时**该说什么**（纯函数，两向可测）：取不到 ≠ 你点错了。
fn resume_error(sessions: &Option<Vec<(Option<String>, String)>>, idx: usize) -> String {
    match sessions {
        None => "会话列表取不到（/v1/sessions 失败）——不是「没有这一条」".to_string(),
        Some(list) => format!("没有第 {idx} 条会话（共 {} 条）", list.len()),
    }
}

fn snapshot(turn: u64, _plan: &str, model: &str, memory: &str, _tools: &str) -> cellrix_protocol::SemanticSnapshot {
    let mut snap = IntentApplier::snapshot("ready");
    let mut tree = IntentApplier::node(
        "tree_1",
        NodeType::StateTree,
        "Session",
        serde_json::json!({ "branches": [
                "anaphase",
                if model.is_empty() { "（未报告）" } else { model },
                if memory.is_empty() { "记忆（未报告）" } else { memory },
                format!("turn {turn}"),
            ] }),
    );
    IntentApplier::set_slot_binding(&mut tree, Some("sidebar".into()));
    let mut chat = IntentApplier::node(
        "chat_1",
        NodeType::ActionButton,
        "Dialogue",
        serde_json::json!({
            "text": "Type a message, then Enter",
            "needs_input": true,
            "action_id": "send_message",
        }),
    );
    IntentApplier::set_slot_binding(&mut chat, Some("chat".into()));
    /* **`tags_1` / `trail_1` 已删**（2026-12-11 · F1 收尾）：思考与工具现在是**消息里的块**
     * （`Blocks`），这两个夹具面板显示的是同一事实的第二份 ⇒ 删掉；工具/思考仍由
     * `ToolCallStart/End` 与 `TextMessageContent("thinking")` 事件进入块。
     * **删前已验**：真链与夹具两条路径的过程内容都由块承载。 */
    /* 条件节点的夹具（2026-12-09）：`guarded_1` 只在 `metrics.degraded > 0` 时出现。
     * 用途是**进程级读数**：真终端里必须看到 `[nodes:hidden 1]`，且面板标题不出现。
     * 它不替代真链，只把"条件挡下"这条链从离屏证明升到终端证明。 */
    let mut guarded = IntentApplier::node(
        "guarded_1",
        NodeType::TextPanel,
        "GUARDED-PANEL-MARKER",
        serde_json::json!({
            "text": "只有在降级时才该出现",
            "when": { "field": "degraded", "op": ">", "value": 0 }
        }),
    );
    IntentApplier::set_slot_binding(&mut guarded, Some("trajectory".into()));
    // `metrics` 无公开 setter ⇒ 用 wire 往返注入（只影响夹具）。
    snap = serde_json::from_value::<cellrix_protocol::SemanticSnapshot>(serde_json::json!({
        "epoch_time": snap.epoch_time(),
        "status": snap.status(),
        "metrics": { "degraded": 0 },
        "semantic_tree": serde_json::to_value(snap.semantic_tree()).unwrap_or_default(),
    }))
    .expect("snapshot wire 往返");
    /* **记录面板**（2026-12-11）：`id=history` 是渲染器记录面板钩子认的名字
     * （`renderer.rs` 在 `TextPanel` 分支之前拦下它），内容 `{"history": true}` 是那个钩子的契约。
     * 回落路径没有它 = 用户在上游抖动时**看不到任何对话**。 */
    let mut history = IntentApplier::node(
        "history",
        NodeType::TextPanel,
        "对话",
        serde_json::json!({ "history": true }),
    );
    IntentApplier::set_slot_binding(&mut history, Some("conversation".into()));
    IntentApplier::push_node(&mut snap, guarded);
    IntentApplier::push_node(&mut snap, tree);
    IntentApplier::push_node(&mut snap, chat);
    IntentApplier::push_node(&mut snap, history);
    /* **夹具自报身份**（2026-12-10）：没有这个标记时，"我在跑夹具还是真链"只能靠推断，
     * 而本周两次假绿都源于这个推断错了。真链的 projection.metrics 没有 `fixture` 键。
     *
     * **`degraded` 必须给**（2026-12-11 由 `[when:N dead]` 抓出来的）：下面的 `guarded_1` 声明了
     * `when degraded > 0`，而夹具的 metrics 里过去**没有 `degraded`** ⇒ 那条条件从来就是**死的**
     * （`GUARDED-PANEL-MARKER` 永远不可能出现，屏上却只报"隐藏 1"）。夹具自己声明了条件，
     * 就得提供它判的字段；给了 0 ⇒ 条件正常不成立（隐藏），改成 1 ⇒ 面板可复现地出现。
     * `CELLRIX_FIXTURE_DEGRADED=1` 就是那条"让条件成立"的开关——条件的两向都因此可在进程级复现。 */
    let degraded: f64 = std::env::var("CELLRIX_FIXTURE_DEGRADED")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0);
    serde_json::from_value::<cellrix_protocol::SemanticSnapshot>(serde_json::json!({
        "epoch_time": snap.epoch_time(),
        "status": snap.status(),
        "metrics": { "fixture": true, "degraded": degraded },
        "semantic_tree": serde_json::to_value(snap.semantic_tree()).unwrap_or_default(),
    }))
    .unwrap_or(snap)
}

/// **计划/答案分流闸**（2026-12-11 · P3 的硬判据：计划 JSON **不得进正文**）。
///
/// 旧做法是**事后**判：等流结束，看 `full.trim().starts_with('{')` 才知道刚才是计划还是答案。
/// 但每一块 delta 在到达时**已经转发**给视图了 ⇒ 计划文本先出现在对话记录里，
/// 靠收尾的权威回复**覆盖**才看不出来。覆盖是"最后谁说了算"，不是"从没出现过"。
///
/// 现在**首块即定**：
/// - 首块（去空白后）以 `{` 开头 ⇒ 判为**计划** ⇒ 本轮**一块都不转发**；答案取自收尾帧 `reply`；
/// - 其余 ⇒ 判为**答案** ⇒ 逐块照转发（打字机效果不变）。
///
/// **具名代价**：如果用户要的就是一段 JSON 答案（首字符 `{` 但不是计划），
/// 它会失去逐块上屏，改为收尾时一次性出现。名字写在这里，不藏在代码里。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StreamGate {
    Undecided,
    Plan,
    Answer,
}

impl StreamGate {
    fn new() -> Self {
        StreamGate::Undecided
    }

    /// 收一块 delta ⇒ **是否把它转发给视图**（空块永不转发、也不参与判定）。
    fn accepts(&mut self, delta: &str) -> bool {
        if delta.trim().is_empty() {
            return false;
        }
        if *self == StreamGate::Undecided {
            *self = if delta.trim_start().starts_with('{') {
                StreamGate::Plan
            } else {
                StreamGate::Answer
            };
        }
        *self == StreamGate::Answer
    }
}

/// 按**字符**切块（不按字节：中文会被切碎）。
/// **连续不可达的分级提示**（2026-12-11）：第 1 次就说话（低干扰），第 3 次升级为错误色
/// （`✗` 前缀由视图判定为错误行）。前两次完全静默 = "卡了三轮才报错"。
///
/// 抽成纯函数是因为它原来是内联的 if-else，而**跨轮计数**当时是个每轮归零的局部量
/// ⇒ `>= 3` 永远不可达（编译器 `value assigned is never read` 抓出来的）。
/// 现在：计数跨轮存在槽里，**判据（第几次说什么）在这里**，两向可测。
fn unreachable_notice(streak: u32) -> Option<String> {
    if streak == 0 {
        return None;
    }
    Some(if streak >= 3 {
        format!("✗ 上游暂不可达（连续 {streak} 轮）")
    } else {
        format!("上游重试中（连续 {streak} 轮不可达）")
    })
}

/// 取文本尾部 n 个**字符**（不按字节切，中文安全）。
fn tail_chars(s: &str, n: usize) -> String {
    let v: Vec<char> = s.chars().collect();
    /* **不用方括号区间**（2026-12-13）：虽然作用在 `Vec<char>` 上、语义没错，但
     * `no_byte_slices_on_text` 是**文本模式**判据，分不清 `Vec<char>` 与 `str`（所以这里也不照抄那种写法）。
     * 一旦把本文件加进 ALLOWED，**整份文件**都不再受它保护——扩范围时抓到的那个真实
     * 字节切片 bug 就再也抓不回来了（实测：加豁免后变异不再红）。所以改写法，不开豁免。 */
    v.iter().skip(v.len().saturating_sub(n)).collect()
}

/// 一条 `data: {...}` 行里的 delta（SSE 两种载荷都认：`delta` 与 `think`）。
/// 思考片段（`think`）：**只进轨迹带**（"正在想什么"），不进对话记录、不进 plan。
fn think_of(line: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(line.strip_prefix("data:")?.trim()).ok()?;
    v.get("think").and_then(|t| t.as_str()).filter(|t| !t.is_empty()).map(str::to_string)
}

fn delta_of(line: &str) -> Option<String> {
    let payload = line.strip_prefix("data:")?.trim();
    let v: serde_json::Value = serde_json::from_str(payload).ok()?;
    if let Some(d) = v.get("delta").and_then(|d| d.as_str()) {
        return Some(d.to_string());
    }
    None
}

/// 收尾帧里的 `model`（**上游自报**，ADR-0036：物理模型名不来自配置）。
fn model_of(line: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(line.strip_prefix("data:")?.trim()).ok()?;
    v.get("model").and_then(|m| m.as_str()).map(str::to_string)
}

/// 收尾帧的 `period_id`：**唯一续聊锚点**（下一轮仍用 `/v1/chat` 的 `job_id` 入参回传）。
/// legacy 与 Foundation 都只认这个字段；不读 `job_id`（可能是摘要）或 `replay_job_id`。
fn period_of(line: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(line.strip_prefix("data:")?.trim()).ok()?;
    v.get("period_id")
        .and_then(|p| p.as_str())
        .filter(|p| !p.is_empty())
        .map(str::to_string)
}

/// 收尾帧里的记忆摘要（`reachable(nodes=20, newest=…)`）：只**显示**，不进 prompt。
/// 工具结果的一行摘要（`calc ✓ 12ms · weather ✗ 40ms`）——**只显示**，正文不进界面。
fn tools_line(m: &serde_json::Value) -> Option<String> {
    let arr = m.get("tools")?.as_array()?;
    if arr.is_empty() { return None; }
    let parts: Vec<String> = arr.iter().map(|t| {
        let name = t.get("tool").and_then(|v| v.as_str()).unwrap_or("?");
        let ok = t.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
        let ms = t.get("ms").and_then(|v| v.as_u64()).unwrap_or(0);
        format!("{name} {} {ms}ms", if ok { "✓" } else { "✗" })
    }).collect();
    Some(parts.join(" · "))
}

/// 收尾帧里的工具行（`calc ✓ 12ms · …`）——**归"过程"带**，不进侧栏。
fn tools_of(line: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(line.strip_prefix("data:")?.trim()).ok()?;
    let m: serde_json::Value = serde_json::from_str(v.get("memory")?.as_str()?).ok()?;
    tools_line(&m)
}

fn memory_of(line: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(line.strip_prefix("data:")?.trim()).ok()?;
    let m: serde_json::Value = serde_json::from_str(v.get("memory")?.as_str()?).ok()?;
    let nodes = m.get("nodes")?.as_u64()?;
    let clock = m.get("newest").and_then(|t| t.as_str())
        .and_then(|t| t.split('T').nth(1)).map(|t| t.chars().take(5).collect::<String>())
        .unwrap_or_else(|| "-".to_string());
    Some(format!("记忆 {nodes} · {clock}"))
}

fn reply_of(line: &str) -> Option<String> {
    let payload = line.strip_prefix("data:")?.trim();
    let v: serde_json::Value = serde_json::from_str(payload).ok()?;
    v.get("reply").and_then(|r| r.as_str()).map(str::to_string)
}

enum ChatOutcome {
    Reply(String),
    ApprovalPending(ApprovalPending),
}

fn check_exact_fields(
    obj: &serde_json::Map<String, serde_json::Value>,
    allowed: &[&str],
    ctx: &str,
) -> std::result::Result<(), String> {
    for key in obj.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("{ctx}: unexpected field `{key}`"));
        }
    }
    for key in allowed {
        if !obj.contains_key(*key) {
            return Err(format!("{ctx}: missing field `{key}`"));
        }
    }
    Ok(())
}

fn req_string(
    obj: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    ctx: &str,
) -> std::result::Result<String, String> {
    obj.get(key)
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| format!("{ctx}.{key}: expected string"))
}

fn req_bool(
    obj: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    ctx: &str,
) -> std::result::Result<bool, String> {
    obj.get(key)
        .and_then(|v| v.as_bool())
        .ok_or_else(|| format!("{ctx}.{key}: expected bool"))
}

fn req_u64(
    obj: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    ctx: &str,
) -> std::result::Result<u64, String> {
    obj.get(key)
        .and_then(|v| v.as_u64())
        .ok_or_else(|| format!("{ctx}.{key}: expected non-negative integer"))
}

fn opt_string(
    obj: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    ctx: &str,
) -> std::result::Result<Option<String>, String> {
    match obj.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(format!("{ctx}.{key}: expected string")),
    }
}

fn opt_bool(
    obj: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    ctx: &str,
) -> std::result::Result<Option<bool>, String> {
    match obj.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(format!("{ctx}.{key}: expected bool")),
    }
}

/// 严格解析 Anaphase 428 公开 pending JSON：
/// - 顶层、`approval`、`resume` 只接受契约列出的字段（含未知/额外字段即具名失败，含 handle 字段）；
/// - 顶层与 `approval` 的公开字段必须一致；`resume` 必须是 POST `/v1/approvals/resume` 且 body 仅 request_id；
/// - 不做任何默认填充或伪造，坏 JSON/缺字段一律 Err。
fn parse_approval_pending(text: &str) -> std::result::Result<ApprovalPending, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("invalid JSON: {e}"))?;
    let obj = value.as_object().ok_or_else(|| "response is not a JSON object".to_string())?;
    check_exact_fields(
        obj,
        &[
            "runtime",
            "status",
            "done",
            "success",
            "pending",
            "error",
            "reason",
            "approval",
            "request_id",
            "tool",
            "expires_at_ms",
            "action_fingerprint",
            "critical_reason",
            "operator_hint",
            "resume",
        ],
        "approval_pending",
    )?;
    if req_string(obj, "runtime", "approval_pending")? != "foundation" {
        return Err("approval_pending.runtime: expected `foundation`".into());
    }
    if req_string(obj, "status", "approval_pending")? != "approval_pending" {
        return Err("approval_pending.status: expected `approval_pending`".into());
    }
    if req_bool(obj, "done", "approval_pending")? {
        return Err("approval_pending.done: expected false".into());
    }
    if req_bool(obj, "success", "approval_pending")? {
        return Err("approval_pending.success: expected false".into());
    }
    if !req_bool(obj, "pending", "approval_pending")? {
        return Err("approval_pending.pending: expected true".into());
    }
    if req_string(obj, "error", "approval_pending")? != "approval_pending"
        || req_string(obj, "reason", "approval_pending")? != "approval_pending"
    {
        return Err("approval_pending.error/reason: expected `approval_pending`".into());
    }

    let appr = obj
        .get("approval")
        .and_then(|v| v.as_object())
        .ok_or_else(|| "approval_pending.approval: expected object".to_string())?;
    check_exact_fields(
        appr,
        &[
            "request_id",
            "tool",
            "expires_at_ms",
            "action_fingerprint",
            "critical_reason",
            "operator_hint",
        ],
        "approval_pending.approval",
    )?;
    let pending = ApprovalPending {
        request_id: req_string(appr, "request_id", "approval_pending.approval")?,
        tool: req_string(appr, "tool", "approval_pending.approval")?,
        expires_at_ms: req_u64(appr, "expires_at_ms", "approval_pending.approval")?,
        action_fingerprint: req_string(appr, "action_fingerprint", "approval_pending.approval")?,
        critical_reason: req_string(appr, "critical_reason", "approval_pending.approval")?,
        operator_hint: req_string(appr, "operator_hint", "approval_pending.approval")?,
    };
    if pending.request_id.trim().is_empty()
        || pending.tool.trim().is_empty()
        || pending.action_fingerprint.trim().is_empty()
        || pending.operator_hint.trim().is_empty()
    {
        return Err("approval_pending.approval: empty required field".into());
    }
    if pending.request_id.len() > 256
        || pending.request_id.chars().any(|c| c.is_control())
    {
        return Err("approval_pending.approval.request_id: invalid".into());
    }

    // 顶层重复字段必须与 approval 一致（单一投影，防止两个来源被拼接）。
    if req_string(obj, "request_id", "approval_pending")? != pending.request_id {
        return Err("approval_pending.request_id: does not match approval".into());
    }
    if req_string(obj, "tool", "approval_pending")? != pending.tool {
        return Err("approval_pending.tool: does not match approval".into());
    }
    if req_u64(obj, "expires_at_ms", "approval_pending")? != pending.expires_at_ms {
        return Err("approval_pending.expires_at_ms: does not match approval".into());
    }
    if req_string(obj, "action_fingerprint", "approval_pending")? != pending.action_fingerprint {
        return Err("approval_pending.action_fingerprint: does not match approval".into());
    }
    if req_string(obj, "critical_reason", "approval_pending")? != pending.critical_reason {
        return Err("approval_pending.critical_reason: does not match approval".into());
    }
    if req_string(obj, "operator_hint", "approval_pending")? != pending.operator_hint {
        return Err("approval_pending.operator_hint: does not match approval".into());
    }

    let resume = obj
        .get("resume")
        .and_then(|v| v.as_object())
        .ok_or_else(|| "approval_pending.resume: expected object".to_string())?;
    check_exact_fields(resume, &["method", "path", "body"], "approval_pending.resume")?;
    if req_string(resume, "method", "approval_pending.resume")? != "POST" {
        return Err("approval_pending.resume.method: expected `POST`".into());
    }
    if req_string(resume, "path", "approval_pending.resume")? != "/v1/approvals/resume" {
        return Err("approval_pending.resume.path: expected `/v1/approvals/resume`".into());
    }
    let body = resume
        .get("body")
        .and_then(|v| v.as_object())
        .ok_or_else(|| "approval_pending.resume.body: expected object".to_string())?;
    check_exact_fields(body, &["request_id"], "approval_pending.resume.body")?;
    if req_string(body, "request_id", "approval_pending.resume.body")? != pending.request_id {
        return Err("approval_pending.resume.body.request_id: does not match pending".into());
    }
    Ok(pending)
}

fn parse_tool_result(value: &serde_json::Value) -> std::result::Result<ApprovalToolResult, String> {
    let obj = value
        .as_object()
        .ok_or_else(|| "result: expected object".to_string())?;
    check_exact_fields(obj, &["ok", "data", "error", "duration_ms"], "result")?;
    Ok(ApprovalToolResult {
        ok: req_bool(obj, "ok", "result")?,
        data: obj.get("data").cloned().unwrap_or(serde_json::Value::Null),
        error: req_string(obj, "error", "result")?,
        duration_ms: req_u64(obj, "duration_ms", "result")?,
    })
}

fn parse_resume_outcome(
    requested_id: &str,
    http_status: u16,
    text: &str,
) -> std::result::Result<ApprovalResumeOutcome, String> {
    if http_status == 428 {
        let pending = parse_approval_pending(text)
            .map_err(|e| format!("approval_pending_malformed: {e}"))?;
        return Ok(ApprovalResumeOutcome {
            http_status,
            status: "approval_pending".into(),
            success: false,
            resumed: false,
            executed: false,
            pending: true,
            ok: None,
            request_id: pending.request_id.clone(),
            tool: Some(pending.tool.clone()),
            period_id: None,
            journal_path: None,
            journal_error: None,
            error: Some("approval_pending".into()),
            detail: None,
            result: None,
            pending_approval: Some(pending),
        });
    }

    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("invalid JSON: {e}"))?;
    let obj = value.as_object().ok_or_else(|| "response is not a JSON object".to_string())?;
    for key in obj.keys() {
        if ![
            "runtime",
            "status",
            "done",
            "success",
            "ok",
            "resumed",
            "executed",
            "pending",
            "tool",
            "request_id",
            "period_id",
            "journal_path",
            "journal_error",
            "result",
            "error",
            "detail",
        ]
        .contains(&key.as_str())
        {
            return Err(format!("approval_resume: unexpected field `{key}`"));
        }
    }
    let status = match opt_string(obj, "status", "approval_resume")? {
        Some(s) if !s.trim().is_empty() => s,
        Some(_) => return Err("approval_resume.status: empty".into()),
        None => opt_string(obj, "error", "approval_resume")?
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| "approval_resume.status: missing (and no error code)".to_string())?,
    };
    let body_success = req_bool(obj, "success", "approval_resume")?;
    let resumed = req_bool(obj, "resumed", "approval_resume")?;
    let executed = req_bool(obj, "executed", "approval_resume")?;
    let pending = opt_bool(obj, "pending", "approval_resume")?.unwrap_or(false);
    let ok = opt_bool(obj, "ok", "approval_resume")?;
    let request_id = match opt_string(obj, "request_id", "approval_resume")? {
        Some(id) if id != requested_id => {
            return Err("approval_resume.request_id: does not match request".into());
        }
        Some(id) => id,
        None => requested_id.to_string(),
    };
    let result = match obj.get("result") {
        None | Some(serde_json::Value::Null) => None,
        Some(v) => Some(parse_tool_result(v)?),
    };
    let journal_error = opt_string(obj, "journal_error", "approval_resume")?;
    let error = opt_string(obj, "error", "approval_resume")?;
    let detail = opt_string(obj, "detail", "approval_resume")?;

    if http_status == 200 {
        let expected_success = match status.as_str() {
            "tool_completed" => true,
            "tool_failed" => false,
            _ => return Err(format!("approval_resume.status: unexpected 200 status `{status}`")),
        };
        if body_success != expected_success
            || executed != true
            || pending
            || !resumed
        {
            return Err("approval_resume: inconsistent 200 outcome fields".into());
        }
        if let Some(flag) = ok {
            if flag != expected_success {
                return Err("approval_resume.ok: inconsistent with success".into());
            }
        }
        let res = result
            .as_ref()
            .ok_or_else(|| "approval_resume.result: missing on 200".to_string())?;
        if res.ok != expected_success {
            return Err("approval_resume.result.ok: inconsistent with status".into());
        }
    } else {
        if body_success {
            return Err(format!("approval_resume: HTTP {http_status} reported success"));
        }
        if executed && result.is_none() {
            return Err("approval_resume.result: missing when executed=true".into());
        }
        if http_status == 500
            && status == "approval_resume_journal_failed"
            && executed
            && journal_error.as_deref().unwrap_or_default().trim().is_empty()
        {
            return Err("approval_resume.journal_error: missing on executed journal failure".into());
        }
    }

    Ok(ApprovalResumeOutcome {
        http_status,
        status,
        success: http_status == 200 && body_success,
        resumed,
        executed,
        pending,
        ok,
        request_id,
        tool: opt_string(obj, "tool", "approval_resume")?,
        period_id: opt_string(obj, "period_id", "approval_resume")?,
        journal_path: opt_string(obj, "journal_path", "approval_resume")?,
        journal_error,
        error,
        detail,
        result,
        pending_approval: None,
    })
}

fn parse_resume_request(params: &serde_json::Value) -> std::result::Result<String, String> {
    let obj = params
        .as_object()
        .ok_or_else(|| "parameters must be an object with only request_id".to_string())?;
    if obj.len() != 1 || !obj.contains_key("request_id") {
        return Err("resume_approval accepts only request_id".into());
    }
    let id = obj
        .get("request_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "request_id must be a string".to_string())?
        .trim();
    if id.is_empty() || id.len() > 256 || id.chars().any(|c| c.is_control()) {
        return Err("request_id is invalid".into());
    }
    Ok(id.to_string())
}

/// 显式续接动作：每次用户动作只 POST 一次 `/v1/approvals/resume`，body 仅 request_id。
/// 不重新调用 chat/模型，也不做任何自动重试。
async fn request_resume(endpoint: &str, params: &serde_json::Value) -> ActionResponse {
    let request_id = match parse_resume_request(params) {
        Ok(id) => id,
        Err(e) => {
            return ActionResponse::Failure {
                error: format!("bad_request: {e}"),
                recoverable: false,
            }
        }
    };
    let resp = match reqwest::Client::builder()
        .no_proxy()
        .build()
        .expect("local approval client")
        .post(format!("{endpoint}/v1/approvals/resume"))
        .json(&serde_json::json!({ "request_id": request_id }))
        .send()
        .await
    {
        Ok(resp) => resp,
        Err(e) => {
            return ActionResponse::Failure {
                error: format!("approval_resume_request_failed: {e}"),
                recoverable: false,
            }
        }
    };
    let http_status = resp.status().as_u16();
    let text = resp.text().await.unwrap_or_default();
    match parse_resume_outcome(&request_id, http_status, &text) {
        Ok(outcome) => ActionResponse::ApprovalResume { outcome },
        Err(e) => ActionResponse::Failure {
            error: format!("approval_resume_bad_response: HTTP {http_status}: {e}"),
            recoverable: false,
        },
    }
}

async fn fetch_runtime_kind(endpoint: &str) -> Option<String> {
    let client = reqwest::Client::builder().no_proxy().build().ok()?;
    let resp = client.get(format!("{endpoint}/v1/runtime/info")).send().await.ok()?.error_for_status().ok()?;
    let v: serde_json::Value = resp.json().await.ok()?;
    v.get("runtime").and_then(|r| r.as_str()).map(str::to_string)
}

fn clean_param_str(v: &serde_json::Value, key: &str) -> std::result::Result<String, String> {
    let raw = v.as_str().ok_or_else(|| format!("{key} must be a string"))?;
    let s = raw.trim();
    if s.len() > 256 {
        return Err(format!("{key} is too long (max 256 bytes)"));
    }
    if s.chars().any(char::is_control) {
        return Err(format!("{key} must not contain control characters"));
    }
    Ok(s.to_string())
}

async fn root_for_period(endpoint: &str, period_id: &str) -> Option<String> {
    let doc = webui::fetch_sessions_doc(endpoint, None).await?;
    let rows = webui::parse_periods(&doc);
    webui::root_of(&rows, period_id)
}

async fn handle_resume_session(
    endpoint: &str,
    params: &serde_json::Value,
    job_slot: &std::sync::Arc<Mutex<Option<String>>>,
    root_slot: &std::sync::Arc<Mutex<Option<String>>>,
) -> ActionResponse {
    let Some(obj) = params.as_object() else {
        return ActionResponse::Failure { error: "invalid_parameters: resume_session expects an object".into(), recoverable: true };
    };
    for key in obj.keys() {
        if !["conversation_id", "period_id", "index"].contains(&key.as_str()) {
            return ActionResponse::Failure { error: format!("invalid_parameters: unknown field `{key}`"), recoverable: true };
        }
    }
    let has_new = obj.contains_key("conversation_id") || obj.contains_key("period_id");
    if has_new {
        if obj.contains_key("index") {
            return ActionResponse::Failure {
                error: "invalid_parameters: use either {conversation_id, period_id} or legacy {index}, not both".into(),
                recoverable: true,
            };
        }
        let cid = match obj.get("conversation_id") {
            Some(v) => match clean_param_str(v, "conversation_id") {
                Ok(s) => s,
                Err(e) => return ActionResponse::Failure { error: format!("invalid_parameters: {e}"), recoverable: true },
            },
            None => return ActionResponse::Failure { error: "invalid_parameters: conversation_id is required".into(), recoverable: true },
        };
        let pid = match obj.get("period_id") {
            Some(v) => match clean_param_str(v, "period_id") {
                Ok(s) => s,
                Err(e) => return ActionResponse::Failure { error: format!("invalid_parameters: {e}"), recoverable: true },
            },
            None => return ActionResponse::Failure { error: "invalid_parameters: period_id is required".into(), recoverable: true },
        };
        if cid.is_empty() && pid.is_empty() {
            *job_slot.lock().await = None;
            *root_slot.lock().await = None;
            eprintln!("[live-agent] 新会话：清空 period 锚点与当前会话根");
            return ActionResponse::Success { message: "已切换到新会话".into() };
        }
        if cid.is_empty() || pid.is_empty() {
            return ActionResponse::Failure {
                error: "invalid_parameters: conversation_id and period_id must both be empty (new chat) or both non-empty".into(),
                recoverable: true,
            };
        }
        let Some(doc) = webui::fetch_sessions_doc(endpoint, None).await else {
            return ActionResponse::Failure { error: "sessions_unavailable: /v1/sessions 取不到，无法校验会话归属".into(), recoverable: true };
        };
        let mut rows = webui::parse_periods(&doc);
        if let Err(_e) = webui::validate_selection(&rows, &cid, &pid) {
            // Selection may be outside the default window; retry once with a wide read.
            if let Some(wide) = webui::fetch_sessions_doc(endpoint, Some(2000)).await {
                rows = webui::parse_periods(&wide);
            }
        }
        if let Err(e) = webui::validate_selection(&rows, &cid, &pid) {
            return ActionResponse::Failure { error: format!("invalid_selection: {e}"), recoverable: true };
        }
        *job_slot.lock().await = Some(pid.clone());
        *root_slot.lock().await = Some(cid.clone());
        eprintln!("[live-agent] 选中会话: root={cid} period={pid}");
        return ActionResponse::Success { message: format!("已选会话 {cid}，period 锚点 {pid}") };
    }
    // Legacy `{index}` compatibility: still resolves to a real period_id anchor.
    let idx = match obj.get("index").and_then(|v| v.as_u64()) {
        Some(i) => i as usize,
        None => {
            return ActionResponse::Failure {
                error: "invalid_parameters: expected {conversation_id, period_id} (or legacy {index})".into(),
                recoverable: true,
            }
        }
    };
    let list = fetch_session_jobs(endpoint, 8).await;
    match list.as_ref().and_then(|l| l.get(idx)) {
        Some((Some(period), preview)) => {
            *job_slot.lock().await = Some(period.clone());
            if let Some(root) = root_for_period(endpoint, period).await {
                *root_slot.lock().await = Some(root);
            }
            eprintln!("[live-agent] 继续会话: period={period} preview={preview}");
            ActionResponse::Success { message: format!("继续会话 {period}") }
        }
        Some((None, _)) => ActionResponse::Failure {
            error: format!("第 {idx} 条会话缺少 period_id，无法恢复（不回退到 job_id 摘要）"),
            recoverable: true,
        },
        None => ActionResponse::Failure { error: resume_error(&list, idx), recoverable: true },
    }
}

async fn handle_set_model_preference(
    endpoint: &str,
    params: &serde_json::Value,
    root_slot: &std::sync::Arc<Mutex<Option<String>>>,
) -> ActionResponse {
    let Some(obj) = params.as_object() else {
        return ActionResponse::Failure { error: "invalid_parameters: set_model_preference expects an object".into(), recoverable: true };
    };
    for key in obj.keys() {
        if !["mode", "conversation_id", "supplier_id", "model_id", "group_id"].contains(&key.as_str()) {
            return ActionResponse::Failure { error: format!("invalid_parameters: unknown field `{key}`"), recoverable: true };
        }
    }
    let mode = match obj.get("mode").map(|v| clean_param_str(v, "mode")) {
        Some(Ok(m)) if !m.is_empty() => m,
        Some(Err(e)) => return ActionResponse::Failure { error: format!("invalid_parameters: {e}"), recoverable: true },
        _ => return ActionResponse::Failure { error: "invalid_parameters: mode is required".into(), recoverable: true },
    };
    let field = |key: &str| -> std::result::Result<Option<String>, String> {
        match obj.get(key) {
            None | Some(serde_json::Value::Null) => Ok(None),
            Some(v) => clean_param_str(v, key).map(|s| if s.is_empty() { None } else { Some(s) }),
        }
    };
    let cid_param = match field("conversation_id") {
        Ok(v) => v,
        Err(e) => return ActionResponse::Failure { error: format!("invalid_parameters: {e}"), recoverable: true },
    };
    let supplier_id = match field("supplier_id") {
        Ok(v) => v,
        Err(e) => return ActionResponse::Failure { error: format!("invalid_parameters: {e}"), recoverable: true },
    };
    let model_id = match field("model_id") {
        Ok(v) => v,
        Err(e) => return ActionResponse::Failure { error: format!("invalid_parameters: {e}"), recoverable: true },
    };
    let group_id = match field("group_id") {
        Ok(v) => v,
        Err(e) => return ActionResponse::Failure { error: format!("invalid_parameters: {e}"), recoverable: true },
    };
    let current = root_slot.lock().await.clone();
    let target = match cid_param {
        Some(cid) => match &current {
            Some(root) if root == &cid => Some(cid),
            _ => {
                return ActionResponse::Failure {
                    error: "conversation_not_selected: conversation_id does not match the selected conversation".into(),
                    recoverable: true,
                }
            }
        },
        None => current,
    };
    let mut payload = serde_json::json!({ "mode": mode });
    if let Some(root) = &target {
        payload["conversation_id"] = serde_json::json!(root);
    }
    match mode.as_str() {
        "default" | "auto" => {
            if supplier_id.is_some() || model_id.is_some() || group_id.is_some() {
                return ActionResponse::Failure {
                    error: format!("invalid_parameters: mode `{mode}` must not include supplier_id, model_id or group_id"),
                    recoverable: true,
                };
            }
        }
        "manual" => {
            if supplier_id.is_none() || model_id.is_none() || group_id.is_some() {
                return ActionResponse::Failure {
                    error: "invalid_parameters: manual mode requires supplier_id and model_id (and no group_id)".into(),
                    recoverable: true,
                };
            }
            payload["supplier_id"] = serde_json::json!(supplier_id.unwrap_or_default());
            payload["model_id"] = serde_json::json!(model_id.unwrap_or_default());
        }
        "group" => {
            if group_id.is_none() || supplier_id.is_some() || model_id.is_some() {
                return ActionResponse::Failure {
                    error: "invalid_parameters: group mode requires group_id (and no supplier_id/model_id)".into(),
                    recoverable: true,
                };
            }
            payload["group_id"] = serde_json::json!(group_id.unwrap_or_default());
        }
        other => {
            return ActionResponse::Failure {
                error: format!("invalid_mode: `{other}` (expected default|auto|group|manual)"),
                recoverable: true,
            }
        }
    }
    let client = reqwest::Client::builder().no_proxy().build().expect("local model preference client");
    let resp = match client.post(format!("{endpoint}/v1/model-preference")).json(&payload).send().await {
        Ok(r) => r,
        Err(e) => return ActionResponse::Failure { error: format!("model_preference_request_failed: {e}"), recoverable: true },
    };
    let http_status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let parsed: std::result::Result<serde_json::Value, _> = serde_json::from_str(&text);
    let v = match parsed {
        Ok(v) => v,
        Err(e) => return ActionResponse::Failure { error: format!("model_preference_bad_response: HTTP {http_status}: {e}"), recoverable: true },
    };
    if !http_status.is_success() || v.get("ok").and_then(|x| x.as_bool()) != Some(true) {
        let code = v.get("error").and_then(|x| x.as_str()).unwrap_or("unknown");
        let detail = v.get("detail").and_then(|x| x.as_str()).unwrap_or("");
        return ActionResponse::Failure {
            error: format!("model_preference_rejected: HTTP {} {code}: {detail}", http_status.as_u16()),
            recoverable: true,
        };
    }
    let expected_cid = target.clone().unwrap_or_default();
    if v.get("conversation_id").and_then(|x| x.as_str()).unwrap_or("") != expected_cid {
        return ActionResponse::Failure {
            error: "model_preference_response_mismatch: conversation_id changed".into(),
            recoverable: false,
        };
    }
    let pref = v.get("preference");
    let canonical = match mode.as_str() {
        "default" => pref.map(|p| p.is_null()).unwrap_or(true),
        "auto" | "group" | "manual" => pref.and_then(|p| p.get("mode")).and_then(|m| m.as_str()) == Some(mode.as_str()),
        _ => false,
    };
    if !canonical {
        return ActionResponse::Failure {
            error: format!("model_preference_response_mismatch: expected mode `{mode}`"),
            recoverable: false,
        };
    }
    let message = v
        .get("message")
        .and_then(|m| m.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| format!("模型偏好已保存（{mode}）；下一个 Turn 生效"));
    eprintln!("[live-agent] 模型偏好: root={:?} mode={mode} saved=true", target);
    ActionResponse::Success { message }
}

#[allow(clippy::too_many_arguments)]
async fn refresh_and_push(
    w: &Writer,
    endpoint: &str,
    snapshot_slot: &std::sync::Arc<Mutex<Option<cellrix_protocol::SemanticSnapshot>>>,
    root_slot: &std::sync::Arc<Mutex<Option<String>>>,
    job_slot: &std::sync::Arc<Mutex<Option<String>>>,
    active_model_slot: &std::sync::Arc<Mutex<Option<serde_json::Value>>>,
) {
    let Some(base) = snapshot_slot.lock().await.clone() else { return };
    let root = root_slot.lock().await.clone();
    let anchor = job_slot.lock().await.clone();
    let active = active_model_slot.lock().await.clone();
    let doc = webui::fetch_sessions_doc(endpoint, None).await;
    if doc.is_none() {
        eprintln!("[live-agent] snapshot refresh: /v1/sessions unavailable; sessions marked unavailable");
    }
    let pref = match webui::fetch_model_preference(endpoint, root.as_deref()).await {
        Ok(p) => Some(p),
        Err(e) => {
            eprintln!("[live-agent] snapshot refresh: model preference unavailable ({e}); keeping prior value");
            None
        }
    };
    let conv = match &root {
        Some(r) => match &doc {
            Some(d) => {
                let rows = webui::parse_periods(d);
                match webui::build_conversation(endpoint, &rows, r).await {
                    Ok(v) => Some(v),
                    Err(e) => {
                        eprintln!("[live-agent] snapshot refresh: conversation projection unavailable ({e}); keeping prior value");
                        None
                    }
                }
            }
            None => None,
        },
        None => Some(webui::empty_conversation()),
    };
    let snap = webui::apply_snapshot(&base, doc.as_ref(), root.as_deref(), anchor.as_deref(), pref, conv, active);
    *snapshot_slot.lock().await = Some(snap.clone());
    let _ = write_msg(w, &AgentEvent::Snapshot(snap)).await;
}

fn active_model_from_route(route: Option<&serde_json::Value>, model: Option<&str>) -> Option<serde_json::Value> {
    let model_id = route
        .and_then(|r| r.get("model_id"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .or(model.filter(|s| !s.is_empty()))?;
    let mut out = serde_json::json!({ "model": model_id });
    if let Some(r) = route {
        if let Some(v) = r.get("model_id").and_then(|v| v.as_str()) {
            out["model_id"] = serde_json::json!(v);
        }
        if let Some(v) = r.get("supplier_id").and_then(|v| v.as_str()) {
            out["supplier_id"] = serde_json::json!(v);
        }
        if let Some(v) = r.get("policy").and_then(|v| v.as_str()) {
            out["policy"] = serde_json::json!(v);
        }
        if let Some(v) = r.get("mode").and_then(|v| v.as_str()) {
            out["mode"] = serde_json::json!(v);
        }
    }
    Some(out)
}

async fn answer(
    w: &Writer,
    plan_slot: &std::sync::Arc<Mutex<String>>,
    model_slot: &std::sync::Arc<Mutex<String>>,
    job_slot: &std::sync::Arc<Mutex<Option<String>>>,
    root_slot: &std::sync::Arc<Mutex<Option<String>>>,
    active_model_slot: &std::sync::Arc<Mutex<Option<serde_json::Value>>>,
    mem_slot: &std::sync::Arc<Mutex<String>>,
    think_slot: &std::sync::Arc<Mutex<String>>,
    tools_slot: &std::sync::Arc<Mutex<String>>,
    /* **连续不可达次数**（2026-12-11 由编译器的 `value assigned is never read` 抓出）：
     * 它过去是本函数里的**局部量**，每轮进来都归零 ⇒ `>= 3` 那条升级提示**永远不可能触发**，
     * 而"第 3 次升级为错误色"是写死在代码里的设计。现在它跨轮存在这个槽里。 */
    streak_slot: &std::sync::Arc<Mutex<u32>>,
    endpoint: &str,
    message: &str,
    turn: u64,
    job: Option<&str>,
    real_chain: bool,
    foundation_mode: bool,
) -> Result<ChatOutcome> {
    let resp = reqwest::Client::builder().no_proxy().build().expect("local chat client")
        .post(format!("{endpoint}/v1/chat"))
        .header("Accept", "text/event-stream")
        .json(&match job {
            Some(j) => serde_json::json!({ "message": message, "job_id": j }),
            None => serde_json::json!({ "message": message }),
        })
        .send()
        .await?;
    let status = resp.status();
    if status.as_u16() == 428 {
        let body = resp.text().await.unwrap_or_default();
        let pending = parse_approval_pending(&body)
            .map_err(|e| anyhow::anyhow!("approval_pending_malformed: {e}"))?;
        return Ok(ChatOutcome::ApprovalPending(pending));
    }
    if !status.is_success() {
        anyhow::bail!("anaphase {} ⇒ {}", status, resp.text().await.unwrap_or_default());
    }

    /* **更正（2026-12-11）**：`delta` 是**答案正文**、`think` 才是模型的**推理**（实测：
     * think="用户问了两个问题：…" · delta="1+1 等于 2。关于我的身份…"）。早期此处把两者弄反过。
     * 旧注释（保留作为历史）说 delta 是推理计划——那是当时的实况（模型只回流计划），不是通例。
     * 答案在收尾帧 `reply` 里；把 delta 上屏会让人看到 JSON 而看不到答案。
     * 事件流与动作响应又走两条通道、没有共同 id ⇒ 两者同屏会重复/错序。
     * 取舍：**先保证"看到的就是答案"**；打字机效果等有共同 id 再开。 */
    let _ = format!("t{turn}");
    let mut rest = String::new();
    let mut full = String::new();
    let mut gate = StreamGate::new();
    let mut reply: Option<String> = None;
    let mut model: Option<String> = None;
    let mut period: Option<String> = None;
    let mut memory: Option<String> = None;
    let mut tools: Option<String> = None;
    let mut tools_raw: Option<String> = None;
    let mut route_obs: Option<serde_json::Value> = None;
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        rest.push_str(&String::from_utf8_lossy(&chunk?));
        while let Some(pos) = rest.find('\n') {
            let line: String = rest.drain(..=pos).collect();
            /* **`delta` 就是答案正文**（2026-12-11 复测）。旧注释说的是当年形态（计划回流），
             * 现在逐块转发是**正确**的；推理走 `think` 字段。下面是历史记录：
             * 用户看到的是 JSON，然后问"你回答了吗? 我没有看到?"。
             * 答案在收尾帧的 `reply` 里 ⇒ **只把 reply 上屏**，按块发以保留打字感。 */
            if let Some(delta) = delta_of(line.trim_end()) {
                full.push_str(&delta);
                /* **答案流**（2026-12-10 实测：上游确实在流 —— 73 帧里 16 帧答案非空）。
                 * 之前只拼进 `full`，等到收尾才一次性发 ⇒ 用户看到"跑完才给"。
                 * 现在逐块转发；收尾的权威回复仍会**覆盖**最后一条（既有合并规则），不会重复。 */
                if std::env::var("CELLRIX_FWD_TRACE").is_ok() {
                    eprintln!("[fwd] text:{}", delta.chars().take(20).collect::<String>());
                }
                /* **计划流一块都不进正文**（2026-12-11 · P3）：闸首块即定，见 `StreamGate`。 */
                if gate.accepts(&delta) {
                    let _ = write_msg(
                        w,
                        &AgentEvent::TextMessageContent {
                            message_id: cellrix_protocol::stream_ids::MSG_STREAM.into(),
                            delta: delta.clone(),
                        },
                    )
                    .await;
                }
                /* **思考转发在 `think` 分支**（2026-12-11 更正）：这里原本把**答案增量**
                 * 又用 `message_id: "thinking"` 发了一遍 ⇒ 视图把答案当推理显示
                 * （真机表现：Think 行内容和正文一样）。已删除；推理只从 `think` 字段来。 */
            }
            if let Some(text) = reply_of(line.trim_end()) {
                reply = Some(text);
            }
            if let Some(name) = model_of(line.trim_end()) {
                model = Some(name);
            }
            if let Some(id) = period_of(line.trim_end()) {
                period = Some(id);
            }
            if let Some(m) = memory_of(line.trim_end()) {
                memory = Some(m);
            }
            if let Some(t) = tools_of(line.trim_end()) {
                tools = Some(t);
            }
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(line.trim_end().trim_start_matches("data: ").trim()) {
                if let Some(r) = v.get("route") {
                    route_obs = Some(r.clone());
                }
                if let Some(m) = v.get("memory").and_then(|m| m.as_str()) {
                    if let Ok(mm) = serde_json::from_str::<serde_json::Value>(m) {
                        if let Some(a) = mm.get("tools") { tools_raw = Some(a.to_string()); }
                    }
                }
            }
            if let Some(t) = think_of(line.trim_end()) {
                /* 思考是**过程**：写轨迹带 + **转发给视图**（`message_id: "thinking"`）。
                 * 视图凭它把推理放进消息的 Reasoning 块——与答案分开（2026-12-11 更正）。 */
                let mut acc = think_slot.lock().await;
                acc.push_str(&t);
                *plan_slot.lock().await = format!("思考中: {}", tail_chars(&acc, 160));
                if std::env::var("CELLRIX_FWD_TRACE").is_ok() {
                    eprintln!("[fwd] think:{}", t.chars().take(20).collect::<String>());
                }
                let _ = write_msg(
                    w,
                    &AgentEvent::TextMessageContent { message_id: cellrix_protocol::stream_ids::MSG_THINKING.into(), delta: t },
                )
                .await;
            }
            if let Some(d) = delta_of(line.trim_end()) {
                /* **实时进度**：模型还在吐字时，轨迹带要"看起来在动"（vendor 的 spinner 同义）。 */
                let acc = think_slot.lock().await;
                if acc.is_empty() {
                    *plan_slot.lock().await = format!("生成中… 已收 {} 字", full.chars().count() + d.chars().count());
                }
            }
        }
    }
    /* **工具轨迹以事件发出**（2026-12-11）：视图把它们记进消息的 Tool 块。
     *
     * **解析失败不许静默**（2026-12-11 同族补齐）：过去 `Ok(list)` 但**不是数组**、
     * 或干脆解析不动，都只是"不发工具事件" ⇒ 屏上等于"这次没有调用工具"，
     * 与"调用过但结果读不出来"完全同形。现在两种失败都往状态行发一句**具名**读数。 */
    if let Some(raw) = tools_raw.as_deref() {
        match serde_json::from_str::<serde_json::Value>(raw) {
            Ok(v) => match v.as_array() {
                Some(arr) => {
                    for (i, t) in arr.iter().enumerate() {
                        let name = t.get("tool").and_then(|v| v.as_str()).unwrap_or("tool").to_string();
                        let ok = t.get("ok").and_then(|v| v.as_bool()).unwrap_or(true);
                        let id = format!("t{i}");
                        let _ = write_msg(w, &AgentEvent::ToolCallStart { call_id: id.clone(), tool: name }).await;
                        let _ = write_msg(w, &AgentEvent::ToolCallEnd { call_id: id, ok }).await;
                    }
                }
                None => {
                    let _ = write_msg(
                        w,
                        &AgentEvent::TextMessageContent {
                            message_id: cellrix_protocol::stream_ids::MSG_SYSTEM.into(),
                            delta: format!("[tools:unparsable] 工具结果不是数组（{} 字节）", raw.len()),
                        },
                    )
                    .await;
                }
            },
            Err(e) => {
                let _ = write_msg(
                    w,
                    &AgentEvent::TextMessageContent {
                        message_id: cellrix_protocol::stream_ids::MSG_SYSTEM.into(),
                        delta: format!("[tools:unparsable] 工具结果解析失败：{}", e.to_string().chars().take(40).collect::<String>()),
                    },
                )
                .await;
            }
        }
    }
    let answer = if full.trim().starts_with('{') && full.contains("\"calls\"") {
        reply.clone().unwrap_or_default()
    } else {
        if full.is_empty() { reply.clone().unwrap_or_default() } else { full.clone() }
    };
    let _ = &answer;   // 答案优先取收尾帧的 reply（answer 已按此规则算好）
    /* 收尾：轨迹带 = **思考（最近一段）+ 计划**。两者都是"过程"，记录里不重复。 */
    {
        let think = think_slot.lock().await.clone();
        let tail = tail_chars(&think, 160);
        let mut band = if full.contains("\"calls\"") {
            format!("思考: {}\n计划: {}", tail.trim(), full.trim())
        } else {
            format!("思考: {}", tail.trim())
        };
        if let Some(t) = &tools { band.push_str(&format!("\n工具: {t}")); }
        *plan_slot.lock().await = band;
    }
    if let Some(name) = &model {
        *model_slot.lock().await = name.clone();
    }
    if let Some(m) = &memory {
        *mem_slot.lock().await = m.clone();
    }
    /* **只认 period_id**（2026-12-30，ADR-0057 消费面）：legacy 与 Foundation 都不做模式分支。
     * 响应没有 period_id ⇒ 具名失败并清空锚点，绝不静默退回 `job_id`/`replay_job_id` 摘要。 */
    match period {
        Some(period) => {
            *job_slot.lock().await = Some(period.clone());
            if foundation_mode {
                if let Some(root) = root_for_period(endpoint, &period).await {
                    *root_slot.lock().await = Some(root);
                } else if root_slot.lock().await.is_none() {
                    *root_slot.lock().await = Some(period);
                }
            }
        }
        None => {
            *job_slot.lock().await = None;
            let why = "响应缺少 period_id，无法设置唯一续聊锚点（不回退到 job_id 摘要）";
            eprintln!("[live-agent] {why}");
            return Err(anyhow::anyhow!(why));
        }
    }
    if let Some(active) = active_model_from_route(route_obs.as_ref(), model.as_deref()) {
        *active_model_slot.lock().await = Some(active);
    }
    let who = model.unwrap_or_default();
    let mem = memory.unwrap_or_default();
    *tools_slot.lock().await = tools_raw.clone().unwrap_or_else(|| "[]".to_string());
    if foundation_mode {
        *streak_slot.lock().await = 0;
        // Snapshot refresh happens after the action response in the main loop,
        // using live /v1/sessions + /v1/events + /v1/model-preference reads.
    } else {
    /* **刚答完就说明上游活着**（2026-12-10 实读）：启动时若 anaphase 还没起来，本进程会锁定在
     * "夹具"模式（`[src:fixture]`），之后即使上游恢复也永远不换 ⇒ 用户看到的是"记忆没了、
     * 身份不对、thinking 不显示"。所以每次对话成功后都**重取一次真投影**，能取到就切回真链。 */
    match upstream_bundle(&endpoint).await {
        Ok((tree, metrics, m)) => {
            *streak_slot.lock().await = 0;   // **成功一次即归零**（否则恢复后再断会立刻报警）
            if let Some(m) = m {
                write_msg(w, &AgentEvent::Manifest(with_resume_approval(m))).await?;
            }
            let snap = serde_json::from_value::<cellrix_protocol::SemanticSnapshot>(serde_json::json!({
                "epoch_time": SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
                "status": "ready", "metrics": metrics, "semantic_tree": tree,
            }));
            if let Ok(mut s) = snap {
                eprintln!("[live-agent] 上游已恢复：切回真链快照");
                /* **恢复路径也要带会话**（2026-12-11 实测）：只在启动路径加了会话节点，
                 * 启动时上游没起来 ⇒ 走恢复路径 ⇒ 侧栏永远没有会话面板。 */
                let sessions = fetch_sessions(&endpoint, 8).await;
                let mut n = IntentApplier::node(
                    "sessions",
                    NodeType::StateTree,
                    sessions_label(&sessions),
                    serde_json::json!({ "branches": sessions_branches(&sessions) }),
                );
                IntentApplier::set_slot_binding(&mut n, Some("sidebar".into()));
                IntentApplier::push_node(&mut s, n);
                write_msg(w, &AgentEvent::Snapshot(s)).await?;
            } else {
                write_msg(w, &AgentEvent::Snapshot(snapshot(turn + 1, &full, &who, &mem, &tools_raw.unwrap_or_else(|| "[]".to_string())))).await?;
            }
        }
        Err(BundleErr::Malformed(why)) => {
            /* **形状不对 ≠ 不可达**（2026-12-11）：上游确实答了 200，只是缺字段。
             * 说成"上游暂不可达"会误导；也**不**累加不可达计数——那是另一条故障线的信号。 */
            let _ = write_msg(
                w,
                &AgentEvent::TextMessageContent {
                    message_id: cellrix_protocol::stream_ids::MSG_SYSTEM.into(),
                    delta: format!("[upstream:malformed] {why}"),
                },
            )
            .await;
        }
        Err(BundleErr::Unreachable) => {
            /* **真链模式下不得回落夹具**（2026-12-11 实测）：上游偶发不可达时，
             * 旧代码改发夹具快照 ⇒ 屏上出现 `工具`/`过程` 两个夹具面板，而对话还是真链的
             * ⇒ 同屏两种来源。真链走通之后，宁可不发快照（保持上一帧），也不换源。 */
            if real_chain {
                /* **保持上一帧不能静默**（2026-12-11 · DS 边界）：连续 3 次不可达就把这件事
                 * 送到状态行；否则用户看到的是"停滞但看起来正常"，比报错更危险。 */
                let mut streak = streak_slot.lock().await;
                *streak += 1;
                let unreachable_streak = *streak;
                drop(streak);
                if let Some(msg) = unreachable_notice(unreachable_streak) {
                    let _ = write_msg(
                        w,
                        &AgentEvent::TextMessageContent { message_id: cellrix_protocol::stream_ids::MSG_SYSTEM.into(), delta: msg },
                    )
                    .await;
                }
                eprintln!("[live-agent] 上游暂不可达（连续 {unreachable_streak} 次）：保持上一帧");
            } else {
                write_msg(w, &AgentEvent::Snapshot(snapshot(turn + 1, &full, &who, &mem, &tools_raw.unwrap_or_else(|| "[]".to_string())))).await?;
            }
        }
    }
    }
    Ok(ChatOutcome::Reply(answer))
}

enum Incoming {
    Frame(ActionRequest),
    Unparsable(String),
    Eof,
}

async fn read_request<R: tokio::io::AsyncRead + Unpin>(r: &mut R) -> Result<Incoming> {
    let mut len_buf = [0u8; 4];
    if r.read_exact(&mut len_buf).await.is_err() {
        return Ok(Incoming::Eof);
    }
    let len = u32::from_le_bytes(len_buf) as usize;

    let mut data = vec![0u8; len];
    r.read_exact(&mut data).await?;
    match rmp_serde::from_slice(&data).or_else(|_| serde_json::from_slice(&data)) {
        Ok(req) => Ok(Incoming::Frame(req)),
        /* 解不出来**不要退出**：退出会让界面看到"无法连接 agent"，把协议问题伪装成断线。 */
        Err(e) => Ok(Incoming::Unparsable(format!("{} 字节: {e}", data.len()))),
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    /* 地址来源：`ANAPHASE_ENDPOINT` > 命令行里那个 `http…` > 默认。
     * 为什么不能取 argv[1]：启动器会**追加** `--mode stdio`（实测 `argv[1]=--mode` ⇒ reqwest "builder error"）。 */
    let endpoint = std::env::args()
        .skip(1)
        .find(|a| a.starts_with("http"))
        .or_else(|| std::env::var("ANAPHASE_ENDPOINT").ok())
        .unwrap_or_else(|| "http://127.0.0.1:50061".to_string());
    let writer: Writer = std::sync::Arc::new(Mutex::new(tokio::io::stdout()));

    writer.lock().await.write_all(FORMAT_HEADER.as_bytes()).await?;
    writer.lock().await.flush().await?;
    let plan: std::sync::Arc<Mutex<String>> = std::sync::Arc::new(Mutex::new(String::new()));
    let plan_for_ticker = std::sync::Arc::clone(&plan);
    let model_slot: std::sync::Arc<Mutex<String>> = std::sync::Arc::new(Mutex::new(String::new()));
    let job_slot: std::sync::Arc<Mutex<Option<String>>> = std::sync::Arc::new(Mutex::new(None));
    let root_slot: std::sync::Arc<Mutex<Option<String>>> = std::sync::Arc::new(Mutex::new(None));
    let active_model_slot: std::sync::Arc<Mutex<Option<serde_json::Value>>> = std::sync::Arc::new(Mutex::new(None));
    let snapshot_slot: std::sync::Arc<Mutex<Option<cellrix_protocol::SemanticSnapshot>>> = std::sync::Arc::new(Mutex::new(None));
    let ticker_model = std::sync::Arc::clone(&model_slot);
    let mem_slot: std::sync::Arc<Mutex<String>> = std::sync::Arc::new(Mutex::new(String::new()));
    let think_slot: std::sync::Arc<Mutex<String>> = std::sync::Arc::new(Mutex::new(String::new()));
    let tools_slot: std::sync::Arc<Mutex<String>> = std::sync::Arc::new(Mutex::new("[]".to_string()));
    /* **跨轮**的连续不可达计数（见 `answer()` 的 `streak_slot` 注释）。 */
    let streak_slot: std::sync::Arc<Mutex<u32>> = std::sync::Arc::new(Mutex::new(0));
    let ticker_tools = std::sync::Arc::clone(&tools_slot);
    let ticker_mem = std::sync::Arc::clone(&mem_slot);
    /* **一次取，三样都用**（2026-12-10）：原先是"manifest 取一次、快照再取一次"，
     * 其中一次失败就静默回落 ⇒ 真快照配夹具 manifest，节点全落默认槽，
     * 画出一张"看起来对了"的假界面。现在同一份响应里取 manifest + 投影 + metrics，
     * 且**把用的是哪一份说出来**（回落必须可见）。 */
    let foundation_mode = fetch_runtime_kind(&endpoint).await.as_deref() == Some("foundation");
    let bundle = upstream_bundle(&endpoint).await;
    let fallback_manifest = manifest();
    let (up_manifest, up_snapshot) = match &bundle {
        Ok((tree, metrics, m)) => {
            let snap = serde_json::from_value::<cellrix_protocol::SemanticSnapshot>(
                serde_json::json!({
                    "epoch_time": SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
                    "status": "ready", "metrics": metrics, "semantic_tree": tree,
                }),
            );
            match snap {
                Ok(mut s) => {
                    if foundation_mode {
                        let doc = webui::fetch_sessions_doc(&endpoint, None).await;
                        let pref = match webui::fetch_model_preference(&endpoint, None).await {
                            Ok(p) => Some(p),
                            Err(e) => {
                                eprintln!("[live-agent] startup model preference unavailable ({e}); keeping upstream value");
                                None
                            }
                        };
                        s = webui::apply_snapshot(
                            &s,
                            doc.as_ref(),
                            None,
                            None,
                            pref,
                            Some(webui::empty_conversation()),
                            None,
                        );
                    } else {
                        /* **会话列表也进真链快照**（2026-12-11）：否则真链模式下侧栏看不到可选的会话。 */
                        let sessions = fetch_sessions(&endpoint, 8).await;
                        /* **空也要发**（2026-12-11）：面板不存在与"没有会话"在屏上同读数；
                         * 一直是发"有内容才发"，于是拉取失败时用户看到的是一片空白且无从判断。 */
                        let mut n = IntentApplier::node(
                            "sessions",
                            NodeType::StateTree,
                            sessions_label(&sessions),
                            serde_json::json!({ "branches": sessions_branches(&sessions) }),
                        );
                        IntentApplier::set_slot_binding(&mut n, Some("sidebar".into()));
                        IntentApplier::push_node(&mut s, n);
                    }
                    (m.clone(), Some(s))
                }
                Err(e) => {
                    eprintln!("Warning: upstream projection unusable ({e}); fixture in use");
                    (None, None)
                }
            }
        }
        Err(BundleErr::Unreachable) => {
            eprintln!("Warning: upstream unreachable; fixture manifest and snapshot in use");
            (None, None)
        }
        Err(BundleErr::Malformed(why)) => {
            /* 已在上面上屏报过一句；这里只决定"用夹具"并把原因留日志。 */
            eprintln!("Warning: upstream responded but the projection is malformed ({why}); fixture in use");
            (None, None)
        }
    };
    match &up_manifest {
        Some(m) => {
            write_msg(&writer, &AgentEvent::Manifest(with_resume_approval(m.clone()))).await?
        }
        None => write_msg(&writer, &AgentEvent::Manifest(fallback_manifest)).await?,
    }
    /* **形状不对要上屏**（2026-12-11）：它既不是"连得上"，也不是"连不上"，不能只写 stderr。
     * 顺序上必须在 `Manifest` **之后**——协议要求首个事件是 manifest（写早了会被读端判为协议错）。 */
    if let Err(BundleErr::Malformed(why)) = &bundle {
        write_msg(
            &writer,
            &AgentEvent::TextMessageContent {
                message_id: cellrix_protocol::stream_ids::MSG_SYSTEM.into(),
                delta: format!("[upstream:malformed] {why}（已回落夹具）"),
            },
        )
        .await?;
    }
    /* **真链模式下不得再发夹具快照**（2026-12-10 实测）：原来有个定时器每 SNAPSHOT_TICK_MS
     * 就用夹具重发一次 `Snapshot`，把刚转发的真投影**覆盖掉** ⇒ 屏上只剩夹具那张
     * （表现为"账本面板声明了却没上屏"，而 `[layout]` 对账显示它在真帧里明明有矩形）。
     * 真链在跑时，状态归 anaphase；这个进程只当桥，不再自己造快照。 */
    let real_chain = up_snapshot.is_some();
    let sessions0 = fetch_sessions(&endpoint, 8).await;
    let first = up_snapshot.unwrap_or_else(|| snapshot_with_sessions(0, "", "", "", "[]", &sessions0));
    *snapshot_slot.lock().await = Some(first.clone());
    write_msg(&writer, &AgentEvent::Snapshot(first)).await?;

    let beat = std::sync::Arc::clone(&writer);
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(HEARTBEAT_SECS));
        loop {
            tick.tick().await;
            let epoch = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            if write_msg(&beat, &AgentEvent::Heartbeat { epoch }).await.is_err() {
                break;
            }
        }
    });

    /* 快照节拍：流不能有 >5s 的静默（读端超时是 5s）。内容不变也照发——
     * 这是"保活"，不是"内容更新"；界面靠视图身份判重，不会因此重画。 */
    let ticker = std::sync::Arc::clone(&writer);
    let ticker_plan = plan_for_ticker;
    tokio::spawn(async move {
        if real_chain {
            // 真链在跑：不发夹具快照（否则覆盖真投影）。心跳照发，连接不会静默死。
            return;
        }
        let mut tick = tokio::time::interval(Duration::from_millis(SNAPSHOT_TICK_MS));
        loop {
            tick.tick().await;
            let text = ticker_plan.lock().await.clone();
            let who = ticker_model.lock().await.clone();
            let mem = ticker_mem.lock().await.clone();
            let tj = ticker_tools.lock().await.clone();
            if write_msg(&ticker, &AgentEvent::Snapshot(snapshot(0, &text, &who, &mem, &tj))).await.is_err() {
                break;
            }
        }
    });

    /* 对端在**请求流**上会先写一行握手头（`CIB/1.0 MSGPACK`）。不先吃掉它，第一帧长度会读到
     * "CIB/" 的字节（实测：`帧长=792873283`）⇒ 后面一切都错位。 */
    let mut reader = BufReader::new(tokio::io::stdin());
    {
        /* **stdin 关了不等于该退出**（2026-12-10）：实测把它接 `/dev/null` 时，
         * 这里 `read_line` 立刻 Err ⇒ 进程以 0 退出 ⇒ 桥消失 ⇒ TUI 收到"事件流已关闭"
         * 并在几十秒内自己关掉（用户看到的是"启动不到一分钟自己闪退"）。
         * 桥的职责是转发与心跳，动作输入只是其中一条通道 ⇒ **读不到就说明**，然后继续活着。 */
        let mut head = String::new();
        match reader.read_line(&mut head).await {
            Ok(n) if n > 0 => {}
            _ => eprintln!("[live-agent] stdin 不可读（已关闭/EOF）：仍作为桥继续运行，动作通道不可用"),
        }
    }
    let mut turn = 0u64;
    loop {
        let req = match read_request(&mut reader).await? {
            Incoming::Frame(req) => req,
            Incoming::Unparsable(why) => {
                eprintln!("[live-agent] 无法解析请求帧 {why}");
                continue;
            }
            Incoming::Eof => {
                eprintln!("[live-agent] 动作通道 EOF：桥继续运行（不再接新请求）");
                // 桥的其余职责（快照/心跳）仍在 ⇒ 停在这里，不退出。
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
                }
            }
        };
        let message = req
            .parameters
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        if req.action_id == "resume_session" {
            let resp = handle_resume_session(&endpoint, &req.parameters, &job_slot, &root_slot).await;
            if foundation_mode {
                refresh_and_push(&writer, &endpoint, &snapshot_slot, &root_slot, &job_slot, &active_model_slot).await;
            }
            write_msg(&writer, &resp).await?;
            continue;
        }
        if req.action_id == "set_model_preference" {
            let resp = handle_set_model_preference(&endpoint, &req.parameters, &root_slot).await;
            if foundation_mode && matches!(resp, ActionResponse::Success { .. }) {
                refresh_and_push(&writer, &endpoint, &snapshot_slot, &root_slot, &job_slot, &active_model_slot).await;
            }
            write_msg(&writer, &resp).await?;
            continue;
        }
        if req.action_id == "resume_approval" {
            let resp = request_resume(&endpoint, &req.parameters).await;
            if let ActionResponse::ApprovalResume { outcome } = &resp {
                if let Some(period_id) = outcome.period_id.as_deref().filter(|p| !p.is_empty()) {
                    if !outcome.pending {
                        *job_slot.lock().await = Some(period_id.to_string());
                        if foundation_mode {
                            if let Some(root) = root_for_period(&endpoint, period_id).await {
                                *root_slot.lock().await = Some(root);
                            }
                        }
                    }
                }
            }
            if foundation_mode {
                refresh_and_push(&writer, &endpoint, &snapshot_slot, &root_slot, &job_slot, &active_model_slot).await;
            }
            write_msg(&writer, &resp).await?;
            continue;
        }
        if message.trim().is_empty() {
            write_msg(
                &writer,
                &ActionResponse::Failure { error: "empty message".into(), recoverable: true },
            )
            .await?;
            continue;
        }
        eprintln!("[live-agent] 收到请求 action={} message={:?}", req.action_id, message.chars().take(20).collect::<String>());
        turn += 1;
        let prev_job = job_slot.lock().await.clone();
        let answer = answer(
            &writer, &plan, &model_slot, &job_slot, &root_slot, &active_model_slot, &mem_slot, &think_slot, &tools_slot, &streak_slot, &endpoint, &message, turn, prev_job.as_deref(), real_chain, foundation_mode,
        )
        .await;
        /* **本轮流式到此为止**（2026-12-11）：发一个 End 给视图，
         * 它据此丢弃"晚到的块"——否则那些块会追加到已定稿的回复后面，同一段话出现两遍。 */
        let _ = write_msg(
            &writer,
            &AgentEvent::TextMessageEnd { message_id: cellrix_protocol::stream_ids::MSG_STREAM.into() },
        )
        .await;
        /* **请求/回复配对日志**（2026-12-11 实测：有时看到"回答上一个问题"）：
         * 只有把**这次问的**与**这次答的**印在一起，才能分清是模型答错还是我们配错。 */
        let pair_answer = match &answer {
            Ok(ChatOutcome::Reply(t)) => t.chars().take(40).collect::<String>(),
            Ok(ChatOutcome::ApprovalPending(p)) => format!("PENDING:{}", p.request_id),
            Err(e) => format!("ERR:{e}"),
        };
        eprintln!(
            "[pair] q={:?} a={:?}",
            message.chars().take(30).collect::<String>(),
            pair_answer
        );
        let _ = &message;
        let resp = match answer {
            Ok(ChatOutcome::Reply(text)) => ActionResponse::Success { message: text },
            Ok(ChatOutcome::ApprovalPending(pending)) => ActionResponse::ApprovalPending { pending },
            Err(e) => ActionResponse::Failure { error: format!("anaphase: {e}"), recoverable: true },
        };
        if foundation_mode {
            refresh_and_push(&writer, &endpoint, &snapshot_slot, &root_slot, &job_slot, &active_model_slot).await;
        }
        write_msg(&writer, &resp).await?;
    }
}

#[cfg(test)]
mod tests {
    use super::{memory_of, period_of, tools_line, tools_of, unreachable_notice, StreamGate};

    /// 直接 chat 锚点只从 `period_id` 取；`job_id`/`replay_job_id` 是摘要/展示语义，不得当锚点。
    #[test]
    fn period_anchor_is_period_id_only() {
        let legacy = r#"data: {"reply":"hi","job_id":"run-digest","period_id":"run-digest-p0001"}"#;
        let foundation = r#"data: {"reply":"hi","job_id":"run-digest-p0001","replay_job_id":"run-digest","period_id":"run-digest-p0001"}"#;
        let missing = r#"data: {"reply":"hi","job_id":"run-digest","replay_job_id":"run-digest"}"#;
        assert_eq!(period_of(legacy).as_deref(), Some("run-digest-p0001"));
        assert_eq!(period_of(foundation).as_deref(), Some("run-digest-p0001"));
        assert_eq!(period_of(missing), None);
        assert_eq!(period_of(r#"data: {"period_id":""}"#), None);
    }

    /// **分级提示**（2026-12-11）：1–2 轮是低干扰提示、**不得**带 `✗`；≥3 轮升级成错误（带 `✗` 与轮数）。
    /// 这条判据存在的理由：跨轮计数过去是每轮归零的局部量 ⇒ `>= 3` **永远不可达**，
    /// 而"第 3 次升级"是写死在代码里的设计（编译器一条 `value assigned is never read` 把它揭出来）。
    #[test]
    fn the_unreachable_notice_escalates_on_the_third_round() {
        assert_eq!(unreachable_notice(0), None, "没断过就别说");
        for n in [1u32, 2] {
            let msg = unreachable_notice(n).expect("1–2 轮必须给低干扰提示");
            assert!(!msg.contains('✗'), "第 {n} 轮不该是错误色：{msg}");
            assert!(msg.contains(&n.to_string()), "轮数必须如实：{msg}");
        }
        for n in [3u32, 4, 9] {
            let msg = unreachable_notice(n).expect("≥3 轮必须有提示");
            assert!(msg.contains('✗'), "第 {n} 轮必须升级成错误：{msg}");
            assert!(msg.contains(&n.to_string()), "轮数必须如实：{msg}");
        }
    }

    /// **结构判据**：计数不能再退回"每轮归零的局部量"（那正是这次修掉的缺陷）。
    #[test]
    fn the_streak_is_not_a_per_turn_local_again() {
        let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/main.rs"))
            .expect("read live-agent/src/main.rs");
        /* **判据不能匹配到自己**（2026-12-11 实测）：若把 needle 写成字面量，
         * 它也会出现在本测试源里 ⇒ 断言恒假。所以按片段拼出来。 */
        let needle = ["let mut ", "unreachable", "_streak"].concat();
        assert!(
            !src.contains(&needle),
            "连续不可达计数不得退回局部量（每轮归零 ⇒ 升级提示永远触发不了）"
        );
        assert!(
            src.contains("streak_slot: &std::sync::Arc<Mutex<u32>>"),
            "计数必须跨轮存在共享槽里"
        );
    }

    /// **计划流一块都不进正文**（P3 硬判据）。两向：
    /// 正向 = 首块 `{` ⇒ 全轮 0 块转发；反向 = 普通答案 ⇒ 每一块都转发（不许攒到收尾）。
    #[test]
    fn a_plan_stream_is_never_forwarded_as_body_text() {
        // 正向：上游把计划当 delta 流出来（形如 `{"calls":[...]}`，分三块）
        let mut g = StreamGate::new();
        let forwarded: Vec<&str> = ["{\"calls\":[", "{\"tool\":\"calc\"},", "]}"]
            .into_iter()
            .filter(|d| g.accepts(d))
            .collect();
        assert!(forwarded.is_empty(), "计划流不得有一块进正文：{forwarded:?}");

        // 反向：普通答案逐块转发（3 块进、空块不进）
        let mut a = StreamGate::new();
        let sent: Vec<&str> = ["答案", "", "  ", "第二块", "第三块"]
            .into_iter()
            .filter(|d| a.accepts(d))
            .collect();
        assert_eq!(sent, vec!["答案", "第二块", "第三块"], "答案必须逐块转发（攒到收尾就没有打字感）");
    }

    /// **首块的空/空白不参与判定**：先来一个空块，不得把后面的答案判成计划。
    #[test]
    fn a_blank_first_chunk_does_not_decide_the_kind() {
        let mut g = StreamGate::new();
        assert!(!g.accepts(""), "空块不转发");
        assert!(!g.accepts("   "), "空白块不转发");
        assert!(g.accepts("7 的 9 次方是 40353607"), "空白块之后的答案必须仍被转发");
    }

    /// 判定的**唯一依据是首块的第一个非空白字符**（不猜、不看后续块）。
    #[test]
    fn the_decision_cannot_flip_mid_stream() {
        let mut a = StreamGate::new();
        assert!(a.accepts("答案是："), "首块不是左花括号 ⇒ 答案");
        assert!(a.accepts("{\"calls\":[]}"), "已定答案后，后块即使像计划也照旧转发（不中途翻脸）");
        let mut p = StreamGate::new();
        assert!(!p.accepts("{\"calls\":[]"), "首块是左花括号 ⇒ 计划");
        assert!(!p.accepts("接着的正文"), "已定计划后，后块也不得转发");
    }

    /// 工具行：成功/失败/耗时都要出现；**没有调用就不加这一行**（不写"工具: "空标签）。
    #[test]
    fn the_tool_line_shows_outcome_and_duration() {
        let line = r#"data: {"memory":"{\"nodes\":3,\"newest\":\"2026-12-06T03:00:00Z\",\"tools\":[{\"tool\":\"calc\",\"ok\":true,\"ms\":12},{\"tool\":\"weather\",\"ok\":false,\"ms\":40}]}"}"#;
        let label = memory_of(line).expect("must parse");
        assert!(!label.contains("工具:"), "工具行**不进侧栏**标签: {label}");
        assert_eq!(tools_of(line).as_deref(), Some("calc ✓ 12ms · weather ✗ 40ms"));
        assert!(!label.contains("SECRET"), "正文不得出现");

        let none = r#"data: {"memory":"{\"nodes\":1,\"tools\":[]}"}"#;
        assert!(tools_of(none).is_none(), "没有调用就不给工具行");
        assert!(tools_line(&serde_json::json!({"tools": []})).is_none());
    }
}
