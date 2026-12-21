// ui/src/app.rs
//! TUI application orchestrator for Cellrix.
//! 
//! Aligned with:
//! - CI-144 Protocol Family
//! - CIB19 (BIND-19) standard heartbeats and timeouts (no hardcoding)

pub mod dispatch;
pub mod state;
pub mod writers;
pub mod terminal;
pub mod handler;
pub mod dispatcher;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, Mutex};
use ratatui::Terminal; // 完美修复：精确补上丢失的 Terminal 命名空间！

use cellrix_protocol::{AgentEvent, NodeType};
use cellrix_transport::CapTransport;
use cellrix_protocol::anaphase::AgentSnapshot;
use cellrix_transport::anaphase_client::AnaphaseClient;

use crate::{Renderer, UiError};
use state::{ActiveView, AppState};
use terminal::TerminalGuard;
use handler::{InputHandler, KeyMap};
use dispatcher::EventDispatcher;

pub const DEFAULT_HEARTBEAT_TIMEOUT_SECS: u64 = 40;

/// **侧栏默认是否显示**——默认值的**唯一源**（2026-12-11）。
///
/// 为什么单独拿出来：它是一个**夹具会跟着走**的默认值。过去 `App::new` 写 `unwrap_or(true)`、
/// `render_on_demand_tests.rs` 的夹具写 `sidebar_visible: true`，两处各写一个字面量
/// ⇒ 默认值一改，夹具不会报错，而是静静地测另一件事（"夹具跟不上"就是这么来的）。
/// 现在只留一个字面量，夹具引用它：**想分叉得先改常量，看得见**。
/// 注：默认值本身属**待 owner 裁**（B1 余项）；这里不改值，只收口位置。
pub const DEFAULT_SIDEBAR_VISIBLE: bool = true;

/// 侧栏可见性的解析（**纯函数**，不读环境）：只认 `"0"` 为关，其余均开。
/// 纯函数才好两向判（`None` / `"0"` / `"1"`），而不用在测试里改进程级环境变量（并发不安全）。
pub fn sidebar_visible_from_env(raw: Option<&str>) -> bool {
    raw.map(|v| v != "0").unwrap_or(DEFAULT_SIDEBAR_VISIBLE)
}

/// 焦点域（2026-12-11）：只有两个——**状态栏只读，不进循环**。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusDomain { Main, Sidebar }

pub struct App {
    transport: Box<dyn CapTransport>,
    renderer: Renderer,
    event_rx: mpsc::Receiver<AgentEvent>,
    activity_rx: tokio::sync::watch::Receiver<String>,
    key_rx: mpsc::Receiver<crossterm::event::Event>,
    state: AppState,
    req_map: Arc<Mutex<HashMap<String, tokio::sync::oneshot::Sender<cellrix_protocol::ActionResponse>>>>,
    pub key_map: KeyMap,
    /// P2-2：数据驱动的按键表（换文件即换键）；`key_map` 保留为旧默认，逐步退役。
    pub keymap_data: crate::keymap::KeyMap,
    /// P2-1：交互模式（事实层状态；进事件流供 agent 读取）。
    pub interaction_mode: cellrix_protocol::InteractionMode,
    /// P2-1：写模式事实的落点（None ⇒ 不写，测试可注入临时路径）。
    /// **模式事件的落点由调用方显式注入**（`--mode-stream` + `--intent-period` + `--intent-time`）。
    /// 不再读 env、不再自持 `seq` 计数器 —— 编号由 `mode_event::next_mode_seq` 按流内 max+1 分配
    /// （`VISION` 边界判读 §2：写入方读流；视图层不得自持计数器）。
    pub mode_sink: Option<(std::path::PathBuf, String, String)>,
    /// 上一帧画出的节点 id（只为差分；**不进事实层**，关掉进程就没了）。
    pub last_node_ids: Vec<String>,
    /// **思考流块数**（2026-12-10 · 六流盘点步骤 1）：只计数，不上屏内容。
    /// 内容是推理计划 JSON，直接显示会让用户以为答非所问；先有管道与读数，再谈展示形态。
    pub thinking_chunks: u64,
    /// **思考内容尾部**（2026-12-10）：用户要看到"在想什么"，不是"数了多少块"。
    /// 只留尾部（不截断语义，只截长度），完整轨迹仍在上游/事件流里。
    pub thinking_tail: String,
    /// 最后一次收到思考块的时刻（用于**按需折叠**：静默 2 秒即收起）。
    pub last_think_at: std::time::Instant,
    /// 视图档位（来自配置，缺省 standard）；**折叠等能力只经策略表读**。
    pub view_mode: crate::presentation::ViewMode,
    /// 最近一帧的可用尺寸（只为**断点**与状态栏报数；不进事实层）。
    pub current_width: u16,
    pub current_height: u16,
    /// 用户显式要求"显示全部区域"（小屏也显示）——隐藏的**取回入口**。
    pub force_all_zones: bool,
    /// 侧栏里选中的会话序号（0-based）。`None` ⇒ 没选（不静默用默认）。
    pub session_sel: Option<usize>,
    /// Lazy session tree (view state): one root expanded at a time; its fetched turns.
    pub session_expanded: Option<String>,
    pub session_turns: Vec<(String, String)>,
    pub session_turns_cache: HashMap<String, Vec<(String, String)>>,
    pub anaphase_endpoint: Option<String>,
    /// **侧栏是否显示**（视图状态，不进 `AppState`，与 `chat_scroll` 同族）。
    pub sidebar_visible: bool,
    /// **焦点域**：`Main`（输入/对话）或 `Sidebar`（会话列表）。**Status 不进循环**（只读）。
    pub focus_domain: FocusDomain,
    /// **详细状态是否展开**（`Ctrl+G`）。展开前的焦点域用于 `Esc` 归还。
    pub status_detail: bool,
    pub focus_before_detail: FocusDomain,
    /// 上次点击（时刻 + 行列）：用于**双击激活**（同一格 400ms 内两次）。
    pub last_click: Option<(std::time::Instant, u16, u16)>,
    /// 思考区展开态与滚动（视图状态；`alt+t` 切换）。
    pub think_expanded: bool,
    pub think_scroll: u16,
    /// **每流生命周期**（2026-12-11 · 根治方向）：思考/正文/工具各一份状态，
    /// 关闭后该流拒收块；`close_all` 表示"本轮已定稿"。取代单个 `stream_closed` 布尔。
    pub lifecycles: crate::lifecycle::Lifecycles,
    /// 是否有动作请求正在等待（阻塞式 await）：为真时**不判心跳超时**。
    pub request_in_flight: bool,
    /// 上一帧的差分读数（出现/消失），状态栏用。
    pub frame_diff: (usize, usize),
    /// **agent 声明的 manifest**（2026-12-06）：布局引擎要靠它拿到 `layout_hints.grid`。
    /// 以前 `render(..., None, ...)` 把它丢了 ⇒ **声明过的区域在 TUI 里从未生效**，
    /// 屏幕一直是隐式三槽（实测：`System State`、`Scrape`、状态栏，没有 trajectory 带）。
    pub manifest: cellrix_protocol::CapabilityManifest,
    /// **本进程的布局限额**（2026-12-11）：`layout_limits_from_env()` 的**唯一落点**。
    ///
    /// 修的是一个"配置在说谎"：`layout_limits_from_env()` 一直存在（有解析、有夹紧、有单元判据），
    /// 但**没有任何生产调用方**——绘制路径三处都写 `LayoutLimits::default()`
    /// ⇒ `CELLRIX_STATUS_ROWS` / `CELLRIX_PROCESS_MAX_ROWS` / `CELLRIX_THINK_KEEP_CHARS`
    /// 这些环境变量**读得到、改了没效果**。现在启动时解析一次、存这里，三处都读它。
    pub limits: crate::presentation::LayoutLimits,
    /// **配置解析出的问题**（2026-12-11）：`layout_limits_from_env()` 的 notes —— 非法/越界的值。
    ///
    /// 过去这些只 `eprintln!` 一行：全屏 TUI 下立刻被第一帧覆盖 ⇒ **等于没有**。
    /// 现在既打印也**上屏**（状态栏 `[cfg:N bad]`，属必活类），因为"配置写错了"与"配置没写"在屏上
    /// 必须分得开——否则用户改了环境变量却看到"什么都没变"，只会以为代码不认。
    pub cfg_notes: Vec<String>,
    /// `call_id -> tool` 的**可丢弃派生视图**（2026-12-06）：`ToolCallEnd` 事件不携带工具名，
    /// 于是状态栏收尾只写得出 `[tool:c1] ended` —— 读了却不知道是哪个工具结束。
    /// 它不属事实面（事实在事件流里），丢了最多少一个名字 ⇒ 放 App，不进 `AppState`。
    pub tool_names: std::collections::HashMap<String, String>,
    /// 对话记录的滚动量（0 = 贴底）。**可丢弃视图状态** ⇒ 放 App，不进 `AppState`。
    pub chat_scroll: usize,
    /// 是否配置了 anaphase 投影源（灯用；不参与任何请求）
    pub anaphase_configured: bool,
    /// 是否配置了 Tuck 审计源（灯用）
    pub tuck_configured: bool,
    /// 各组件健康（来自 anaphase `/v1/health` 的 checks）：`(name, ok)`。**只显示报上来的**。
    pub health_checks: Vec<(String, bool)>,
    /// 健康检查的发送端（与 `health_checks` 配对；`run()` 每轮 drain）。
    pub health_tx: mpsc::Sender<Vec<(String, bool)>>,
    health_rx: mpsc::Receiver<Vec<(String, bool)>>,
    /// 翻页步长（半屏量级）。**改动只需这一处**。
    /// 模式事件的序号（单调；append-only）。

    pub heartbeat_timeout: Duration,
    /// Candidate G: cockpit projection channel (poller -> UI).
    cockpit_rx: Option<mpsc::Receiver<AgentSnapshot>>,
    /// **按需取数**（2026-12-04 M1.1）：默认不轮询，切到 cockpit / 显式刷新时取一次。
    /// 这是「怎么取」的句柄，不是事实 —— 事实是取回后写进 `AppState.cockpit` 的那份。
    cockpit_client: Option<std::sync::Arc<dyn CockpitSource>>,
    /// **真正发起取数的次数**（M1.2）。`App` 字段而非 `AppState`：它不进 hash 域、不是事实。
    pub fetch_call_count: u64,
    /// **仅测试**：对拍用的「每轮必画」基线轨（M1.3）。`cfg(test)` ⇒ 不进生产二进制。
    #[cfg(test)]
    pub force_draw_every_round: bool,
    /// **仅测试**：强度分项之一 —— `renderer.render` 被调用几次（M1.4）。
    #[cfg(test)]
    pub render_calls: u64,
    /// **仅测试**：ProveTrack 面板重建次数 —— 它**绕过 `renderer.render`**，
    /// 所以必须单列，否则会出现「draw 涨、render 强度 0」的假读数（M1.4）。
    #[cfg(test)]
    pub prove_track_calls: u64,
    /// ProveTrack: audit-query projection channel (poller -> UI).
    prove_track_rx: Option<mpsc::Receiver<cellrix_protocol::prove_track::ProveTrackQuery>>,
}

/// **视图身份**（2026-12-04 件庚 v3·修正 1）：用既有 `rows + paint_a + grid_hash`
/// 作为唯一内容变更判据。`grid.rs:8-10` 明写「no clock, no randomness, no IO ⇒
/// same state ⇒ same grid」，`rows()` 只读 status/label/content/focused（`grid.rs:19-23`）
/// ⇒ `epoch_time` **不参与**视图身份：对端推帧但内容没变时 hash 不变。
pub fn view_identity(snap: &cellrix_protocol::SemanticSnapshot, w: usize, h: usize) -> u64 {
    view_identity_with_chat(snap, w, h, &[])
}

/// 同上，并把**对话记录**并进身份（2026-12-04）。
///
/// 为什么必须并进来：对话面板是**画出去的**（`widgets/input_box.rs` 逐行渲染 `entry.ts` 与正文），
/// 但它的内容不在 `rows()` 里 ⇒ 以前只靠「键事件 ⇒ `input_dirty`」间接保证重画。
/// 那条保证是一条**没人写下来的不变式**：一旦哪天有非输入路径改了对话（agent 主动说一句、
/// 定时补一条），屏幕就会停在旧画面上而判据说「没变化」。
/// 现在它是结构性的：内容在身份里，改了就必画。
pub fn view_identity_with_chat(
    snap: &cellrix_protocol::SemanticSnapshot,
    w: usize,
    h: usize,
    chat: &[crate::app::state::ChatEntry],
) -> u64 {
    view_identity_full(snap, w, h, chat, 0)
}

