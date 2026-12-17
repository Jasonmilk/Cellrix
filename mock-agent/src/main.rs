//! Mock agent implementing the CI-144 protocol family over STDIO or UDS.
//! 
//! Aligned with:
//! - CIN7: Intent specification (7 core semantic fields)
//! - CIC13: Capability credential (13-byte salt entropy)
//! - CIB19: Binding transmission (19s prime-number anti-resonance heartbeat)

use clap::Parser;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, BufWriter};
use tokio::net::UnixStream;
use tokio::sync::Mutex;
use tokio::time::Duration;
use cellrix_protocol::{
    IntentApplier,
    CapabilityManifest, Action,
    SemanticSnapshot, NodeType,
    ActionRequest, ActionResponse, AgentEvent,
    LayoutHints, GridDefinition, GridSlot, SlotConstraint,
};
use rmp_serde::from_slice;
use serde::Serialize;

/// Default BIND-19 (CIB19) heartbeat interval: 19 seconds (prime number to avoid system resonance)
pub const DEFAULT_HEARTBEAT_INTERVAL_SECS: u64 = 19;

/// The CI-144 CIB19 handshake format: must be CIB/1.0 to align with the client-side library verifier
const PREFERRED_FORMAT: &str = "CIB/1.0 MSGPACK\n";

#[derive(Parser)]
#[command(name = "mock-agent")]
#[command(about = "Mock agent for CI-144 protocol family testing")]
struct Cli {
    #[arg(short, long)]
    mode: Mode,
    #[arg(long, help = "UDS socket file path (only for uds mode)")]
    socket: Option<String>,
}

#[derive(clap::ValueEnum, Clone, Debug)]
enum Mode {
    Stdio,
    Uds,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.mode {
        Mode::Stdio => run_stdio().await,
        Mode::Uds => {
            let path = cli.socket
                .ok_or_else(|| anyhow::anyhow!("--socket argument is required for uds mode"))?;
            run_uds(&path).await
        }
    }
}

async fn run_stdio() -> anyhow::Result<()> {
    let stdin = tokio::io::stdin();
    let stdout = tokio::io::stdout();

    let mut reader = BufReader::new(stdin);
    let writer = Arc::new(Mutex::new(BufWriter::new(stdout)));

    // CI-144 CIB19 handshake pipeline
    let mut handshake_line = String::new();
    reader.read_line(&mut handshake_line).await?;
    
    if !handshake_line.starts_with("CIB/1.0") {
        anyhow::bail!("Invalid CI-144 handshake header");
    }
    writer.lock().await.write_all(PREFERRED_FORMAT.as_bytes()).await?;
    writer.lock().await.flush().await?;

    // 1. Push manifest (stdio contract: little-endian + AgentEvent)
    write_event(&writer, AgentEvent::Manifest(make_manifest()), Endian::Le).await?;

    // 1b. **同一份工具轨迹来源**也照实发事件（不只是写进快照文本）：
    //     上游的 `[tool:…]` 与面板里的三行因此是**同一事实的两种投影**，不是两处编造。
    for ev in trail_events() {
        write_event(&writer, ev, Endian::Le).await?;
    }
    /* **夹具只演示一条路径**（2026-12-10 · PLAN 附录 H.3）。
     * 原来它**既发事件流、又对动作回 `Success`** ⇒ 同一个回复被画两遍，
     * 而我们把这份"重复"当成了产品缺陷，差点为它做协议迁移。
     * 默认走**事件流**（点：正文能上屏）；`MOCK_EMIT=action` 时改走动作响应。 */
    if std::env::var("MOCK_EMIT").as_deref() != Ok("action") {
        for ev in stream_events() {
            write_event(&writer, ev, Endian::Le).await?;
        }
    }

    // 2. Spawn heartbeat task (BIND-19 19s prime number interval)
    let heartbeat_writer = Arc::clone(&writer);
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(DEFAULT_HEARTBEAT_INTERVAL_SECS));
        loop {
            interval.tick().await;
            let epoch = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            if let Err(e) = write_event(&heartbeat_writer, AgentEvent::Heartbeat { epoch }, Endian::Le).await {
                eprintln!("Heartbeat send failed: {}", e);
                break;
            }
        }
    });

    // 3. Spawn snapshot push loop (monastic refresh interval: 200ms)
    let snapshot_writer = Arc::clone(&writer);
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(200));
        loop {
            interval.tick().await;
            if let Err(e) = write_event(&snapshot_writer, AgentEvent::Snapshot(make_snapshot()), Endian::Le).await {
                eprintln!("Snapshot send failed: {}", e);
                break;
            }
        }
    });

    // 4. Main loop: read incoming ActionRequests
    loop {
        match read_frame(&mut reader, Endian::Le).await {
            Ok(Some(Frame::Action(action))) => {
                let response = handle_action(action);
                write_frame(&writer, &response, Endian::Le).await?;
            }
            Ok(None) => {
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            }
            Err(e) => {
                eprintln!("Read error: {}", e);
                break;
            }
        }
    }
    Ok(())
}