/// 同上，并**把状态栏上的计数并进身份**（2026-12-10）。
///
/// 为什么必须：`[think:N]` 是画出去的，但它不在 `rows()` 也不在 chat 里
/// ⇒ 计数涨了 hash 不变 ⇒ **不重画** ⇒ 屏上停在第一块（实测 57 帧只显示 1）。
pub fn view_identity_full(
    snap: &cellrix_protocol::SemanticSnapshot,
    w: usize,
    h: usize,
    chat: &[crate::app::state::ChatEntry],
    status_counters: u64,
) -> u64 {
    let core = crate::grid::rows(snap);
    let grid = crate::grid::grid_hash(&crate::grid::paint_a(&core, w, h));
    /* **node_id 也是渲染输入**（`layout_engine.rs:192-197` 用它排序生成 `node_rects`，
     * `app.rs` 用 `n.id()` 建 focusable 链），而 `rows()` 不含 id（`grid.rs:19-23`）
     * ⇒ 只比 grid hash 会在「改名但不改内容」时误判空闲。这里把有序 id 表并进来。 */
    let mut ids: Vec<&str> = snap.semantic_tree().iter().map(|n| n.id()).collect();
    ids.sort_unstable();
    let mut acc: u64 = grid ^ 0xcbf29ce484222325;
    for id in ids {
        for b in id.as_bytes() {
            acc ^= *b as u64;
            acc = acc.wrapping_mul(0x100000001b3);
        }
        acc ^= 0xff; // 分隔符：避免 "ab"+"c" 与 "a"+"bc" 撞
        acc = acc.wrapping_mul(0x100000001b3);
    }
    /* 对话记录并入（同上理由）：`who/ts/text` 逐字节混入。 */
    for e in chat {
        acc ^= match e.who {
            crate::app::state::ChatWho::Driver => 0x01,
            crate::app::state::ChatWho::Helix => 0x02,
            crate::app::state::ChatWho::System => 0x03,
            crate::app::state::ChatWho::Unknown => 0x04,
        };
        acc = acc.wrapping_mul(0x100000001b3);
        for b in e.ts.as_bytes().iter().chain(e.text().as_bytes()) {
            acc ^= *b as u64;
            acc = acc.wrapping_mul(0x100000001b3);
        }
        acc ^= 0xfe; // 条目分隔符
        acc = acc.wrapping_mul(0x100000001b3);
    }
    acc ^ status_counters.wrapping_mul(0x9e3779b97f4a7c15)
}

/// 分类判定（v3 补丁·修正 1）：**`grid_hash` 只用来过滤重复的 Snapshot**；
/// 输入 / cockpit(prove_track) / 可靠性 各自置位，因为它们改的状态不在 `rows()` 里。
/// **唯一重画判据**（2026-12-04 件癸·①）。主循环只调它，不再手写五项布尔与。
///
/// 六参各自对应一类触发源，缺一即「本该画却没画」：
///   `last`/`current` — 视图身份（`grid_hash ⊕ 有序 node_id`）；`None` = 首帧
///   `side_dirty`     — cockpit / prove_track 投影值**变化**（不是 rx 非空）
///   `error_*`        — 状态栏错误双沿（None↔Some 都要画）
///   `reliability`    — 心跳超时 / StreamError / 断流
///   `input`          — 键 / 鼠标 / resize
pub fn should_redraw_gate(
    last: Option<u64>,
    current: u64,
    side_dirty: bool,
    error_dirty: bool,
    reliability: bool,
    input: bool,
) -> bool {
    last.is_none() || last != Some(current) || side_dirty || error_dirty || reliability || input
}

/// 输入事件是否与「画面」相关（件辛·格 1）：Key / Mouse / Resize 都会改可见状态
/// 或改 draw 用的尺寸 ⇒ 一律触发重画；其它事件（Focus/Paste 等）不在此列。
pub fn input_event_needs_draw(ev: &crossterm::event::Event) -> bool {
    matches!(
        ev,
        crossterm::event::Event::Key(_)
            | crossterm::event::Event::Mouse(_)
            | crossterm::event::Event::Resize(_, _)
    )
}

/// **人看得见、但 agent 按不下去的按钮**（2026-12-12）。
///
/// owner 的口径：碳硅同构 = **两侧对同一份事实直接下动作**，agent 不需要 OCR、不需要点鼠标，
/// 也能"按下 enter"。⇒ 破口就长这样：屏上有个 `ActionButton`，而它的 `action_id` 是空的——
/// 人看见它在，Enter 派发却无所指，**这条路对 agent 是不存在的**。
///
/// 返回这些节点的 id（空 ⇒ 没有破口）。纯函数：判据两向都能测，也不依赖任何外部材料。
pub fn buttons_without_action(snap: &cellrix_protocol::SemanticSnapshot) -> Vec<String> {
    snap.semantic_tree()
        .iter()
        .filter(|n| *n.node_type() == NodeType::ActionButton)
        .filter(|n| {
            n.content()
                .get("action_id")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().is_empty())
                .unwrap_or(true)
        })
        .map(|n| n.id().to_string())
        .collect()
}

/// 状态栏里**同构破口**的两条标记（2026-12-12）：`[action:N no-id]` / `[action:N undeclared]`。
///
/// 为什么上屏：这两类破口的表现是"按了没反应"，而**没反应与没这个按钮**在屏上同形
/// （本卷反复的那族）。它们由 `buttons_without_action` / `undeclared_actions` 两个**同一批函数**算出来，
/// TUI 与只读面的 `meta:` 行共用同一份判定。
pub fn action_hole_markers(no_id: usize, undeclared: usize) -> Vec<String> {
    let mut out = Vec::new();
    if no_id > 0 {
        out.push(format!("[action:{no_id} no-id] "));
    }
    if undeclared > 0 {
        out.push(format!("[action:{undeclared} undeclared] "));
    }
    out
}

/// **屏上能按、但 agent 没声明过的动作**（2026-12-12）。
///
/// 与 `buttons_without_action` 是同一件事的另一半：那个查"按钮根本没有 id"，这个查
/// "**有 id，但 agent 的能力清单里没有它**"。后者更隐蔽——按下去会**派发到一条没被声明的动作**，
/// 而"agent 能按下 enter"这件事，前提正是**它声明过这条路**。
///
/// 返回 `(node_id, action_id)`。纯函数：两向可测，也不依赖任何外部材料。
pub fn undeclared_actions(
    snap: &cellrix_protocol::SemanticSnapshot,
    manifest: &cellrix_protocol::CapabilityManifest,
) -> Vec<(String, String)> {
    let declared: Vec<&str> = manifest.actions.iter().map(|a| a.id.as_str()).collect();
    snap.semantic_tree()
        .iter()
        .filter(|n| *n.node_type() == NodeType::ActionButton)
        .filter_map(|n| {
            let aid = n.content().get("action_id").and_then(|v| v.as_str())?.trim();
            if aid.is_empty() || declared.iter().any(|d| *d == aid) {
                None
            } else {
                Some((n.id().to_string(), aid.to_string()))
            }
        })
        .collect()
}

/// **配置写坏了**的状态栏标记（2026-12-11）：`[cfg:N bad]`。属**必活**类（`is_must_keep`）。
///
/// 为什么必须上屏：非法配置过去只有一行 `eprintln!`，全屏 TUI 下第一帧就把它盖掉
/// ⇒ 用户改了 `CELLRIX_*` 却"什么都没变"，与"代码不认这个变量"在屏上完全一样。
pub fn cfg_note_marker(notes: &[String]) -> Option<String> {
    let n = notes.len();
    if n == 0 {
        return None;
    }
    /* **带出第一项的名字**（2026-12-11）：只报条数的话，用户还得去翻 stderr（而它在全屏 TUI 下
     * 早被第一帧盖掉了）。名字取 `KEY=value …` 里 `=` 之前的部分，并去掉 `CELLRIX_` 前缀省宽度。
     * 取不到名字（格式不认识）⇒ 退回只报条数，**不编造**。 */
    match notes.first().and_then(|note| cfg_note_key(note)) {
        Some(key) => Some(format!("[cfg:{n} bad({key})] ")),
        None => Some(format!("[cfg:{n} bad] ")),
    }
}

/// 从一条配置 notice 里取出**键名**（`CELLRIX_STATUS_ROWS=abc 非法 …` ⇒ `STATUS_ROWS`）。
pub fn cfg_note_key(note: &str) -> Option<String> {
    let head = note.split_whitespace().next()?;
    let key = head.split('=').next()?;
    if key.is_empty() || key == head && !head.contains('=') {
        return None;
    }
    Some(key.trim_start_matches("CELLRIX_").to_string())
}

/// **侧栏被 Ctrl+B 收起时的状态标记**（2026-12-11）：`[sidebar:hidden ^B]`。
///
/// 为什么需要：Ctrl+B 收起侧栏是**直接不声明该区**（与断点隐藏同一条通路），但状态栏只报
/// **断点**隐藏的 zone（`[zones:…]`），于是"我自己按掉的侧栏"在屏上没有任何痕迹——
/// 用户看到"侧栏不见了"，既不知道是自己按的，也不知道怎么恢复（图例里也没有 `^B`）。
/// 标记带键位，是为了让这一行同时回答"为什么不见"和"怎么弄回来"。
pub fn sidebar_hidden_marker(visible: bool) -> Option<String> {
    (!visible).then(|| "[sidebar:hidden ^B] ".to_string())
}

/// **"落空"里有多少是我们自己按掉的**（2026-12-11 真终端读数带出来的）。
///
/// `Ctrl+B` 收起侧栏、或断点把某个区整个去掉之后，**绑到那个区的节点**会变成"绑定落空"
/// （槽位不在 grid 里了）——可那是**预期**的：区是我们故意拿掉的。把它报成 `[layout:N unbound]`
/// 等于把"你按了一下"读成"有声明写错了"，而红色标记的含义正是后者。
///
/// 口径：**故意隐藏的区**下辖的落空不计；其它落空（区从来没声明过）照旧计。
pub fn unbound_caused_by_hidden_zones(
    snap: &cellrix_protocol::SemanticSnapshot,
    hidden_zones: &[&str],
    unbound: &[String],
) -> Vec<String> {
    snap.semantic_tree()
        .iter()
        .filter(|n| {
            n.slot_binding()
                .map(|b| hidden_zones.iter().any(|z| z == &b))
                .unwrap_or(false)
        })
        .filter(|n| unbound.iter().any(|u| u == n.id()))
        .map(|n| n.id().to_string())
        .collect()
}

/// 状态栏里的"声明落空"标记（纯函数，便于判据）：0 条 ⇒ 不出现（不画空标记）。
pub fn unbound_marker(n: usize) -> Option<String> {
    (n > 0).then(|| format!("[layout:{n} unbound] "))
}

/// **声明了条件、但被判的字段在 metrics 里根本不存在**的节点（2026-12-11）。
///
/// 为什么需要：`conditions::holds` 对"字段缺失"**保守地返回不成立**（宁可少画一个）——
/// 方向没错，但它让"条件暂时不成立"与"字段名写错/上游改名"在屏上**完全一样**：
/// 面板永远不出现，而没有任何东西说它为什么不在。这与"跳过必须被计数"是同一族。
///
/// 与"隐藏"的区别（判据就落在这里）：
/// - 字段在、条件不成立 ⇒ **隐藏**（正常，`[nodes:hidden N]` 说的是它）；
/// - 字段不在 ⇒ **条件已死**（`[when:N dead]`），要修的是声明或上游，不是等状态变化。
pub fn dead_conditions(snap: &cellrix_protocol::SemanticSnapshot) -> Vec<(String, String)> {
    let metrics = snap.metrics();
    snap.semantic_tree()
        .iter()
        .filter_map(|n| {
            let w = n.content().get("when")?;
            let field = w.get("field")?.as_str()?;
            /* `when` 不是对象 / 没有 field ⇒ 按"没声明"处理（与 `holds` 同口径），不算死条件。 */
            Some((n.id().to_string(), field.to_string()))
        })
        .filter(|(_, field)| metrics.get(field.as_str()).is_none())
        .collect()
}

/// **条件不成立的两类分开数**（2026-12-11）：`(正常隐藏, 条件已死)`。
///
/// 为什么必须分：`holds` 对"字段缺失"返回不成立 ⇒ 死条件节点**同时**进 `hidden_nodes` 与 `dead_conditions`，
/// 状态栏就会用两个标记说同一个节点（`[nodes:hidden 1]` + `[when:1 dead(f)]`），
/// 读者无法判断"到底几个面板没出现"——两处登记同一件事，正是待裁清单里禁的形态。
///
/// 口径：`hidden` 只数「字段在、条件不成立」（正常等待状态变化）；死条件由 `dead` 单独说；
/// 两者之和 = 本帧没出现的条件节点数（可对账）。
pub fn condition_partition(hidden_nodes: &[String], dead: &[(String, String)]) -> (usize, usize) {
    let dead_ids: std::collections::HashSet<&str> =
        dead.iter().map(|(id, _)| id.as_str()).collect();
    let alive_hidden = hidden_nodes
        .iter()
        .filter(|id| !dead_ids.contains(id.as_str()))
        .count();
    (alive_hidden, dead.len())
}

/// 状态栏里的"条件已死"标记（纯函数）：0 条 ⇒ 不出现。
///
/// **带上第一个字段名**（2026-12-11）：只给条数的话，修复动作还缺"哪个名字错了"——
/// 那只能开调试再跑一遍。带一个名字就够了（状态栏不是日志），条数仍由 `N` 如实给出。
pub fn dead_condition_marker(dead: &[(String, String)]) -> Option<String> {
    match dead.first() {
        None => None,
        Some((_, field)) => Some(format!("[when:{} dead({field})] ", dead.len())),
    }
}

/// **节点差分**（2026-12-09）：相邻两帧按 id 比较，报"出现几项 / 消失几项"。
///
/// 为什么需要：视图层现在**没有任何"变了没有"的读数**——节点悄悄消失与"本来就只有这些"
/// 在屏幕上完全一样（同族于"跳过必须被计数"）。这里只做纯比较，不持有历史、不新增事实。
pub fn node_diff(prev: &[String], curr: &[String]) -> (usize, usize) {
    let appeared = curr.iter().filter(|id| !prev.contains(id)).count();
    let vanished = prev.iter().filter(|id| !curr.contains(id)).count();
    (appeared, vanished)
}

/// **我在跑哪条链**（纯函数）：夹具自报 `metrics.fixture` ⇒ `fixture`，否则 `live`。
/// 为什么要上屏：这一周两次假绿都源于"其实在跑夹具却以为在跑真链"，而那是**推断**，不是读数。
pub fn source_marker(fixture: bool) -> String {
    format!("[src:{}] ", if fixture { "fixture" } else { "live" })
}

/// **复制确认标记**（纯函数）：只报尺寸，**不回显被复制的正文**。
/// 状态栏是读数区，不是内容区——把正文塞进去会挤掉真正的读数（实测发生过）。
pub fn copy_marker(cols: usize, rows: usize) -> String {
    format!("[copy:{cols}x{rows}]")
}