async fn run_uds(path: &str) -> anyhow::Result<()> {
    let stream = UnixStream::connect(path).await?;
    let (read_half, write_half) = tokio::io::split(stream);
    let mut reader = BufReader::new(read_half);
    let writer = Arc::new(Mutex::new(BufWriter::new(write_half)));

    // UDS contract (transport/src/uds.rs): first frame is a BARE CapabilityManifest
    // (big-endian length via tokio LengthDelimitedCodec, default rmp encoding),
    // subsequent frames are AgentEvent (big-endian length).
    write_frame(&writer, &make_manifest(), Endian::Be).await?;

    let is_suspended = Arc::new(AtomicBool::new(false));

    let heartbeat_writer = Arc::clone(&writer);
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(DEFAULT_HEARTBEAT_INTERVAL_SECS));
        loop {
            interval.tick().await;
            let epoch = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            if let Err(e) = write_event(&heartbeat_writer, AgentEvent::Heartbeat { epoch }, Endian::Be).await {
                eprintln!("Heartbeat send failed: {}", e);
                break;
            }
        }
    });

    let snapshot_writer = Arc::clone(&writer);
    let is_suspended_clone = is_suspended.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(200));
        loop {
            interval.tick().await;
            if is_suspended_clone.load(Ordering::Acquire) {
                continue;
            }
            if let Err(e) = write_event(&snapshot_writer, AgentEvent::Snapshot(make_snapshot()), Endian::Be).await {
                eprintln!("Snapshot send failed: {}", e);
                break;
            }
        }
    });

    loop {
        match read_frame(&mut reader, Endian::Be).await {
            Ok(Some(Frame::Action(action))) => {
                match action.action_id.as_str() {
                    "sys_suspend" => {
                        is_suspended.store(true, Ordering::Release);
                        eprintln!("Mock Agent: Throttled to background sleep mode.");
                    }
                    "sys_resume" => {
                        is_suspended.store(false, Ordering::Release);
                        eprintln!("Mock Agent: Resumed to foreground active mode.");
                    }
                    _ => {
                        let response = handle_action(action);
                        write_frame(&writer, &response, Endian::Be).await?;
                    }
                }
            }
            Ok(None) => {
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            }
            Err(e) => {
                eprintln!("Read error: {}", e);
                break;
            }
        }
    }
    Ok(())
}

enum Frame {
    Action(ActionRequest),
}

/// Wire endianness per transport contract (physical fact, 2026-09-06):
/// - stdio: little-endian (cellrix-transport protocol.rs `send_message`)
/// - uds: big-endian (tokio LengthDelimitedCodec default framing)
#[derive(Clone, Copy, PartialEq, Eq)]
enum Endian {
    Le,
    Be,
}

impl Endian {
    fn encode_len(self, len: u32) -> [u8; 4] {
        match self {
            Endian::Le => len.to_le_bytes(),
            Endian::Be => len.to_be_bytes(),
        }
    }
    fn decode_len(self, buf: [u8; 4]) -> u32 {
        match self {
            Endian::Le => u32::from_le_bytes(buf),
            Endian::Be => u32::from_be_bytes(buf),
        }
    }
}