/// **这条事件是思考流还是对话正文**（纯函数，判据用）：
/// `message_id == crate::stream_ids::MSG_THINKING` ⇒ 只计数；其余照旧进对话。
pub fn thinking_goes_to_counter_not_chat(message_id: &str) -> bool {
    message_id == crate::stream_ids::MSG_THINKING
}

/// 状态栏里的"条件隐藏"标记（纯函数）：0 条 ⇒ 不出现（不画空标记）。
pub fn hidden_marker(n: usize) -> Option<String> {
    (n > 0).then(|| format!("[nodes:hidden {n}] "))
}

/// 状态栏里的差分标记（纯函数）：两项都为 0 ⇒ 不出现（不画空标记）。
pub fn diff_marker(appeared: usize, vanished: usize) -> Option<String> {
    (appeared > 0 || vanished > 0).then(|| format!("[nodes:+{appeared} -{vanished}] "))
}

/// 取一次 cockpit 投影的最小接口（2026-12-04 M1.1）。
///
/// **为什么不直接用 `AnaphaseClient`**：那个 trait 有 49 个方法，假实现不可写 ⇒
/// 按需取数的判据只能落在"没测到执行路径"的参数上（本会话刚抓过的坑）。
/// 这里只留「取一次」这一个能力：真实现是 CLI 里的适配器，测试里是 1 个方法的假件。
pub trait CockpitSource: Send + Sync {
    /// 手写 boxed future：**不引新依赖**（`async-trait` 在本 crate 只是 dev-dependency）。
    fn fetch<'a>(&'a self) -> std::pin::Pin<Box<dyn std::future::Future<Output = Option<AgentSnapshot>> + Send + 'a>>;
}

impl App {
    /// **未投影标记**（2026-12-13 封后门）：投影里没有、但本地**有**的事实 ⇒ 屏上具名。
    ///
    /// 三态：投影有内容 ⇒ 不标；本地有、投影无 ⇒ 标记；两边都无 ⇒ 不标。
    /// **不许一片空白**：空白与"没有对话"在屏上同形，人分不出是"没说过话"还是"看不见"。
    fn unprojected_marks(&self) -> Vec<&'static str> {
        let mut marks: Vec<&'static str> = Vec::new();
        let snap = self.state.snapshot();
        if !self.state.chat_history().is_empty()
            && crate::presentation::conversation_from_projection(snap).is_empty()
        {
            marks.push("[chat:unprojected]");
        }
        if self.state.last_response().is_some()
            && crate::presentation::last_response_from_projection(snap).is_none()
        {
            marks.push("[response:unprojected]");
        }
        /* 计数是"收到过推理"的证据；尾巴可能已被轮次收口清空（`app.rs:977`），
         * 但"收到过"这件事仍然必须被说出来——否则清空后屏上就变成"什么都没有发生过"。 */
        if !self.state.prove_track().entries.is_empty()
            && crate::presentation::prove_track_from_projection(snap).entries.is_empty()
        {
            marks.push("[prove:unprojected]");
        }
        if self.state.error().is_some() && crate::presentation::error_from_projection(snap).is_none() {
            marks.push("[error:unprojected]");
        }
        if (self.thinking_chunks > 0 || !self.thinking_tail.is_empty())
            && crate::presentation::thinking_from_projection(snap).is_empty()
        {
            marks.push("[thinking:unprojected]");
        }
        marks
    }

    /// 对话翻页步长（半屏量级）。**改动只需这一处**。
    const CHAT_SCROLL_STEP: usize = 5;

    /// 显式注入「人确认」落点（2026-12-03 件乙''·格 B）。**新增式**公开方法，
    /// 不改既有字段与签名；参数由 CLI 的参数分支提供，不经 env、不读钟。
    /// 显式注入模式事件的落点（`(path, period, time)`）；`None` ⇒ 不写（默认）。
    pub fn set_mode_sink(&mut self, v: Option<(std::path::PathBuf, String, String)>) {
        self.mode_sink = v;
    }

    pub fn set_intent_sink(
        &mut self,
        v: Option<(std::path::PathBuf, String, String, Option<String>)>,
    ) {
        self.state.set_intent_sink(v);
    }

/// 状态栏的**断点**报数（纯函数）：该断点下被隐藏的 zone 名，空 ⇒ 不显示。
///
/// 只报**断点**隐藏（尺寸造成的），不报人按掉的 sidebar（那由 `[sidebar:hidden ^B]` 说）——
/// 同一件事不许两处登记。输入是本帧算好的列表，**不在这里重算断点**（否则又成了第二个源）。
fn zones_note(bp_hidden: &[&str]) -> Option<String> {
    (!bp_hidden.is_empty()).then(|| format!("[zones:{}] ", bp_hidden.join(",")))
}