async fn read_frame<R>(reader: &mut R, endian: Endian) -> anyhow::Result<Option<Frame>>
where
    R: AsyncReadExt + AsyncBufReadExt + Unpin,
{
    let mut len_buf = [0u8; 4];
    match reader.read_exact(&mut len_buf).await {
        Ok(_) => (),
        Err(_) => return Ok(None),
    };

    let len = endian.decode_len(len_buf) as usize;
    let mut data = vec![0u8; len];
    reader.read_exact(&mut data).await?;

    let action: ActionRequest = if let Ok(a) = from_slice(&data) {
        a
    } else {
        serde_json::from_slice(&data)?
    };

    Ok(Some(Frame::Action(action)))
}

/// Map-form rmp encoding (matches transport decode: `rmp_serde::from_slice`
/// expects struct-variant maps; the plain `to_vec` array form is asymmetric).
fn encode_msg<T: Serialize>(msg: &T) -> anyhow::Result<Vec<u8>> {
    let mut data = Vec::new();
    let mut serializer = rmp_serde::Serializer::new(&mut data).with_struct_map();
    msg.serialize(&mut serializer)?;
    Ok(data)
}

async fn write_len_prefixed<W>(
    writer: &Arc<Mutex<BufWriter<W>>>,
    data: &[u8],
    endian: Endian,
) -> anyhow::Result<()>
where
    W: AsyncWriteExt + Unpin,
{
    let len = data.len() as u32;
    let mut guard = writer.lock().await;
    guard.write_all(&endian.encode_len(len)).await?;
    guard.write_all(data).await?;
    guard.flush().await?;
    Ok(())
}

async fn write_frame<W, T>(writer: &Arc<Mutex<BufWriter<W>>>, msg: &T, endian: Endian) -> anyhow::Result<()>
where
    W: AsyncWriteExt + Unpin,
    T: Serialize,
{
    let data = encode_msg(msg)?;
    write_len_prefixed(writer, &data, endian).await
}

async fn write_event<W: AsyncWriteExt + Unpin>(
    writer: &Arc<Mutex<BufWriter<W>>>,
    event: AgentEvent,
    endian: Endian,
) -> anyhow::Result<()> {
    write_frame(writer, &event, endian).await
}

fn make_manifest() -> CapabilityManifest {
    CapabilityManifest {
        agent_name: "mock-agent".into(),
        version: "0.1.0".into(),
        actions: vec![
            /* **声明它真正接受的动作**（2026-12-12 实测的缺口）：`chat` 面板上的按钮派发的是
             * `send_message`，而 `actions[]` 里一直只写了 `scrape` / `critical_action`
             * ⇒ "屏上能按、能力清单里没有"：agent 一侧的"能按下 enter"是**没被声明**的。 */
            Action {
                id: "send_message".into(),
                label: "Send message".into(),
                security_class: cellrix_protocol::SecurityClass::Normal,
                lease_ms: None,
                parameters: serde_json::json!({ "message": { "type": "string" } }),
            },
            Action {
                id: "scrape".into(),
                label: "Scrape URL".into(),
                security_class: cellrix_protocol::SecurityClass::Normal,
                lease_ms: None,
                parameters: serde_json::json!({ "url": { "type": "string" } }),
            },
            Action {
                id: "critical_action".into(),
                label: "Delete File".into(),
                security_class: cellrix_protocol::SecurityClass::Critical,
                lease_ms: Some(30000),
                parameters: serde_json::json!({ "path": { "type": "string" } }),
            },
        ],
        /* **四区布局由 agent 声明**（2026-12-06）：区域是数据，不是界面里的常量。
         * 第 5 条"状态行"不进 grid —— 它由 app 在 grid 之外直接画（见 PLAN §4.13）。
         * 一行 `middle` 横分成 侧栏 25% / 主区 75%，其下依次是 证轨条 / 聊天 / 状态栏。
         * 没有 columns 时引擎只能竖着堆（侧栏会变成"上面一条"），所以这是契约能力，不是审美。 */
        layout_hints: Some(LayoutHints {
            preferred_panels: Vec::new(),
            grid: Some(GridDefinition {
                rows: vec![
                    GridSlot {
                        id: "middle".into(),
                        constraint: SlotConstraint::Percentage(100.0),
                        /* 对话式版式（对齐 DSH / llama.cpp / 各家 web chat）：**左边栏 + 右边主对话**，
                         * 对话记录与输入行同在右列（输入钉在列底），不再让对话带横在底部占掉整行。
                         * 轨迹带保留为窄条（4 行）—— 它是我们的附加信息，不占主对话高度。 */
                        /* **与真链同形**（2026-12-11）：右列是**对话记录**（`conversation`），
                         * 输入行是它下面的**独立一行区**（`chat`）。之前这里只有一个 `chat` 列，
                         * 而 `needs_input` 节点按 F1 只画输入行 ⇒ **夹具链上记录面板根本不存在**
                         * ⇒ 记录区的一切（几何、折行、对账）在夹具上零覆盖，只能靠真链读。 */
                        columns: vec![
                            GridSlot { id: "sidebar".into(), constraint: SlotConstraint::Percentage(26.0), columns: Vec::new() },
                            GridSlot { id: "conversation".into(), constraint: SlotConstraint::Percentage(74.0), columns: Vec::new() },
                        ],
                    },
                    GridSlot { id: "chat".into(), constraint: SlotConstraint::FixedLines(3), columns: Vec::new() },
                    GridSlot { id: "trajectory".into(), constraint: SlotConstraint::FixedLines(4), columns: Vec::new() },
                ],
            }),
        }),
    }
}

/// 夹具的一段流式回答（Start → 两块增量 → End）：正文要能上屏。
fn stream_events() -> Vec<cellrix_protocol::AgentEvent> {
    use cellrix_protocol::AgentEvent as E;
    vec![
        E::TextMessageStart { message_id: "m1".into(), role: "assistant".into() },
        E::TextMessageContent { message_id: "m1".into(), delta: std::env::var("MOCK_LONG").map(|_| "L".repeat(400) + " ").unwrap_or_else(|_| "Hello ".into()) },
        E::TextMessageContent { message_id: "m1".into(), delta: "from the stream".into() },
        E::TextMessageEnd { message_id: "m1".into() },
    ]
}

/// 夹具里"已经发生过的工具调用"（**唯一来源**：快照文本与事件行都从它派生）。
fn trail_events() -> Vec<cellrix_protocol::AgentEvent> {
    use cellrix_protocol::AgentEvent as E;
    vec![
        E::ToolCallStart { call_id: "c1".into(), tool: "calc".into() },
        E::ToolCallEnd { call_id: "c1".into(), ok: true },
        E::ToolCallStart { call_id: "c2".into(), tool: "weather".into() },
        // 一条**已收尾**的调用：让状态栏能读到"收尾也带工具名"（否则永远是最后一条 running）
        E::ToolCallStart { call_id: "c3".into(), tool: "rate".into() },
        E::ToolCallEnd { call_id: "c3".into(), ok: true },
    ]
}