/// **按断点裁剪 manifest 的 grid**（附录 Q）：只去掉"该档不出现"的行，其它原样。
/// 侧栏会话条数（来自快照节点 `sessions` 的 `branches`；没有 ⇒ 0）。
    /// Select-experience must hand keyboard focus back to the needs_input action; FocusManager::rebuild
    /// deliberately preserves a still-valid current focus, so merely clearing focus_user_set is not enough.
    fn focus_chat_input(&mut self) {
        let Some(action) = self.state.input_action().map(str::to_string) else { return; };
        let Some(id) = self.state.snapshot().and_then(|s| s.semantic_tree().iter().find(|n| n.content().get("action_id").and_then(|v| v.as_str()) == Some(action.as_str())).map(|n| n.id().to_string())) else { return; };
        crate::app::writers::focus_manager_mut(&mut self.state).active_focus_id = Some(id);
    }

    fn session_count(&self) -> usize {
        self.state
            .snapshot()
            .and_then(|s| s.semantic_tree().iter().find(|n| n.id() == "sessions"))
            .and_then(|n| n.content().get("branches").and_then(|b| b.as_array()).map(|a| a.len()))
            .unwrap_or(0)
    }

    pub async fn new(mut transport: Box<dyn CapTransport>) -> Result<Self, UiError> {
        /* **布局限额解析一次**（2026-12-11）：非法值要**说出来**，不静默回落。 */
        let (limits, limit_notes) = crate::presentation::layout_limits_from_env();
        for note in &limit_notes {
            eprintln!("[cellrix] 配置：{note}");
        }
        let (manifest, raw_stream) = transport.connect().await?;
        let (health_tx, health_rx) = mpsc::channel::<Vec<(String, bool)>>(8);

        let (event_tx, event_rx) = mpsc::channel(32);
        let (key_tx, key_rx) = mpsc::channel(32);
        let (activity_tx, activity_rx) = tokio::sync::watch::channel(String::new());
        let req_map = Arc::new(Mutex::new(HashMap::new()));

        let stream = raw_stream;
        let req_map_clone = Arc::clone(&req_map);
        tokio::spawn(async move {
            EventDispatcher::background_dispatch(stream, event_tx, req_map_clone, activity_tx).await;
        });

        tokio::spawn(async move {
            EventDispatcher::capture_key_events(key_tx).await;
        });

        Ok(Self {
            cockpit_rx: None,
            cockpit_client: None,
            fetch_call_count: 0,
            #[cfg(test)]
            force_draw_every_round: false,
            #[cfg(test)]
            render_calls: 0,
            #[cfg(test)]
            prove_track_calls: 0,
            prove_track_rx: None,
            transport,
            renderer: Renderer::new(),
            last_node_ids: Vec::new(),
            thinking_chunks: 0,
            thinking_tail: String::new(),
            last_think_at: std::time::Instant::now(),
            view_mode: crate::presentation::view_mode_from_env().0,
            current_width: 0,
            current_height: 0,
            force_all_zones: false,
            session_sel: None,
            session_expanded: None,
            session_turns: Vec::new(),
            session_turns_cache: HashMap::new(),
            anaphase_endpoint: None,
            focus_domain: FocusDomain::Main,
            status_detail: false,
            focus_before_detail: FocusDomain::Main,
            sidebar_visible: sidebar_visible_from_env(
                std::env::var("CELLRIX_SIDEBAR_VISIBLE").ok().as_deref(),
            ),
            last_click: None,
            think_expanded: false,
            think_scroll: 0,
            lifecycles: crate::lifecycle::Lifecycles::default(),
            request_in_flight: false,
            frame_diff: (0, 0),
            event_rx,
            activity_rx,
            key_rx,
            state: AppState::new(manifest.agent_name.clone()),
            req_map,
            key_map: KeyMap::default(),
            keymap_data: crate::keymap::KeyMap::default_map(),
            interaction_mode: cellrix_protocol::InteractionMode::Normal,
            mode_sink: None, // 由 `set_mode_sink` 显式注入；**默认不写**
            limits,
            cfg_notes: limit_notes,
            manifest: manifest.clone(),
            tool_names: std::collections::HashMap::new(),
            chat_scroll: 0,
            anaphase_configured: false,
            tuck_configured: false,
            health_checks: Vec::new(),
            health_tx: health_tx.clone(),
            health_rx,

            heartbeat_timeout: Duration::from_secs(DEFAULT_HEARTBEAT_TIMEOUT_SECS),
        })
    }

    /// Candidate G: attach the cockpit poller. A background task refreshes
    /// the snapshot projection on a fixed interval (one HTTP fetch per tick);
    /// the UI drains the latest value before each frame.
    /// **按需模式**（M1.1）：只登记 client，**不 spawn**；由 `fetch_cockpit_once` 显式取数。
    pub fn set_cockpit_client(&mut self, client: std::sync::Arc<dyn CockpitSource>) {
        self.cockpit_client = Some(client);
    }

    /// 取一次 cockpit 投影（视图切换 / 显式刷新时调用）。返回是否取到。
    /// **不进 AppState 的新字段**：结果写既有 `cockpit`。
    pub async fn fetch_cockpit_once(&mut self) -> bool {
        let Some(client) = self.cockpit_client.clone() else {
            return false;
        };
        self.fetch_call_count += 1;
        match client.fetch().await {
            Some(snap) => {
                self.state.set_cockpit(snap);
                true
            }
            None => false, // 瞬时失败：不假装取到，也不阻塞
        }
    }

    /// 健康检查通道的发送端（CLI 的轮询任务用它推最新检查结果）。
    pub fn health_handle(&self) -> mpsc::Sender<Vec<(String, bool)>> {
        self.health_tx.clone()
    }

    pub fn set_anaphase_endpoint(&mut self, ep: Option<String>) {
        self.anaphase_endpoint = ep.filter(|s| !s.trim().is_empty());
    }

    /// Fetch only the selected root's turn slice and fold it into the local view snapshot.
    /// Expansion is view state; it never writes back to the session event store.
    async fn toggle_session_expand(&mut self, root: &str) {
        if self.session_expanded.as_deref() == Some(root) {
            self.session_expanded = None; self.apply_session_expansion(); return;
        }
        if let Some(rows) = self.session_turns_cache.get(root).cloned() {
            self.session_expanded = Some(root.to_string()); self.session_turns = rows; self.apply_session_expansion(); return;
        }
        let Some(ep) = self.anaphase_endpoint.clone() else {
            crate::app::writers::set_last_response(&mut self.state, Some("[session: 未配置 anaphase endpoint，无法展开轮次]".to_string()));
            return;
        };
        match cellrix_transport::anaphase_client::HttpAnaphaseClient::new(ep).get_session_turns(root).await {
            Ok(v) => {
                let mut ps: Vec<(String, String, String)> = v.get("periods").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|p| Some((p.get("first_ts")?.as_str()?.to_string(), p.get("period_id")?.as_str()?.to_string(), p.get("preview").and_then(|x| x.as_str()).unwrap_or("").to_string()))).collect()).unwrap_or_default();
                ps.sort_by(|a, b| a.0.cmp(&b.0));
                self.session_turns = ps.iter().enumerate().map(|(i, (_, pid, prev))| (pid.clone(), format!("  ↳ {}. {}", i + 1, prev.chars().take(70).collect::<String>()))).collect();
                self.session_turns_cache.insert(root.to_string(), self.session_turns.clone());
                self.session_expanded = Some(root.to_string());
                self.apply_session_expansion();
            }
            Err(e) => crate::app::writers::set_last_response(&mut self.state, Some(format!("[session: 展开失败：{e}]"))),
        }
    }

    /// Rebuild the in-memory `sessions` node from root rows + (if expanded) its loaded turns.
    fn apply_session_expansion(&mut self) {
        let Some(snap) = self.state.snapshot().cloned() else { return; };
        let Some(node) = snap.semantic_tree().iter().find(|n| n.id() == "sessions") else { return; };
        let content = node.content().clone();
        let Some(branches) = content.get("branches").and_then(|x| x.as_array()) else { return; };
        let ids = content.get("conversation_ids").and_then(|x| x.as_array()).cloned().unwrap_or_default();
        let old_pids = content.get("period_ids").and_then(|x| x.as_array()).cloned().unwrap_or_default();
        let mut out_b = Vec::new(); let mut out_c = Vec::new(); let mut out_p = Vec::new();
        for i in 0..branches.len() {
            if !old_pids.is_empty() && old_pids.get(i).and_then(|x| x.as_str()).map(|s| !s.is_empty()).unwrap_or(false) { continue; }
            let cid = ids.get(i).and_then(|x| x.as_str()).unwrap_or("").to_string();
            out_b.push(branches[i].clone()); out_c.push(cid.clone()); out_p.push(String::new());
            if self.session_expanded.as_deref() == Some(cid.as_str()) {
                for (pid, label) in &self.session_turns { out_b.push(serde_json::json!(label)); out_c.push(cid.clone()); out_p.push(pid.clone()); }
            }
        }
        let new_content = serde_json::json!({"branches": out_b, "conversation_ids": out_c, "period_ids": out_p});
        if new_content == content { return; }
        let mut snap = snap;
        if snap.set_node_content("sessions", new_content) { crate::app::writers::set_snapshot(&mut self.state, Some(snap)); }
    }

    /// Enter/click the selected session row: root => expand/collapse; turn => resume that turn.
    async fn activate_session_row(&mut self, idx: usize) {
        let Some(id) = self.state.session_id_at(idx) else { return; };
        let pid = self.state.session_period_at(idx).unwrap_or_default();
        if !id.is_empty() && pid.is_empty() && self.anaphase_endpoint.is_some() {
            self.toggle_session_expand(&id).await;
            return;
        }
        InputHandler::send_resume_session(&mut self.transport, &self.req_map, &id, &pid).await;
        self.focus_domain = FocusDomain::Main;
        crate::app::writers::set_focus_user_set(&mut self.state, false);
        self.focus_chat_input();
        self.chat_scroll = 0;
    }

    /// A new user turn may add a period to the expanded root; drop the cached slice and
    /// collapse so the next expand fetches fresh rows (no stale tree).
    fn invalidate_session_turns(&mut self) {
        self.session_turns_cache.clear();
        if self.session_expanded.is_some() { self.session_expanded = None; self.session_turns.clear(); self.apply_session_expansion(); }
    }

    pub fn attach_cockpit(&mut self, client: Arc<dyn AnaphaseClient>, poll_interval: Duration) {
        let (tx, rx) = mpsc::channel(8);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(poll_interval);
            loop {
                tick.tick().await;
                match client.get_snapshot().await {
                    Ok(snap) => {
                        if tx.send(snap).await.is_err() {
                            break; // UI gone
                        }
                    }
                    Err(_) => { /* transient — keep polling */ }
                }
            }
        });
        self.cockpit_rx = Some(rx);
    }

    /// ProveTrack: attach the audit poller. A background task refetches the
    /// latest `limit` chain entries on a fixed interval (one `/v1/audit`
    /// fetch per tick, always newest-first view); the UI drains the latest
    /// value before each frame. The trace filter is applied locally by the
    /// widget — the gateway is never spammed with filter churn.
    pub fn attach_prove_track(
        &mut self,
        client: Arc<dyn cellrix_transport::tuck_audit_client::TuckAuditFetcher>,
        poll_interval: Duration,
        limit: usize,
    ) {
        let (tx, rx) = mpsc::channel(8);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(poll_interval);
            loop {
                tick.tick().await;
                let q = cellrix_transport::tuck_audit_client::AuditQuery {
                    limit: Some(limit),
                    ..Default::default()
                };
                match client.fetch(&q).await {
                    Ok(query) => {
                        if tx.send(query).await.is_err() {
                            break; // UI gone
                        }
                    }
                    Err(_) => { /* transient — keep polling */ }
                }
            }
        });
        self.prove_track_rx = Some(rx);
    }

    pub async fn run(&mut self) -> Result<(), UiError> {
        let mut guard = TerminalGuard::create()?;
        let result = self.run_loop(&mut guard.terminal).await;
        result
    }

    /// 主循环：**对 backend 泛型**（2026-12-04 件子·2b）。类型参数不是状态 ——
    /// `AppState` 一个字段都没加；生产路径仍由 `run()` 传入 `CrosstermBackend<Stdout>`，
    /// 逐字不变；测试可注入 `Terminal<TestBackend>` 驱动**真实循环**。
    pub(crate) async fn run_loop<B: ratatui::backend::Backend>(
        &mut self,
        terminal: &mut Terminal<B>,
    ) -> Result<(), UiError> {
        /* 水位：**循环局部派生值**，AppState 零新增（禁令 1）。 */
        let mut last_identity: Option<u64> = None;
        let mut pending_action: Option<String> = None;
        let mut action_started: Option<Instant> = None;
        let mut last_action_secs: u64 = 0;
        let mut input_dirty = true; // 首帧必画
        let mut cockpit_dirty = true; // 首帧必画
        let mut reliability_dirty = true; // 首帧必画
        let mut last_error: Option<String> = None;
        /* 格 B：执行次数为**循环局部**，不进 AppState、不建状态文件。
         * 固定窗口读数与空闲窗口 0 属格 D（本轮不做，不编绿）。 */
        let mut draw_count: u64 = 0;
        /* 两个**不同**计量（M1.2）：
         *   `drain_count`      = 从通道里**收到**的投影消息数（下游，已去重）
         *   `fetch_call_count` = 真正**发起取数**的次数（上游，包含回退轮询的无条件取数）
         * 混成一个数就会把「没变化被丢弃」读成「没取数」。 */
        let mut drain_count: u64 = 0;
        loop {
            /* **等待回答期间不判心跳**（2026-12-11 实测）：动作请求是**阻塞式 await**，
             * 期间事件循环不转 ⇒ 心跳事件排队、`last_heartbeat` 不刷新 ⇒ 40 秒后误报
             * "Connection lost"，而答案随后就到了（用户实测："提示连不上，但没多久答案出来了"）。
             * 这是**量具误判**，不是连接断了。 */
            if !self.request_in_flight
                && self.state.last_heartbeat().elapsed() > self.heartbeat_timeout
            {
                eprintln!(
                    "[cellrix] 心跳超时：{:?} 内没有收到 agent 的心跳（对端可能已死或阻塞）",
                    self.heartbeat_timeout
                );
                crate::app::writers::set_error(&mut self.state, Some("Connection lost: No heartbeat received within the timeout budget".to_string()));
            }

            let mut just_finished = false;
            if let Some(aid) = pending_action.clone() {
                if let Some(res) = self.transport.try_take_action_response() {
                    InputHandler::complete_send_response(&mut self.state, &aid, res.map_err(UiError::from));
                    self.request_in_flight = false;
                    self.state.set_last_heartbeat_now();
                    reliability_dirty = true;
                    if self.state.last_response().map(|r| r.starts_with("[chat:reply]") || r.starts_with('✗')).unwrap_or(false) {
                        self.lifecycles.close_all();
                    }
                    pending_action = None; action_started = None; just_finished = true;
                }
            }
            if pending_action.is_some() && action_started.map(|t| t.elapsed().as_millis() as u64 >= cellrix_transport::protocol::action_timeout_ms()).unwrap_or(false) {
                let aid = pending_action.take().unwrap_or_default();
                self.request_in_flight = false; self.state.set_last_heartbeat_now(); reliability_dirty = true; action_started = None;
                InputHandler::complete_send_response(&mut self.state, &aid, Err(UiError::RequestTimeout));
                self.lifecycles.close_all();
                just_finished = true;
            }
            tokio::select! {
                _ = std::future::ready(()), if just_finished => {}
                event = self.event_rx.recv() => {
                    if std::env::var("CELLRIX_LOOP_TRACE").is_ok() {
                        eprintln!("[loop-recv] {}", match &event { Some(_) => "some", None => "none" });
                    }
                    match event {
                        Some(AgentEvent::Manifest(manifest)) => {
                            let agent_name = manifest.agent_name.clone();
                            if !self.state.active_agents().contains(&agent_name) {
                                crate::app::writers::push_active_agent(&mut self.state, agent_name);
                            }
                        }
                        Some(AgentEvent::Snapshot(snap)) => {
                            crate::app::writers::set_snapshot(&mut self.state, Some(snap.clone()));
                            crate::app::writers::set_error(&mut self.state, None);
                            /* Snapshot 也是"对端活着"的证据：anaphase 每秒推快照，但 CIB19
                             * Heartbeat 是独立事件；只认 Heartbeat 会让 40s 后每条快照都
                             * 触发一次 timeout（实测 2026-12-18 空闲 40s 后每 1s 刷报错）。 */
                            crate::app::writers::set_last_heartbeat(&mut self.state, Instant::now());

                            // 焦点契约（2026-12-03）：唯一决议入口在
                            // `writers::apply_snapshot_focus`。收口前这里只把自身
                            // `current_focus` 传回 `rebuild`，从不消费
                            // `snap.active_focus()` ⇒ 首帧落到 `nodes.first()`
                            // （anaphase 的 `cognitive-loop` StateTree）；随后
                            // `pending_chat` 又把焦点改成 `needs_input` 按钮并置
                            // `input_action`，Enter 被聊天框吃掉，永远到不了
                            // `handler.rs` 的确认派发。两处派生都不是 agent 声明的事实。
                            // 现在：事实单源 = snapshot.active_focus；优先级由纯函数
                            // `resolve_focus` 一处裁决；首帧缺省不算人的选择。
                            crate::app::writers::apply_snapshot_focus(&mut self.state, &snap);

                            // 旧 agent（未声明 active_focus）保留「打开就能打字」的
                            // 首帧体验；agent 一旦声明推荐焦点，聊天框不再抢焦点、
                            // 也不置 input_action ⇒ Enter 归确认按钮。
                            let first_frame = self.state.pending_chat();
                            if first_frame {
                                crate::app::writers::set_pending_chat(&mut self.state, false);
                            }
                            if first_frame && snap.active_focus().is_none() {
                                if let Some(node) = snap.semantic_tree().iter().find(|n| {
                                    *n.node_type() == NodeType::ActionButton
                                        && n.content().get("needs_input").and_then(|v| v.as_bool()).unwrap_or(false)
                                }) {
                                    let action_id = node
                                        .content()
                                        .get("action_id")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("")
                                        .to_string();
                                    if !action_id.is_empty() {
                                        crate::app::writers::focus_manager_mut(&mut self.state).active_focus_id = Some(node.id().to_string());
                                        crate::app::writers::set_input_action(&mut self.state, Some(action_id));
                                    }
                                }
                            }
                        }
                        Some(AgentEvent::Heartbeat { .. }) => {
                            crate::app::writers::set_last_heartbeat(&mut self.state, Instant::now());
                        }
                        /* ── v2 生命周期（M-1 ①③）：状态栏是"当帧可见"的载体 ──
                         * 未收尾的判据就落在这：`RunStarted` 写一条带 run_id 的标记，`RunFinished` 改写成 finished；
                         * **缺 `RunFinished` 时屏上一直是 started** ⇒ 不假装完成，也不新增 AppState 字段（不碰 p0a 域表）。 */
                        Some(AgentEvent::RunStarted { run_id, .. }) => {
                            reliability_dirty = true;
                            crate::app::writers::set_last_response(
                                &mut self.state,
                                Some(format!("[run:{run_id}] started（未收尾）")),
                            );
                        }
                        Some(AgentEvent::RunFinished { run_id, .. }) => {
                            reliability_dirty = true;
                            crate::app::writers::set_last_response(
                                &mut self.state,
                                Some(format!("[run:{run_id}] finished")),
                            );
                        }
                        Some(AgentEvent::ToolCallStart { call_id, tool }) => {
                            reliability_dirty = true;
                            self.tool_names.insert(call_id.clone(), tool.clone());
                            crate::app::writers::set_last_response(
                                &mut self.state,
                                Some(format!(
                                    "[tool:{call_id} {tool}] {}",
                                    cellrix_protocol::AgentEvent::tool_state_word(false, None)
                                )),
                            );
                        }
                        Some(AgentEvent::ToolCallEnd { call_id, ok }) => {
                            reliability_dirty = true;
                            // 收尾也带工具名（End 事件本身不含它）：名字来自 Start 记下的派生视图；
                            // 没有 Start 的孤儿 End ⇒ 具名写 `(unknown)`，不假装知道。
                            let name = self
                                .tool_names
                                .remove(&call_id)
                                .unwrap_or_else(|| "(unknown)".to_string());
                            crate::app::writers::set_last_response(
                                &mut self.state,
                                Some(format!(
                                    "[tool:{call_id} {name}] {}",
                                    cellrix_protocol::AgentEvent::tool_state_word(true, Some(ok))
                                )),
                            );
                            /* **工具结果进消息的 Tool 块**（2026-12-11 · 块模型）：工具是这条
                             * 回答经历的一部分，不是旁边一块独立面板。 */
                            if self.lifecycles.accepts(crate::lifecycle::StreamKind::Tool) {
                                self.lifecycles.open(crate::lifecycle::StreamKind::Tool);
                                /* 工具块也要有落点：上一个分支（`TextMessageStart`）
                                 * **不再**预先建空记录（F5），所以在这里按需建。 */
                                crate::app::writers::ensure_helix_tail(&mut self.state);
                                if let Some(last) = self.state.chat_history_mut().last_mut() {
                                    if last.who == crate::app::state::ChatWho::Helix {
                                        last.blocks.push_tool(&name, ok, 0);
                                    }
                                }
                            }

                        }
                        /* 流式三段：**不写进对话记录**（那是事实面），只刷新可见性。
                         * delta 的累加语义由协议层 `AgentEvent::accumulate_text` 承担并被判据钉住（M-1 ②）。 */
                        Some(AgentEvent::TextMessageStart { message_id, .. }) => {
                            reliability_dirty = true;
                            /* **流开始 ≠ 说了一句话**（2026-12-11 · F5 余项）：这里过去先建一条
                             * **空的**助手记录，然后才等增量。若本轮以失败告终（上游不可达 / 动作失败），
                             * 这条空记录就留在对话里 —— 一个空气泡，而且让 `failure_status`
                             * 把「有记录」当成「答案已由事件流提供」。现在只在**内容真的到了**时建
                             * （`ensure_helix_tail`，思考/正文/工具三个分支共用）。 */
                            crate::app::writers::set_last_response(
                                &mut self.state,
                                Some(format!("[stream:{message_id}] …")),
                            );
                        }
                        Some(AgentEvent::TextMessageContent { message_id, delta })
                            if message_id.starts_with("l2-proof#") =>
                        {
                            reliability_dirty = true;
                            crate::app::writers::ensure_helix_tail(&mut self.state);
                            if let Some(last) = self.state.chat_history_mut().last_mut() {
                                if last.who == crate::app::state::ChatWho::Helix {
                                    last.blocks.push_proof(&delta);
                                }
                            }
                        }
                        Some(AgentEvent::TextMessageContent { message_id, delta })
                            if message_id == crate::stream_ids::MSG_SYSTEM =>
                        {
                            /* **系统提示进状态行**（2026-12-11）：桥连续不可达时上报；
                             * 不进对话正文（不是模型说的话）。 */
                            reliability_dirty = true;
                            crate::app::writers::set_last_response(&mut self.state, Some(delta));
                        }
                        Some(AgentEvent::TextMessageContent { message_id, delta })
                            if message_id == crate::stream_ids::MSG_THINKING =>
                        {
                            if !self.lifecycles.accepts(crate::lifecycle::StreamKind::Thinking) {
                                continue;
                            }
                            self.lifecycles.open(crate::lifecycle::StreamKind::Thinking);
                            self.thinking_chunks += 1;
                            /* **思考先到也要有记录**（2026-12-11 实测）：思考块常比正文先到，
                             * 若只在正文分支建记录，先到的思考会被**静默丢弃**。 */
                            crate::app::writers::ensure_helix_tail(&mut self.state);
                            crate::app::writers::append_thinking_delta(&mut self.state, &delta);
                            // 新一轮开始思考 ⇒ **展开**（按需：只在有过程时占高度）
                            self.renderer.process_collapsed = false;
                            self.last_think_at = std::time::Instant::now();
                            self.thinking_tail.push_str(&delta);
                            let keep = self.limits.think_keep_chars as usize;
                            if self.thinking_tail.chars().count() > keep {
                                // 超上限才截断，且**截断可察觉**（尾部省略号留给渲染层加）。
                                let t: String = self.thinking_tail.chars().rev().take(keep).collect();
                                self.thinking_tail = t.chars().rev().collect();
                            }
                            if std::env::var("CELLRIX_THINK_TRACE").is_ok() {
                                eprintln!("[tui-think] n={} len={}", self.thinking_chunks, delta.len());
                            }
                            reliability_dirty = true;
                        }
                        Some(AgentEvent::TextMessageContent { message_id, delta }) => {
                            if std::env::var("CELLRIX_THINK_TRACE").is_ok() {
                                eprintln!("[tui-text] id={} len={}", message_id, delta.len());
                            }
                            // 正文**进记录**；状态栏仍不逐 delta 刷
                            if !self.lifecycles.accepts(crate::lifecycle::StreamKind::Answer) {
                                // 权威回复已定稿 ⇒ 晚到的块丢弃（否则正文重复）。
                                continue;
                            }
                            reliability_dirty = true;
                            /* **没有 Helix 记录就先建一条**（2026-12-10 实测）：
                             * `append_stream_delta` 只往"最后一条 Helix"追加；若还没有，
                             * 答案流的块会被**静默丢弃** —— 用户看到的是"跑完才给"。 */
                            crate::app::writers::ensure_helix_tail(&mut self.state);
                            crate::app::writers::append_stream_delta(&mut self.state, &delta);
                        }
                        Some(AgentEvent::TextMessageEnd { message_id })
                            if message_id == crate::stream_ids::MSG_THINKING =>
                        {
                            /* **只有思考流由 End 关闭**（2026-12-11 实测修正）：
                             * 桥在"算出答案"后立刻发 `End("stream")`，而权威响应可能**更晚**到；
                             * 若此时关掉正文流，剩余增量被丢弃、而响应又为空/失败 ⇒ **正文空**（真机复现过）。
                             * 正文流只在**定稿**（响应到达）时关闭。 */
                            self.lifecycles.close(crate::lifecycle::StreamKind::Thinking);
                            reliability_dirty = true;
                        }
                        Some(AgentEvent::TextMessageEnd { message_id })
                            if message_id == crate::stream_ids::MSG_STREAM =>
                        {
                            /* 记一笔即可：**不关正文流**，等定稿。 */
                            reliability_dirty = true;
                        }
                        Some(AgentEvent::TextMessageEnd { message_id }) => {
                            reliability_dirty = true;
                            crate::app::writers::set_last_response(
                                &mut self.state,
                                Some(format!("[stream:{message_id}] done")),
                            );
                        }
                        Some(AgentEvent::StreamError(e)) => {
                            reliability_dirty = true;
                            if e == "Transport stream closed" {
                                /* **退出必须说出原因**（2026-12-10）：用户看到的是"不到 10 秒自己退了"，
                                 * 而终端的备用屏一恢复就什么都不剩 ⇒ 与"崩了""我按错了"无法区分。 */
                                eprintln!("[cellrix] 退出原因：对端关闭了事件流（agent 进程结束或 stdio 断开）");
                                crate::app::writers::set_error(&mut self.state, Some(format!("Stream error: {}", e)));
                                break;
                            } else {
                                if let Some(start) = e.find('\'') {
                                    if let Some(end) = e[start+1..].find('\'') {
                                        let name = &e[start+1..start+1+end];
                                        crate::app::writers::retain_active_agent(&mut self.state, name);
                                        if self.state.current_agent().as_deref() == Some(name) {
                                            let next_agent = self.state.active_agents().first().cloned();
                                            crate::app::writers::set_current_agent(&mut self.state, next_agent);
                                            crate::app::writers::set_snapshot(&mut self.state, None);
                                        }
                                    }
                                }
                            }
                        }
                        None => {
                            crate::app::writers::set_error(&mut self.state, Some("Agent event stream closed".to_string()));
                            break;
                        }
                    }
                }

                key_event = self.key_rx.recv() => {
                    input_dirty = true;
                    match key_event {
                        Some(crossterm::event::Event::Key(key)) => {
                            if key.kind == crossterm::event::KeyEventKind::Press {
                                /* **新一轮开始**（2026-12-11 实测）：清掉上一轮的流式状态与思考残留——
                                 * 否则"不在?"会显示上一轮的 Think 行，晚到的块也会追加到旧回复后面（正文重复）。 */
                                if key.code == crossterm::event::KeyCode::Enter
                                    && !self.state.input_buffer().trim().is_empty()
                                {
                                    self.chat_scroll = 0;
                                    self.lifecycles.begin_turn();
                                    self.thinking_tail.clear();
                                    self.thinking_chunks = 0;
                                }
                                /* P2-2/P2-1：先按 keymap 数据解析动作；代码只认动作名。
                                 * `handled` 的键（上一轮 Ctrl+E 切视图 / Tab 切模式；**本轮新增 F3 焦点框**）
                                 * 都改可见状态（`active_view` / `interaction_mode` / `last_response`）
                                 * ⇒ 必须落到本轮 draw，**不得 continue**（2026-12-04 件丑·格 A）。 */
                                let mut handled = false;
                                /* **方向键选会话**（2026-12-11）：只在**输入框为空**时接管——
                                 * 否则会抢走编辑用的上下键。这条判断本身就是"模式边界"。 */
                                /* **Enter 两种语义**（2026-12-11）：焦点在侧栏 ⇒ 进入所选会话；
                                 * 焦点在主区 ⇒ 发送消息（走既有 handler）。两条分开验。 */
                                if key.code == crossterm::event::KeyCode::Enter
                                    && self.focus_domain == FocusDomain::Sidebar
                                {
                                    if let Some(i) = self.session_sel { self.activate_session_row(i).await; }
                                    handled = true;
                                }
                                if key.code == crossterm::event::KeyCode::Esc && self.status_detail {
                                    self.status_detail = false;
                                    self.focus_domain = self.focus_before_detail;
                                    handled = true;
                                }
                                /* **Esc**：只把焦点送回主区，**不隐藏侧栏**（与 Ctrl+B 分工不同）。 */
                                if key.code == crossterm::event::KeyCode::Esc
                                    && self.focus_domain == FocusDomain::Sidebar
                                {
                                    self.focus_domain = FocusDomain::Main;
                                    handled = true;
                                }
                                if self.focus_domain == FocusDomain::Sidebar
                                    && self.session_count() > 0
                                    && matches!(key.code, crossterm::event::KeyCode::Up | crossterm::event::KeyCode::Down)
                                {
                                    let n = self.session_count();
                                    let cur = self.session_sel.unwrap_or(0);
                                    self.session_sel = Some(if key.code == crossterm::event::KeyCode::Down { if self.session_sel.is_none() { 0 } else { (cur + 1).min(n - 1) } } else { cur.saturating_sub(1) });
                                    handled = true;
                                }
                                let scroll = self.keymap_data.action_for(
                                    self.interaction_mode, &key.code, key.modifiers,
                                );
                                match scroll {
                                    Some("scroll_back") => {
                                        self.chat_scroll = self.chat_scroll.saturating_add(Self::CHAT_SCROLL_STEP);
                                        handled = true;
                                    }
                                    Some("toggle_status_detail") => {
                                        /* **Ctrl+G 展开详细状态**（2026-12-11）：状态栏只读，
                                         * 但"想看细节"必须有一条路；`Esc` 收起并**回到展开前的域**。 */
                                        self.status_detail = !self.status_detail;
                                        if self.status_detail {
                                            self.focus_before_detail = self.focus_domain;
                                        } else {
                                            self.focus_domain = self.focus_before_detail;
                                        }
                                        handled = true;
                                    }
                                    Some("toggle_sidebar") => {
                                        /* **Ctrl+B**（2026-12-11 · 参考 lazygit 的分工）：
                                         * 显示 ⇔ 隐藏；显示时**焦点进侧栏**，隐藏时**焦点回主区**。 */
                                        self.sidebar_visible = !self.sidebar_visible;
                                        self.focus_domain = if self.sidebar_visible {
                                            FocusDomain::Sidebar
                                        } else {
                                            FocusDomain::Main
                                        };
                                        handled = true;
                                    }
                                    Some("session_next")
                                    | Some("session_prev") => {
                                        let n = self.session_count();
                                        if n > 0 {
                                            let cur = self.session_sel.unwrap_or(0);
                                            let next = match scroll {
                                                Some("session_next") => (cur + 1).min(n - 1),
                                                _ => cur.saturating_sub(1),
                                            };
                                            self.session_sel = Some(if self.session_sel.is_none() && matches!(scroll, Some("session_next")) { 0 } else { next });
                                        }
                                        handled = true;
                                    }
                                    Some("session_resume") => {
                                        if std::env::var("CELLRIX_KEY_TRACE").is_ok() {
                                            eprintln!("[key] session_resume sel={:?}", self.session_sel);
                                        }
                                        if let Some(idx) = self.session_sel { self.activate_session_row(idx).await; } else {
                                            crate::app::writers::set_last_response(
                                                &mut self.state,
                                                Some("[session: 先用 ↑↓ 或 alt+j/k 选一段]".to_string()),
                                            );
                                        }
                                        handled = true;
                                    }
                                    Some("toggle_thinking") => {
                                        self.think_expanded = !self.think_expanded;
                                        handled = true;
                                    }
                                    Some("show_all_zones") => {
                                        self.force_all_zones = !self.force_all_zones;
                                        handled = true;
                                    }
                                    Some("process_back") | Some("process_forward") => {
                                        /* **两个滚动域分开**（2026-12-11 · F3）：
                                         *  - 思考展开时，`alt+↑/↓` 滚**块内部**（`think_scroll`）；
                                         *  - 否则滚过程带（`process_scroll`）。
                                         * `PgUp/PgDn` 始终是对话区（`chat_scroll`）——三者互不抢占。 */
                                        let up = matches!(scroll, Some("process_back"));
                                        if self.think_expanded {
                                            self.think_scroll = if up {
                                                self.think_scroll.saturating_add(1)
                                            } else {
                                                self.think_scroll.saturating_sub(1)
                                            };
                                        } else {
                                            self.renderer.process_scroll = if up {
                                                self.renderer.process_scroll.saturating_add(1)
                                            } else {
                                                self.renderer.process_scroll.saturating_sub(1)
                                            };
                                        }
                                        handled = true;
                                    }
                                    Some("scroll_forward") => {
                                        if self.chat_scroll == 0 {
                                            crate::app::writers::set_last_response(
                                                &mut self.state,
                                                Some("[chat:latest] 已在最新".to_string()),
                                            );
                                        }
                                        self.chat_scroll =
                                            self.chat_scroll.saturating_sub(Self::CHAT_SCROLL_STEP);
                                        handled = true;
                                    }
                                    _ => {}
                                }
                                if let Some(action) = self.keymap_data.action_for(
                                    self.interaction_mode, &key.code, key.modifiers,
                                ) {
                                    match dispatch::route(action) {
                                        dispatch::Handled::SwitchView => {
                                            let next = match self.state.active_view() {
                                                crate::app::state::ActiveView::Cockpit => crate::app::state::ActiveView::ProveTrack,
                                                crate::app::state::ActiveView::ProveTrack => crate::app::state::ActiveView::Cockpit,
                                            };
                                            writers::set_active_view(&mut self.state, next);
                                            /* M1.1：切到 cockpit 且**没挂轮询** ⇒ 按需取一次。
                                             * 挂了轮询（回退通道）则不重复取，避免两份来源。 */
                                            if matches!(next, crate::app::state::ActiveView::Cockpit)
                                                && self.cockpit_rx.is_none()
                                                && self.cockpit_client.is_some()
                                            {
                                                let _ = self.fetch_cockpit_once().await;
                                            }
                                            handled = true;
                                        }
                                        dispatch::Handled::CycleMode => {
                                            let next = dispatch::next_mode(self.interaction_mode);
                                            self.interaction_mode = next;
                                            /* 写入**只在调用方显式注入时发生**（形状与 `intent/applied` 同一套：
                                             * path / period / time 全部由外部给）。`seq` 按流内 max+1 分配；
                                             * `period#seq` 因此不再与假键（`run-ui` / epoch）撞车。 */
                                            if let Some((path, period, time)) = self.mode_sink.clone() {
                                                let seq = cellrix_protocol::mode_event::next_mode_seq(&path);
                                                let _ = cellrix_protocol::mode_event::append_mode_event(
                                                    &path, &period, seq, &time, next,
                                                );
                                            }
                                            handled = true;
                                        }
                                        dispatch::Handled::Passthrough => {}
                                        dispatch::Handled::SelectFrame => {
                                            // 结果只作视图输出：写既有 last_response，
                                            // 不写 intent/applied 或 interaction/mode、不落盘。
                                            let fid = self
                                                .state
                                                .focus_manager()
                                                .current_focus()
                                                .map(|s| s.to_string());
                                            if let Some(fid) = fid {
                                                if let Some((id, text)) =
                                                    self.renderer.select_frame_for_focus(&fid)
                                                {
                                                    writers::set_last_response(
                                                        &mut self.state,
                                                        Some(format!("[frame:{id}] {text}")),
                                                    );
                                                }
                                            }
                                            handled = true;
                                        }
                                    }
                                }
                                /* 2026-12-04 件丑·格 A：`handled` 的键只有 Ctrl+E 切视图与
                                 * Tab 切模式（`dispatch::route` 的两个非 Passthrough 分支），
                                 * 它们**改了可见状态**；过去这里 `continue` 会跳过本轮的
                                 * `draw` —— 若下一秒事件流关闭，那一帧就永远不画（真实缺口，非风格问题）。
                                 * Enter 是 `execute_focused` ⇒ `dispatch.rs:24` 的 Passthrough，
                                 * 从来不置 `handled`、从来不 `continue`，仍走 `handle_key` 派发；
                                 * 件丁 17cfda0 的 Enter 真链路不受本次改动影响。
                                 * 现在不再 `continue`：只跳过"兜底处理"，落到本轮的画与判据。 */
                                if !handled && key.code == crossterm::event::KeyCode::Enter
                                    && key.modifiers == crossterm::event::KeyModifiers::NONE
                                    && self.state.input_action().is_some()
                                {
                                    if pending_action.is_some() {
                                        handled = true; // one action at a time; do not send concurrently
                                    } else if self.transport.supports_pending_action() {
                                        while self.transport.try_take_action_response().is_some() {} // drop stale response from a timed-out action
                                        match InputHandler::begin_input_send(&mut self.state, &mut self.transport).await {
                                            Ok(Some(aid)) => { self.request_in_flight = true; action_started = Some(Instant::now()); last_action_secs = 0; pending_action = Some(aid); self.invalidate_session_turns(); }
                                            Ok(None) => {}
                                            Err(e) => return Err(e),
                                        }
                                        handled = true;
                                    }
                                }
                                if !handled {
                                    /* 可能阻塞（等回答）：期间不判心跳；返回后**刷新心跳时刻**，
                                     * 因为"刚收到响应"本身就是对端活着的证据。 */
                                    self.request_in_flight = true;
                                    let result = InputHandler::handle_key(
                                        &mut self.state,
                                        &mut self.transport,
                                        &self.req_map,
                                        &self.key_map,
                                        key.code,
                                        key.modifiers
                                    ).await;
                                    self.request_in_flight = false;
                                    self.state.set_last_heartbeat_now();
                                    /* **一次请求结束 ⇒ 必画一帧**（2026-12-11 实测："答案要等下一问才出现"）：
                                     * 回复可能与流式文本**完全相同** ⇒ 视图身份不变 ⇒ 重绘门认为"没变化"
                                     * ⇒ 屏上一直空白，直到下一次按键触发绘制。 */
                                    reliability_dirty = true;
                                    /* **权威回复到达即关闭本轮**（2026-12-11 实测：缓冲区内正文出现两份）。
                                     * 只靠 `TextMessageEnd` 不够——事件通道与响应通道**顺序不保证**，
                                     * 响应先到时，后到的 delta 会追加到已定稿的内容后面。
                                     * 这里按**可见读数**判定（状态行已出现回复/失败标记），不新增字段。 */
                                    if self
                                        .state
                                        .last_response()
                                        .map(|r| r.starts_with("[chat:reply]") || r.starts_with('✗'))
                                        .unwrap_or(false)
                                    {
                                        self.lifecycles.close_all();
                                    }
                                    if let Some(err) = result? {
                                        return Err(err);
                                    }
                                }
                            }
                        }
                        Some(crossterm::event::Event::Mouse(mouse)) => {
                            /* **点击会话行即选中**（2026-12-11）：列表类节点必须能点，
                             * 只给键盘快捷键等于逼用户记键位。 */
                            if mouse.kind == crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left) {
                                if let Some(id) = self.renderer.hit_test(mouse.column, mouse.row) {
                                    if id == "sessions" {
                                        if let Some(i0) = self.renderer.row_index_in_node("sessions", mouse.row) {
                                            let i = i0 + self.renderer.sessions_scroll;
                                            let n = self.session_count();
                                            if n > 0 && i < n {
                                                self.session_sel = Some(i);
                                                self.focus_domain = FocusDomain::Sidebar;
                                                /* **双击 = 直接继续**（2026-12-11）。 */
                                                let dbl = self.last_click.map(|(t, c, r)| {
                                                    t.elapsed() < std::time::Duration::from_millis(400)
                                                        && c == mouse.column && r == mouse.row
                                                }).unwrap_or(false);
                                                if dbl { self.activate_session_row(i).await; }
                                                self.last_click = Some((std::time::Instant::now(), mouse.column, mouse.row));
                                            }
                                        }
                                    }
                                }
                            }
                            if matches!(mouse.kind, crossterm::event::MouseEventKind::ScrollUp | crossterm::event::MouseEventKind::ScrollDown) {
                                let mut consumed = false;
                                if let Some(r) = self.renderer.sessions_rect() {
                                    if mouse.column >= r.x && mouse.column < r.x + r.width && mouse.row >= r.y && mouse.row < r.y + r.height {
                                        let n = self.session_count();
                                        if n > 0 { let cur = self.session_sel.unwrap_or(0); let next = if matches!(mouse.kind, crossterm::event::MouseEventKind::ScrollDown) { if self.session_sel.is_none() { 0 } else { (cur + 1).min(n - 1) } } else { cur.saturating_sub(1) }; self.session_sel = Some(next); self.focus_domain = FocusDomain::Sidebar; }
                                        consumed = true;
                                    }
                                }
                                if !consumed && self.renderer.hit_test(mouse.column, mouse.row).as_deref() == Some("history") {
                                    if matches!(mouse.kind, crossterm::event::MouseEventKind::ScrollUp) { self.chat_scroll = self.chat_scroll + 1; } else { self.chat_scroll = self.chat_scroll.saturating_sub(1); }
                                }
                            }
                            input_dirty = input_event_needs_draw(&crossterm::event::Event::Mouse(mouse));
                            if self.state.mouse_capture() {
                                InputHandler::handle_mouse(&mut self.state, &mut self.renderer, mouse).await;
                            }
                        }
                        Some(crossterm::event::Event::Resize(_, _)) => {
                            /* 以前落进 `_ => {}` 被吞：尺寸只在 draw 里取 ⇒ 必须置位 */
                            input_dirty = input_event_needs_draw(&crossterm::event::Event::Resize(0, 0));
                        }
                        _ => {}
                    }
                }
                _ = tokio::time::sleep(std::time::Duration::from_millis(50)), if pending_action.is_some() => {
                    let secs = action_started.map(|t| t.elapsed().as_secs()).unwrap_or(0);
                    if secs != last_action_secs { last_action_secs = secs; reliability_dirty = true; }
                }
            }

            if self.activity_rx.has_changed().unwrap_or(false) {
                let _ = self.activity_rx.borrow_and_update();
                reliability_dirty = true;
            }
            // 组件健康：只留最新一批（灯是"现在"，不是历史）
            while let Ok(checks) = self.health_rx.try_recv() {
                self.health_checks = checks;
            }

            // Candidate G: drain the latest cockpit projection before drawing.
            if let Some(rx) = &mut self.cockpit_rx {
                while let Ok(snap) = rx.try_recv() {
                    // 格 B：值去重 —— 投影值 PartialEq 未变就不置 dirty（不是 rx 非空即画）。
                    let changed = projection_changed(self.state.cockpit(), &snap);
                    if changed {
                        self.state.set_cockpit(snap);
                        cockpit_dirty = true; // cockpit 不在 rows() 里 ⇒ hash 看不见它
                    }
                    drain_count += 1;
                }
            }

            // ProveTrack: drain the latest audit projection before drawing.
            if let Some(rx) = &mut self.prove_track_rx {
                while let Ok(query) = rx.try_recv() {
                    // query 是 ProveTrackQuery、state 里是 ProveTrackViewState ⇒
                    // 不能直接 !=；比投影三字段（引用比较，不 move query）。
                    let changed = &self.state.prove_track().entries != &query.entries
                        || &self.state.prove_track().queried_by != &query.queried_by
                        || self.state.prove_track().error.is_some()
                        || self.state.prove_track().loading;
                    if changed {
                        self.state.set_prove_track(query);
                        cockpit_dirty = true;
                    }
                    drain_count += 1;
                }
            }

            /* 按需渲染：**以视图身份（grid hash）为唯一内容判据**，不看 `epoch_time`
             * 裸值（那会制造假变化）。首帧必画；输入与可靠性事件强制全画。 */
            self.apply_session_expansion(); // local view rows only: root rows + one expanded root's fetched turns
            let (w, h) = terminal.size().map(|r| (r.width as usize, r.height as usize)).unwrap_or((80, 24));
            let current_identity = self
                .state
                .snapshot()
                .map(|s| {
                    let chat = crate::presentation::conversation_from_projection(Some(s));
                    view_identity_full(s, w, h, &chat, self.thinking_chunks)
                })
                .unwrap_or(0);
            /* 分类（v3 补丁·修正 1）：`grid_hash` **只用于过滤重复的 Snapshot**；
             * 输入 / cockpit / prove_track / 可靠性事件各自置位 —— 它们改的状态
             * （input_buffer、chat_history、active_view、is_zen_mode、mouse_capture、
             * cockpit、prove_track、error）**都不在 rows() 里**，hash 看不见。 */
            /* error 双沿（件辛补丁·硬更正 1）：`Snapshot` 每帧把 error 清成 None，
             * 两个方向都要能被看见；用循环局部 `last_error` 派生（不进 AppState）。 */
            let error_now = self.state.error().map(str::to_string);
            let error_dirty = error_now != last_error;
            #[cfg(test)]
            let force_draw = self.force_draw_every_round;
            #[cfg(not(test))]
            let force_draw = false;
            if !force_draw
                && !should_redraw_gate(
                    last_identity,
                    current_identity,
                    cockpit_dirty,
                    error_dirty,
                    reliability_dirty,
                    input_dirty,
                )
            {
                continue;
            }
            last_identity = Some(current_identity);
            input_dirty = false;
            cockpit_dirty = false;
            reliability_dirty = false;
            last_error = error_now;
            draw_count += 1;
            /* **绘制点仪表**（2026-12-10）：回答"画的时候它读到几"。
             * 与 `[tui-think]`（叠加点）配一对：读到 == 54 而屏上 1 ⇒ 帧没出；
             * 读到 == 1 ⇒ 根本没再进绘制段。 */
            if std::env::var("CELLRIX_DRAW_TRACE").is_ok() {
                eprintln!("[draw] think={} draw_count={}", self.thinking_chunks, draw_count);
            }
            /* **按需折叠**：思考静默 2 秒 ⇒ 过程带收起（不靠"轮结束"事件，
             * 因为那要跨层传状态；静默本身就是"这轮说完了"的可靠读数）。 */
            if crate::presentation::policy_for(self.view_mode).fold_completed_turns
                && !self.renderer.process_collapsed
                && self.last_think_at.elapsed() > std::time::Duration::from_secs(2)
            {
                self.renderer.process_collapsed = true;
            }
            terminal.draw(|f| {
                let size = f.size();
                
                // The whole screen belongs to the semantic tree (nodes in
                // their layout slots) plus the bottom status bar. The chat
                // input is NOT a sidecar: it is the needs_input action
                // button rendered by the input-box widget inside its own
                // grid slot (see renderer.rs / widgets/input_box.rs).
                let chunks = ratatui::layout::Layout::default()
                    .direction(ratatui::layout::Direction::Vertical)
                    .constraints([
                        ratatui::layout::Constraint::Min(0),
                        /* 状态栏行数**可配**（默认 2）：第 2 行专门用于"放不下的读数"（降级而非截断）。 */
                        ratatui::layout::Constraint::Length(
                            self.limits.status_rows,
                        ),
                    ].as_ref())
                    .split(size);

                let main_area = chunks[0];
                let status_area = chunks[1];

                // ProveTrack view: the audit imprint panel owns the whole main
                // area (its own grid by proportion); the snapshot-driven
                // renderer is bypassed entirely.
                /* **本帧"故意隐藏的区"只在这里算一次**（2026-12-11）：
                 * ① `frame_hidden` = 断点隐藏 + 人按 Ctrl+B 收起的 sidebar ⇒ 交给 `adapt_manifest`
                 *    **和**「落空归因」共用（两处各算一份，就会出现"布局去掉了、读数还在按没去掉解释"）；
                 * ② `bp_hidden` = 只为**断点**隐藏的区 ⇒ 状态栏 `[zones:…]` 只报这一类
                 *    （人按掉的由 `[sidebar:hidden ^B]` 说，不重复登记）。 */
                let bp = crate::presentation::breakpoint(main_area.width, main_area.height);
                let bp_hidden: Vec<&str> =
                    crate::presentation::effective_hidden(bp, self.force_all_zones).to_vec();
                let mut frame_hidden: Vec<&str> = bp_hidden.clone();
                if !self.sidebar_visible && !frame_hidden.contains(&"sidebar") {
                    frame_hidden.push("sidebar");
                }

                if self.state.active_view() == ActiveView::ProveTrack {
                    #[cfg(test)]
                    {
                        self.prove_track_calls += 1;
                    }
                    // The audit imprint panel owns the whole main area (its
                    // own grid by proportion); the snapshot-driven renderer
                    // is bypassed. Status bar + chat box still render below.
                    crate::widgets::prove_track::render_prove_track(crate::presentation::prove_track_from_projection(self.state.snapshot()), self.prove_track_rx.is_some(), main_area, f.buffer_mut());
                } else if let Some(snap) = &self.state.snapshot() {
                    /* 每帧一次差分：只为回答"变了没有"。**不触发额外渲染**，
                     * 差值只进状态栏（0/0 ⇒ 不出现）。 */
                    let ids: Vec<String> =
                        snap.semantic_tree().iter().map(|n| n.id().to_string()).collect();
                    self.frame_diff = node_diff(&self.last_node_ids, &ids);
                    self.last_node_ids = ids;
                    let zen_node_id = if self.state.is_zen_mode() {
                        self.state.focus_manager().current_focus()
                    } else {
                        None
                    };

                    /* ── **封后门**（2026-12-13）─────────────────────────────────────────
                     * 同构要求 = TUI 与 WebUI 只读同一份 `SemanticSnapshot`。对话正文现在已在投影里
                     * （`conversation`，2026-12-16）；最后答复 / 模型推理仍**不在投影里**，
                     * 而它们都是**记忆内容**（身体/界面不得替大脑保管）。
                     * 所以绘制路径**不再直读** `state.chat_history()` / `last_response()` / `thinking_tail`：
                     * 投影没有 ⇒ 画一行具名标记，三态可分：
                     *   投影有内容     ⇒ 画内容
                     *   本地有、投影无 ⇒ `[chat:unprojected]`（"有对话，但它不在投影里"）
                     *   本地无、投影无 ⇒ 什么都不画（空对话不该有噪声）
                     * **渲染形状保留**：面板布局、折叠样式、输入框都不动，只换数据来源。 */
                    let marks = self.unprojected_marks();
                    let projected_history =
                        crate::presentation::conversation_from_projection(self.state.snapshot());
                    let chat_scroll_max = std::cell::Cell::new(0usize);
                    let chat_state = crate::widgets::ChatUiState {
                        unprojected: &marks,
                        thinking: crate::presentation::thinking_from_projection(self.state.snapshot()),
                        thinking_expanded: self.think_expanded,
                        thinking_scroll: self.think_scroll,
                        thinking_max_rows: self.limits.process_max_rows,
                        think_summary_chars: self.limits.think_summary_chars,
                        input_only: false,
                        fold_completed_turns: crate::presentation::policy_for(self.view_mode)
                            .fold_completed_turns,
                        /* 数据来源是投影；后门数据不再进画面。 */
                        history: &projected_history,
                        buffer: &self.state.input_buffer(),
                        last_response: crate::presentation::last_response_from_projection(self.state.snapshot()),
                        input_active: self.state.chat_focused(),
                        scroll: self.chat_scroll,
                        scroll_max: Some(&chat_scroll_max),
                    };
                    /* **断点适配**（2026-12-10 · 附录 Q）：同一份 grid，按当前宽高**去掉该档不出现的行**。
                     * 不写第二套布局；被去掉的 zone 由状态栏报数（隐藏可数）。 */
                    self.renderer.session_sel = self.session_sel;
                    let hidden: &[&str] = &frame_hidden;
                    let manifest = crate::presentation::adapt_manifest(&self.manifest, hidden);
                    self.current_width = main_area.width;
                    self.current_height = main_area.height;
                    #[cfg(test)]
                    {
                        self.render_calls += 1; // 强度分项：每调用一次 render 计一次
                    }
                    match self.renderer.render(
                        f, snap, Some(&manifest), (main_area.width, main_area.height), &self.state.focus_manager(),
                        self.state.active_slot_nodes().clone(), zen_node_id.as_deref(),
                        self.state.cockpit(),
                        self.state.mouse_capture(),
                        Some(&chat_state),
                    ) {
                        Ok(layout_output) => {
                            /* **样式导出（真终端判据用）**（2026-12-11）：旧 dump 只导出
                             * input_box 区域、且只取符号 ⇒ 读不到侧栏选中行、看不出 `bg`。
                             * 本帧画完后按会话节点矩形导出每行背景与 `▶` 状态。 */
                            if std::env::var("CELLRIX_DUMP_STYLES").is_ok() {
                                match self.renderer.sessions_rect() {
                                    None => eprintln!(
                                        "[styles] 无会话节点矩形 sel={:?}",
                                        self.session_sel
                                    ),
                                    Some(r) => {
                                        let buf = f.buffer_mut();
                                        let bw = buf.area.width as usize;
                                        for y in r.y..r.y + r.height {
                                            let cells: Vec<String> = (r.x..r.x + r.width)
                                                .map(|x| format!("{:?}", buf.content()[(y as usize) * bw + x as usize].bg))
                                                .collect();
                                            let uniq: std::collections::BTreeSet<&String> = cells.iter().collect();
                                            let arrow = (r.x..r.x + r.width).any(|x| buf.content()[(y as usize) * bw + x as usize].symbol() == "▶");
                                            let text: String = (r.x..r.x + r.width)
                                                .map(|x| buf.content()[(y as usize) * bw + x as usize].symbol().to_string())
                                                .collect();
                                            eprintln!(
                                                /* **口径**：`distinct_bg=1` 表示**整行同色**（=已填充）；
                                                 * `>1` 表示该行有边框/正文两种背景（=未填充）。 */
                                                "[styles] sel={:?} rect=({},{},{},{}) y={y} bg_kinds={} uniform={} arrow={arrow} text={:?}",
                                                self.session_sel, r.x, r.y, r.width, r.height, uniq.len(),
                                                uniq.len() == 1,
                                                text.trim()
                                            );
                                        }
                                    }
                                }
                            }
                            /* **布局对账口**（2026-12-10）：`CELLRIX_DEBUG_LAYOUT=1` 时把三样同时打出来
                             * —— 实际收到的槽位、实际分配的几何、被条件挡下的节点。
                             * 有它才能回答"声明了却没上屏"到底断在哪一层（槽位？几何？渲染？）。 */
                            if std::env::var("CELLRIX_DEBUG_LAYOUT").is_ok() {
                                let rects: Vec<String> = layout_output
                                    .node_rects
                                    .iter()
                                    .map(|(id, r)| format!("{id}@{},{} {}x{}", r.x, r.y, r.width, r.height))
                                    .collect();
                                eprintln!(
                                    "[layout] slots={:?} rects={:?} hidden={:?} unbound={:?}",
                                    layout_output.slot_rects.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>(),
                                    rects, layout_output.hidden_nodes, layout_output.unbound_nodes
                                );
                            }
                            if self.state.slot_nodes().is_empty() {
                                crate::app::writers::set_slot_nodes(&mut self.state, layout_output.slot_nodes.clone());
                            }
                            for (slot_id, nodes) in &layout_output.slot_nodes {
                                if let Some(current_active) = self.state.active_slot_nodes().get(slot_id) {
                                    if nodes.contains(current_active) {
                                        continue;
                                    }
                                }
                                if let Some(default_active) = layout_output.active_node_per_slot.get(slot_id) {
                                    crate::app::writers::insert_active_slot_node(&mut self.state, slot_id.clone(), default_active.clone());
                                }
                            }
                        },
                        Err(e) => crate::app::writers::set_error(&mut self.state, Some(format!("Layout render error: {}", e))),
                    }
                    self.chat_scroll = self.chat_scroll.min(chat_scroll_max.get());
                } else if let Some(err) = crate::presentation::error_from_projection(self.state.snapshot()) {
                    let block = ratatui::widgets::Block::default()
                        .borders(ratatui::widgets::Borders::ALL)
                        .title("Error");
                    let para = ratatui::widgets::Paragraph::new(err).block(block);
                    f.render_widget(para, main_area);
                }

                // Render Somatic Monasticism Status Bar (Monastic Indigo + Slate Gray)
                /* 三盏灯（2026-12-06）：把**已有读数**变成一眼可见 —— 不再"看起来正常"。
                 * anaphase：有投影=绿；配了但还没数据=黄；出错=红。
                 * tuck：有审计条目=蓝（签名/凭据链在位）；配了没数据=黄；错误=红。
                 * mind：本轮记忆摘要含 nodes ⇒ 绿；明确 unreachable ⇒ 红；否则灰（没配）。 */
                let status_bp_note = Self::zones_note(&bp_hidden);
                let sidebar_note = sidebar_hidden_marker(self.sidebar_visible);
                let mut status_spans = vec![ratatui::text::Span::raw(" ")];
                if self.request_in_flight {
                    let activity = self.activity_rx.borrow().clone();
                    let secs = action_started.map(|t| t.elapsed().as_secs()).unwrap_or(0);
                    let label = if activity.is_empty() { format!("[working {secs}s] ") } else { format!("[working {secs}s · {activity}] ") };
                    status_spans.push(ratatui::text::Span::styled(label, ratatui::style::Style::default().fg(ratatui::style::Color::Rgb(198, 160, 246))));
                }
                /* **未投影标记进状态栏**（2026-12-13 封后门）：这是"事实不在投影里"的**唯一**可见处，
                 * 因此属**必活**类（`is_must_keep`）：窄屏也不许把它挤掉。 */
                for mark in self.unprojected_marks() {
                    status_spans.push(ratatui::text::Span::styled(
                        format!("{mark} "),
                        ratatui::style::Style::default().fg(ratatui::style::Color::Rgb(224, 108, 117)),
                    ));
                }
                {
                    use crate::widgets::lights::Lamp;
                    let anaphase = match (self.anaphase_configured, self.state.cockpit(), crate::presentation::error_from_projection(self.state.snapshot())) {
                        (false, _, _) => Lamp::Off,
                        (true, Some(_), _) => Lamp::Ok,
                        (true, None, Some(_)) => Lamp::Fail,
                        (true, None, None) => Lamp::Connecting,
                    };
                    let tuck = match (self.tuck_configured, self.state.prove_track().error.as_deref(), self.state.prove_track().entries.len()) {
                        (false, _, _) => Lamp::Off,
                        (true, Some(_), _) => Lamp::Fail,
                        (true, None, 0) => Lamp::Connecting,
                        (true, None, _) => Lamp::Secure,
                    };
                    /* mind 的灯：优先用 anaphase `/v1/health` 报的 mind 状态（2026-12-06 修：
                     * 之前硬编码灰 ⇒ "服务在跑、灯不亮"，与"没配置"读数相同）。
                     * 只有 health 没报 mind 时才退回灰。 */
                    let mind = self
                        .health_checks
                        .iter()
                        .find(|(n, _)| n == "mind")
                        .map(|(_, ok)| if *ok { Lamp::Ok } else { Lamp::Fail })
                        .unwrap_or(Lamp::Off);
                    let mut lamps: Vec<(String, Lamp)> = vec![
                        ("anaphase".into(), anaphase),
                        ("tuck".into(), tuck),
                        ("mind".into(), mind),
                    ];
                    /* 其它组件（tentacle / flowmodus / mcp / glove…）**按需显示**：
                     * 只有 anaphase 的健康检查报了名字才出现；**亮的在前，没报的在后**。 */
                    /* 只挑"值得一提"的组件：其余检查（trace/ledger/judge…）是内部细节，
                     * 全铺到状态栏会把真正要看的灯挤掉（实测过一次，9 盏挤成一排）。 */
                    const WANT: [&str; 4] = ["tentacle", "flowmodus", "mcp", "glove"];
                    for (name, ok) in &self.health_checks {
                        let n = name.to_lowercase();
                        let wanted = WANT.iter().any(|w| n.contains(w)) && n != "mind";
                        if !wanted || lamps.iter().any(|(l, _)| *l == n) {
                            continue;
                        }
                        lamps.push((n.clone(), if *ok { Lamp::Ok } else { Lamp::Fail }));
                    }
                    lamps.sort_by_key(|(_, l)| match l {
                        Lamp::Fail => 0,
                        Lamp::Secure => 1,
                        Lamp::Ok => 2,
                        Lamp::Connecting => 3,
                        Lamp::Off => 4,
                    });
                    for (name, lamp) in lamps {
                        status_spans.push(ratatui::text::Span::styled(
                            lamp.label(&name),
                            ratatui::style::Style::default().fg(lamp.color()),
                        ));
                    }
                    /* 声明落空（绑定指向不存在的槽位）→ **状态栏**报数：
                 * 放 legend 会被截断（实测 100 列时只剩 `[layout:1 u`），这里才是标记的家。 */
                if let Some(m) = diff_marker(self.frame_diff.0, self.frame_diff.1) {
                    status_spans.push(ratatui::text::Span::styled(
                        m,
                        ratatui::style::Style::default().fg(ratatui::style::Color::Rgb(97, 175, 239)),
                    ));
                }
                if self.status_detail {
                    status_spans.push(ratatui::text::Span::styled(
                        format!(
                            "[detail: health={} sensors={} model=? retries=?] ",
                            self.health_checks.len(),
                            self.state.active_agents().len()
                        ),
                        ratatui::style::Style::default().fg(ratatui::style::Color::Rgb(200, 200, 120)),
                    ));
                }
                if self.session_count() > 0 {
                    status_spans.push(ratatui::text::Span::styled(
                        "[会话: 点击或 ↑↓/alt+j/k 选 · Enter 继续] ",
                        ratatui::style::Style::default().fg(ratatui::style::Color::Rgb(150, 150, 150)),
                    ));
                }
                if let Some(i) = self.session_sel {
                    status_spans.push(ratatui::text::Span::styled(
                        format!("[session:{}] ", i + 1),
                        ratatui::style::Style::default().fg(ratatui::style::Color::Rgb(140, 200, 255)),
                    ));
                }
                if let Some(n) = &status_bp_note {
                    status_spans.push(ratatui::text::Span::styled(
                        n.clone(),
                        ratatui::style::Style::default().fg(ratatui::style::Color::Rgb(229, 192, 123)),
                    ));
                }
                /* **人按掉的侧栏**也要说，且带键位（否则"不见了"与"怎么弄回来"都得靠记忆）。 */
                if let Some(n) = &sidebar_note {
                    status_spans.push(ratatui::text::Span::styled(
                        n.clone(),
                        ratatui::style::Style::default().fg(ratatui::style::Color::Rgb(229, 192, 123)),
                    ));
                }
                if self.thinking_chunks > 0 {
                    status_spans.push(ratatui::text::Span::styled(
                        /* **状态栏只放短标记**（2026-12-10 实测）：把思考正文并进来后，
                         * 80 列下 `[think:41 块] …` 被挤出可见区 ⇒ 判据立刻红。
                         * 内容需要**自己的区域**（下一步：过程面板），不能塞进这一行。 */
                        format!("[think:{}] ", self.thinking_chunks),
                        ratatui::style::Style::default().fg(ratatui::style::Color::Rgb(198, 160, 246)),
                    ));
                }
                let fixture = self
                    .state
                    .snapshot()
                    .and_then(|s| s.metrics().get("fixture").and_then(|v| v.as_bool()))
                    .unwrap_or(false);
                status_spans.push(ratatui::text::Span::styled(
                    source_marker(fixture),
                    ratatui::style::Style::default().fg(ratatui::style::Color::Rgb(150, 150, 150)),
                ));
                /* 先分区再画：正常隐藏 / 条件已死。两个标记不许说同一个节点。 */
                let dead = self
                    .state
                    .snapshot()
                    .map(dead_conditions)
                    .unwrap_or_default();
                let (alive_hidden, _dead_n) =
                    condition_partition(self.renderer.hidden_nodes(), &dead);
                if let Some(m) = hidden_marker(alive_hidden) {
                    status_spans.push(ratatui::text::Span::styled(
                        m,
                        ratatui::style::Style::default().fg(ratatui::style::Color::Rgb(229, 192, 123)),
                    ));
                }
                /* **故意隐藏的区**下辖的"落空"不算故障（Ctrl+B / 断点都会造成这种落空）。 */
                let intentional = self
                    .state
                    .snapshot()
                    .map(|snap| {
                        /* 归因用**本帧全量隐藏**（断点 + Ctrl+B）：与 `adapt_manifest` 同源。 */
                        unbound_caused_by_hidden_zones(
                            snap,
                            &frame_hidden,
                            self.renderer.unbound_nodes(),
                        )
                    })
                    .unwrap_or_default();
                let real_unbound = self
                    .renderer
                    .unbound_nodes()
                    .iter()
                    .filter(|id| !intentional.iter().any(|i| i == *id))
                    .count();
                if let Some(m) = unbound_marker(real_unbound) {
                    status_spans.push(ratatui::text::Span::styled(
                        m,
                        ratatui::style::Style::default().fg(ratatui::style::Color::Rgb(224, 108, 117)),
                    ));
                }
                /* **同构破口**：屏上能按、但没 id 或 agent 没声明过 ⇒ 按了没反应，必须说出来。 */
                if let Some(snap) = self.state.snapshot() {
                    let holes = action_hole_markers(
                        buttons_without_action(snap).len(),
                        undeclared_actions(snap, &self.manifest).len(),
                    );
                    for m in holes {
                        status_spans.push(ratatui::text::Span::styled(
                            m,
                            ratatui::style::Style::default().fg(ratatui::style::Color::Rgb(224, 108, 117)),
                        ));
                    }
                }
                /* **配置写坏了**：必须上屏，否则"改了没变"与"没这个开关"同形。 */
                if let Some(m) = cfg_note_marker(&self.cfg_notes) {
                    status_spans.push(ratatui::text::Span::styled(
                        m,
                        ratatui::style::Style::default().fg(ratatui::style::Color::Rgb(224, 108, 117)),
                    ));
                }
                /* **条件已死**单独报（与"隐藏"分开：隐藏是正常，条件是写错了或上游改名了）。 */
                if let Some(m) = dead_condition_marker(&dead) {
                    status_spans.push(ratatui::text::Span::styled(
                        m,
                        ratatui::style::Style::default().fg(ratatui::style::Color::Rgb(224, 108, 117)),
                    ));
                }
                status_spans.push(ratatui::text::Span::raw("│"));
                }
                status_spans.push(ratatui::text::Span::raw(" SENSORS: "));
                for agent in self.state.active_agents() {
                    let is_current = self.state.current_agent() == Some(agent.as_str());
                    let style = if is_current {
                        ratatui::style::Style::default()
                            .fg(ratatui::style::Color::Black)
                            .bg(ratatui::style::Color::Rgb(91, 95, 199))
                    } else {
                        ratatui::style::Style::default()
                            .fg(ratatui::style::Color::Rgb(113, 113, 122))
                    };
                    status_spans.push(ratatui::text::Span::styled(format!(" [{}] ", agent), style));
                }
                /* 2026-12-04 M2.4：焦点框选了谁 —— 走**既有状态栏**（每帧都渲染的可见载体），
                 * 不新增状态、不新增面。此前 `[frame:…]` 只写进 `last_response`，
                 * 而那只在聊天输入区聚焦时才画（`input_box.rs:110-124`）⇒ 屏上看不见。 */
                if let Some(resp) = self.state.last_response() {
                    // 状态栏显示 `[` 标记或真实失败行（✗）。failure text cannot be hidden just because it is not a bracket.
                    if resp.starts_with('[') || resp.starts_with('✗') {
                        let head: String = resp.chars().take(28).collect();
                        status_spans.push(ratatui::text::Span::styled(
                            format!("  {head}"),
                            ratatui::style::Style::default()
                                .fg(ratatui::style::Color::Rgb(142, 240, 168)),
                        ));
                    }
                }
                if std::env::var("CELLRIX_STATUS_TRACE").is_ok() {
                    /* **组装点仪表**（2026-12-10）：绘制读到了 40，屏上却是 1。
                     * 打印这一行的**完整文本**，一分到底：含 `[think:40]` ⇒ 问题在帧写出；
                     * 不含 ⇒ 问题在组装/裁切。 */
                    let line: String = status_spans.iter().map(|s| s.content.to_string()).collect();
                    let has = line.contains(&format!("[think:{}]", self.thinking_chunks));
                    eprintln!("[status] think={} has_marker={} len={} tail_chars={}", self.thinking_chunks, has, line.chars().count(), self.thinking_tail.chars().count());
                }
                /* **降级而不是截断**（2026-12-10）：放不下的读数移到第二行。
                 * 宽度按**显示宽度**算（等宽前缀 + CJK 都占）——用 char 数会低估。 */
                let widths: Vec<u16> = status_spans
                    .iter()
                    .map(|s| unicode_width::UnicodeWidthStr::width(s.content.as_ref()) as u16)
                    .collect();
                /* **只放整条，放不下的具名丢弃**（2026-12-11）：
                 * 旧做法只处理"第 1 行放不下 ⇒ 挪到第 2 行"，第 2 行再放不下就由 `Paragraph` 硬裁
                 * ⇒ 终端上是半个 token（实测 30 列：`[nodes:+2 -0] [zones:sidebar,t`）。 */
                let rows = status_area.height.max(1) as usize;
                /* **按优先级装**（2026-12-11）：装不下时保住"链身份 / 故障类 / 人确认回执"三类，
                 * 其余整条丢弃并具名 `[+N]`。顺序优先，不重排；任何一行都不切半条。 */
                let texts: Vec<String> =
                    status_spans.iter().map(|s| s.content.to_string()).collect();
                let text_refs: Vec<&str> = texts.iter().map(|t| t.as_str()).collect();
                let (kept_rows, dropped, lost_must) =
                    crate::presentation::pack_status(&widths, &text_refs, status_area.width, rows);
                let mut status_lines: Vec<ratatui::text::Line> = Vec::new();
                for (r, idxs) in kept_rows.iter().enumerate() {
                    let mut spans: Vec<ratatui::text::Span> =
                        idxs.iter().map(|&i| status_spans[i].clone()).collect();
                    if dropped > 0 && r + 1 == kept_rows.len() {
                        /* **丢的是哪一类必活**也要说出来（否则"有故障没显示"藏进一个数字）。 */
                        let label = if lost_must.is_empty() {
                            format!("[+{dropped}] ")
                        } else {
                            /* **标签自己也不许被截半**（2026-12-13 实测）：必活类变多后，
                             * `lost:` 后面的名单会把这一行撑爆 ⇒ 出现 `[+11 lost:confirm,l`。
                             * 只列前 2 个，其余折成 `+K`（总数仍在 `[+N]` 里）。 */
                            let shown: Vec<&str> = lost_must.iter().take(2).copied().collect();
                            let rest = lost_must.len().saturating_sub(shown.len());
                            if rest > 0 {
                                format!("[+{dropped} lost:{},+{rest}] ", shown.join(","))
                            } else {
                                format!("[+{dropped} lost:{}] ", shown.join(","))
                            }
                        };
                        spans.push(ratatui::text::Span::styled(
                            label,
                            ratatui::style::Style::default()
                                .fg(ratatui::style::Color::Rgb(224, 108, 117)),
                        ));
                    }
                    status_lines.push(ratatui::text::Line::from(spans));
                }
                let status_para = ratatui::widgets::Paragraph::new(status_lines);
                f.render_widget(status_para, status_area);
                if std::env::var("CELLRIX_STATUS_TRACE").is_ok() {
                    /* **缓冲区末尾读数**（2026-12-10）：组装文本里有 `[think:N]`，屏上没有。
                     * 这里在渲染后**直接读回 buffer**，区分"被覆盖"与"帧没发出去"。 */
                    let mut got = String::new();
                    let content = f.buffer_mut().content().to_vec();
                    let w = f.size().width as usize;
                    for x in status_area.x..(status_area.x + status_area.width) {
                        let i = (status_area.y as usize) * w + x as usize;
                        if let Some(c) = content.get(i) { got.push_str(c.symbol()); }
                    }
                    let want = format!("[think:{}]", self.thinking_chunks);
                    eprintln!(
                        "[buffer] area={}x{}@({},{}) think_in_buffer={}",
                        status_area.width, status_area.height, status_area.x, status_area.y,
                        got.contains(&want)
                    );
                }

            })?;
        }
        
        let _ = (draw_count, drain_count, self.fetch_call_count);
        // 完美修复：在 loop 外侧补全 Ok(()) 彻底根治 E0308 类型不匹配！
        #[allow(unreachable_code)]
        Ok(())
    }
}