fn make_snapshot() -> SemanticSnapshot {
    let mut snap = IntentApplier::snapshot("ready");
    let mut tree = IntentApplier::node("tree_1", NodeType::StateTree, "System State", serde_json::json!({"branches": ["cpu", "mem"]}));
    let mut text = IntentApplier::node("text_1", NodeType::TextPanel, "Instructions", serde_json::json!({"text": "# Hello from mock agent\n\nThis is a **test** snapshot."}));
    IntentApplier::set_focused(&mut text, true);
    /* 证轨条：**用已有数据**（工具轨迹 + 生命周期）填 `trajectory` 区，不新增面/协议。
     * 内容就是 M-1 ③ 的那份行（call_id / tool / 状态），面板只是它的投影。 */
    let mut trail = IntentApplier::node(
        "trail_1",
        NodeType::TextPanel,
        "Trajectory",
        serde_json::json!({
            // **同一份来源**：下面要发的事件行与这里的文本都从 `TRAIL` 派生（不写两遍）
            "text": cellrix_protocol::AgentEvent::tool_trail_lines(&trail_events()).join("\n"),
        }),
    );
    /* chat 区必须是 **needs_input** 动作节点：`Enter` 一到，渲染器就把它画成输入行。
     * 没有它，打字无处显示 —— 实测：沙盒里"键入 ping，屏幕无变化"。
     * **订正（2026-12-11）**：这里原写"画成输入框（对话记录 + 输入行）"——F1 之后它**只画输入行**，
     * 对话记录在 `conversation` 槽的 `history` 节点里（见上面 grid 注释）。 */
    let mut button = IntentApplier::node(
        "button_1",
        NodeType::ActionButton,
        "Send",
        serde_json::json!({"text": "Type a message, then Enter", "needs_input": true, "action_id": "send_message"}),
    );
    /* 三个节点各自声明槽位：显式网格的槽位名与类型启发式不同名，
     * 不声明就会全部落到"第一个槽位"（实测过的静默降级）。 */
    /* **对话记录节点**（2026-12-11）：`id` 必须是 `history`——渲染器的记录面板钩子正是这个 id
     * （`renderer.rs` 在 `TextPanel` 分支之前拦下它）。内容 `{"history": true}` 是该钩子的契约。 */
    let mut history = IntentApplier::node(
        "history",
        NodeType::TextPanel,
        "对话",
        serde_json::json!({"history": true}),
    );
    IntentApplier::set_slot_binding(&mut tree, Some("sidebar".into()));
    IntentApplier::set_slot_binding(&mut trail, Some("trajectory".into()));
    IntentApplier::set_slot_binding(&mut button, Some("chat".into()));
    IntentApplier::set_slot_binding(&mut history, Some("conversation".into()));
    IntentApplier::push_node(&mut snap, tree);
    IntentApplier::push_node(&mut snap, trail);
    /* 标签条（**夹具数据**，不是真执行）：让"标签长什么样"今天就能看，
     * 真执行那条链要等上游模型可用（见 K16-M10 的后续读数）。 */
    let mut tags = IntentApplier::node(
        "tags_1",
        NodeType::TagStrip,
        "工具",
        serde_json::json!({"tags": [
            {"label": "tool:calc", "state": "ok", "meta": "12ms", "source": "tentacle"},
            {"label": "tool:weather", "state": "fail", "meta": "40ms", "source": "tentacle"},
            {"label": "tool:memory_when", "state": "running", "source": "builtin"}
        ]}),
    );
    IntentApplier::set_slot_binding(&mut tags, Some("trajectory".into()));
    IntentApplier::push_node(&mut snap, tags);
    IntentApplier::push_node(&mut snap, button);
    IntentApplier::push_node(&mut snap, history);
    IntentApplier::set_active_focus(&mut snap, Some("text_1".to_string()));
    /* **夹具必须自报身份**（2026-12-12 实测的缺口）：`mock-agent` 过去从不设 `metrics.fixture`
     * ⇒ 状态栏的 `[src:…]` 会把它报成 **live**（而它明明是本仓夹具）。
     * 那一格（`[src:`）属状态栏**必活类**，读错就等于"在跑哪条链"只能靠推断——
     * 这正是本季两次假绿的来源。live-agent 的回落快照早就自报了，这里补齐。 */
    let mut v = serde_json::json!({
        "epoch_time": snap.epoch_time(),
        "status": snap.status(),
        "metrics": { "fixture": true },
        "semantic_tree": serde_json::to_value(snap.semantic_tree()).unwrap_or_default(),
    });
    if std::env::var("MOCK_CONVERSATION").is_ok() {
        v["conversation"] = serde_json::json!({
            "entries": [
                {"seq": 1, "role": "driver", "text": "PROJECTION_ONE_OK"},
                {"seq": 2, "role": "helix", "text": format!("PROJECTION_TWO_OK {}", "L".repeat(400)) + " "},
            ],
            "as_of_seq": 2,
            "has_more": false,
        });
    }
    serde_json::from_value::<SemanticSnapshot>(v).unwrap_or(snap)
}

fn handle_action(action: ActionRequest) -> ActionResponse {
    /* 同一份"只演示一条路径"的约束：走事件流时不冒充动作定稿（否则又变两条来源）。 */
    if std::env::var("MOCK_EMIT").as_deref() != Ok("action") {
        return ActionResponse::Failure {
            error: "本夹具走事件流（MOCK_EMIT!=action）：动作定稿未接线".to_string(),
            recoverable: true,
        };
    }
    eprintln!("Received action request: {:?}", action);
    let received = action.parameters.get("message").and_then(|v| v.as_str()).unwrap_or("");
    ActionResponse::Success {
        message: format!("Action '{}' executed successfully · message={}", action.action_id, received)
    }
}