#[cfg(test)]
#[path = "app/render_on_demand_tests.rs"]
mod render_on_demand_tests;

/// 格 B：投影值没变 ⇒ 不置 dirty。判据是「值」，不是「rx 非空」。
/// 泛型 + `PartialEq` ⇒ in-crate 可直接给反样本，不依赖真实主循环。
pub(crate) fn projection_changed<T: PartialEq>(prev: Option<&T>, next: &T) -> bool {
    prev != Some(next)
}

#[cfg(test)]
mod load_axis_tests {
    use super::projection_changed;

    #[test]
    fn a_new_projection_is_a_change_but_an_equal_one_is_not() {
        assert!(projection_changed(None, &7), "首值必须算变化");
        assert!(!projection_changed(Some(&7), &7), "同值重发不得置 dirty");
        assert!(projection_changed(Some(&7), &8), "值变了必须置 dirty");
    }

    /// 反样本：把判据改成「非空即 dirty」（旧行为）⇒ 同值重发那条必须 FAILED。
    #[test]
    fn the_old_always_dirty_behaviour_would_be_wrong() {
        fn always_dirty<T>(_prev: Option<&T>, _next: &T) -> bool { true }
        assert!(!projection_changed(Some(&7), &7), "正本：同值不画");
        assert!(always_dirty(Some(&7), &7), "旧行为：同值也画 ⇒ 与正本相反（红样本）");
    }
}

#[cfg(test)]
impl App {
    pub fn renderer_for_test(&self) -> &Renderer { &self.renderer }
    pub fn state_ref_for_test(&self) -> &crate::app::state::AppState { &self.state }
    pub fn state_mut_for_test(&mut self) -> &mut crate::app::state::AppState { &mut self.state }
}

/// 对话记录是**画出去的**内容 ⇒ 必须参与视图身份：
/// 只改对话（没有任何键/鼠标事件）也必须被判为「有变化 ⇒ 该画」。
#[test]
fn a_chat_only_change_is_a_view_change() {
    use crate::app::state::{ChatEntry, ChatWho};
    let snap = cellrix_protocol::SemanticSnapshot::new(1, "ok".into());
    let entry = |text: &str| ChatEntry::new(ChatWho::Helix, "12:00", text);

    let none = view_identity_with_chat(&snap, 80, 24, &[]);
    let one = view_identity_with_chat(&snap, 80, 24, &[entry("hello")]);
    let two = view_identity_with_chat(&snap, 80, 24, &[entry("hello"), entry("again")]);
    let same = view_identity_with_chat(&snap, 80, 24, &[entry("hello")]);

    assert_ne!(none, one, "追加一条对话必须改变视图身份（否则这一帧永远不画）");
    assert_ne!(one, two, "再追加一条也要变");
    assert_eq!(one, same, "同样内容必须同身份（不得制造假变化）");

    // 身份的用途就是这条判据：只靠它也必须画
    assert!(
        should_redraw_gate(Some(one), two, false, false, false, false),
        "对话变了而没有任何输入事件时，判据仍必须要求重画"
    );
}
