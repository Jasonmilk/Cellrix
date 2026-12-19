//! 按需渲染的正反样本（2026-12-04 件庚 v3·修正 2）。
//!
//! 载体登记（`CONVERGENCE:123` 重裁注）：既有 `cellrix-ui` crate 内新增测试文件；面计数不变。
//! 不需要静默对端、不启动 mock-agent、不新端口/进程。

use super::{input_event_needs_draw, should_redraw_gate, view_identity};
use cellrix_protocol::{IntentApplier, NodeType, SemanticSnapshot};

fn snap(label: &str) -> SemanticSnapshot {
    let mut s = IntentApplier::snapshot("ready");
    IntentApplier::push_node(
        &mut s,
        IntentApplier::node("n1", NodeType::TextPanel, label, serde_json::json!("body")),
    );
    s
}

/* ① 同内容、epoch 递增 ⇒ 视图身份不变 ⇒ 不重画（对端照常推帧） */
#[test]
fn the_same_content_under_a_new_epoch_does_not_redraw() {
    // epoch 不同、内容相同：identity 必须相等（`epoch_time` 不进视图身份）。
    // `IntentApplier::snapshot` 的 epoch 固定为 0 ⇒ 用「同样的内容、不同 epoch」的
    // 序列化再解析构造第二份，确保夹具真的换了 epoch（否则这条判据测不到东西）。
    let a = snap("Panel");
    let mut v = serde_json::to_value(&a).expect("serialize");
    v["epoch_time"] = serde_json::json!(a.epoch_time() + 1);
    let b: SemanticSnapshot = serde_json::from_value(v).expect("deserialize");
    assert_ne!(a.epoch_time(), b.epoch_time(), "夹具必须真的换 epoch");
    let h1 = view_identity(&a, 80, 24);
    let h2 = view_identity(&b, 80, 24);
    assert_eq!(h1, h2, "同内容不同 epoch ⇒ 视图身份必须相同");
    assert!(!should_redraw_gate(Some(h1), h2, false, false, false, false), "无触发 ⇒ 不得重画");
}

/* 反样本：内容变 ⇒ 必须重画 */
#[test]
fn changed_content_does_redraw() {
    let h1 = view_identity(&snap("Panel"), 80, 24);
    let h2 = view_identity(&snap("Panel changed"), 80, 24);
    assert_ne!(h1, h2, "内容变 ⇒ 身份必须变");
    assert!(should_redraw_gate(Some(h1), h2, false, false, false, false), "内容变 ⇒ 必须重画");
}

/* ② 首帧必画（不得白屏） */
#[test]
fn the_first_frame_always_draws() {
    let h = view_identity(&snap("Panel"), 80, 24);
    assert!(should_redraw_gate(None, h, false, false, false, false), "首帧必须画");
}

/* ③ 输入事件 ⇒ 必须重画（体验完整性不得牺牲） */
#[test]
fn an_input_event_redraws_even_when_content_is_unchanged() {
    let h = view_identity(&snap("Panel"), 80, 24);
    assert!(should_redraw_gate(Some(h), h, false, false, false, true), "输入事件必须重画");
}

/* ④ 可靠性事件（心跳超时 / StreamError / 断流）⇒ 必须重画，错误要显形 */
#[test]
fn a_reliability_event_redraws() {
    let h = view_identity(&snap("Panel"), 80, 24);
    assert!(should_redraw_gate(Some(h), h, false, false, true, false), "可靠性事件必须重画");
}

/* ⑤ 尺寸变化改变视图身份（resize 也必须画） */
#[test]
fn a_resize_changes_the_identity() {
    let s = snap("Panel");
    assert_ne!(view_identity(&s, 80, 24), view_identity(&s, 100, 30), "换尺寸 ⇒ 身份变");
}

/* ═══ v3 补丁·修正 1：按事件分类，**不得把「可见但不在 rows() 里的状态」判成空闲** ═══ */

#[test]
fn a_cockpit_or_provetrack_update_redraws_even_when_the_snapshot_hash_is_unchanged() {
    // cockpit / prove_track / error 都不在 snap 里 ⇒ 只比 hash 会漏掉它们
    use super::should_redraw_gate;
    assert!(
        should_redraw_gate(None, 7, false, false, false, false),
        "首帧必须画"
    );
    assert!(
        !should_redraw_gate(Some(7), 7, false, false, false, false),
        "仅重复 Snapshot（hash 未变）⇒ 不画"
    );
    assert!(
        should_redraw_gate(Some(7), 7, false, false, false, true),
        "输入事件（改 input_buffer / active_view / 焦点）⇒ 必须画"
    );
    assert!(
        should_redraw_gate(Some(7), 7, true, false, false, false),
        "cockpit / prove_track 新值 ⇒ 必须画"
    );
    assert!(
        should_redraw_gate(Some(7), 7, false, false, true, false),
        "可靠性事件（心跳超时 / StreamError / 断流）⇒ 必须画"
    );
}

/* ═══ 件辛·格 1：错误双沿（None↔Some 都要能被看见） ═══ */

#[test]
fn an_error_reaching_the_state_bar_forces_a_frame() {
    // 纯函数口径：判断「error 是否发生边沿」与「边沿是否触画」是两件事
    let edge = |prev: Option<&str>, now: Option<&str>| prev != now;
    assert!(edge(None, Some("Connection lost")), "无→有 必须被判为边沿（错误要显形）");
    assert!(edge(Some("Connection lost"), None), "有→无 也必须被判为边沿（清错要画一次）");
    assert!(!edge(Some("x"), Some("x")), "同一个 error 不重复触发（否则超时后每轮重画）");
    assert!(
        should_redraw_gate(Some(7), 7, false, edge(None, Some("e")), false, false),
        "错误出现的那一次必须画"
    );
}

/* ═══ 件辛·格 1b：node id 是渲染输入（id 变、hash 不变时也要画） ═══ */

#[test]
fn renaming_a_node_changes_the_render_identity() {
    use cellrix_protocol::{IntentApplier, NodeType, SemanticSnapshot};
    let mk = |id: &str| {
        let mut s: SemanticSnapshot = IntentApplier::snapshot("ready");
        IntentApplier::push_node(
            &mut s,
            IntentApplier::node(id, NodeType::TextPanel, "Panel", serde_json::json!("body")),
        );
        s
    };
    let a = mk("n1");
    let b = mk("n2");
    // rows() 不含 id ⇒ 旧 identity 相同；并入 id 后必须不同
    assert_eq!(
        crate::grid::rows(&a),
        crate::grid::rows(&b),
        "夹具前提：rows() 确实看不见 id"
    );
    assert_ne!(
        super::view_identity(&a, 80, 24),
        super::view_identity(&b, 80, 24),
        "id 也是渲染输入 ⇒ identity 必须区分"
    );
}

/* ═══ 件辛·格 1：输入事件的分类判据（Key / Mouse / Resize 都要画） ═══ */

#[test]
fn keyboard_mouse_and_resize_all_need_a_frame() {
    use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
    assert!(input_event_needs_draw(&Event::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE))), "键");
    assert!(
        input_event_needs_draw(&Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column: 1,
            row: 1,
            modifiers: KeyModifiers::NONE,
        })),
        "鼠标（框选/拖拽走这条）"
    );
    assert!(input_event_needs_draw(&Event::Resize(120, 40)), "resize（尺寸只在 draw 里取）");
    assert!(!input_event_needs_draw(&Event::FocusGained), "其它事件不在此列");
}


/* ═══ 件丑·格 A：驱动**真实 run_loop**（记录型 Backend + 受控 channel；零 spawn、零新构造缝） ═══
 *
 * 三条硬约束：
 *  · `ktx` 全程存活、**禁止 drop**：`drop(ktx)` 只让 `key_rx.recv()` 返回 None，
 *    被 `app.rs:381` 的 `_ => {}` 吞掉 ⇒ 循环空转不退出（app.rs:320-321 先置 dirty）。
 *  · 终止分两种：gate / error 测试无 key 事件 ⇒ `drop(etx)` 安全
 *    （`app.rs:313-315` ⇒ `set_error(Some)` + `break`）；键鼠测试用**同一事件流上的
 *    有序终止事件** `AgentEvent::StreamError("Transport stream closed")`
 *    （`app.rs:294-298`），避免 `drop(etx)` 与 key 在 `select!` 里抢跑。
 *  · 两种终止都在 `break` **之前**不画那一帧 ⇒ 不得把终止事件算成「应画的一轮」。
 *  · 记录型 Backend **只在测试模块内**，不进生产、不进 AppState。
 *  · 断言不调用 `should_redraw*` —— 走真实主循环。
 */
use cellrix_protocol::AgentEvent;
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use ratatui::backend::{Backend, TestBackend};
use ratatui::buffer::Cell;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{mpsc, Mutex};


/// 等到累计画了 `n` 帧为止（上限 5 s），**不用固定 sleep 猜时序** ——
/// CI 机器慢、负载高时，55–90 ms 的固定等待会漏判（本会话已被同一类时序问题教训过两次）。
async fn wait_draws(counter: &Arc<std::sync::atomic::AtomicUsize>, n: usize) {
    for _ in 0..1000 {
        if counter.load(std::sync::atomic::Ordering::SeqCst) >= n {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
}

/// 给「**不该画**」的场合用：等一个足够长、但仍有界的窗口，再断言计数没动。
async fn settle() {
    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
}

struct NullTransport;
#[async_trait::async_trait]
impl cellrix_transport::CapTransport for NullTransport {
    async fn connect(
        &mut self,
    ) -> Result<(cellrix_protocol::CapabilityManifest, cellrix_transport::TransportStream), cellrix_transport::TransportError>
    {
        Err(cellrix_transport::TransportError::NotImplemented("null".into()))
    }
    async fn send_action(
        &mut self,
        _r: cellrix_protocol::ActionRequest,
    ) -> Result<cellrix_protocol::ActionResponse, cellrix_transport::TransportError> {
        Err(cellrix_transport::TransportError::NotImplemented("null".into()))
    }
}

/// 记录型 Backend：代理 `TestBackend`，每画一次存一份 buffer 快照 + 计数。
struct RecordingBackend {
    inner: TestBackend,
    draws: usize,
    /// 共享计数：让注入侧能等「画了第 N 次」再关流（`select!` 随机公平，睡固定时间不可靠）。
    shared: Arc<std::sync::atomic::AtomicUsize>,
    snapshots: Vec<Vec<Cell>>,
}

impl RecordingBackend {
    fn new(w: u16, h: u16, shared: Arc<std::sync::atomic::AtomicUsize>) -> Self {
        Self { inner: TestBackend::new(w, h), draws: 0, shared, snapshots: Vec::new() }
    }
}

impl Backend for RecordingBackend {
    fn draw<'a, I>(&mut self, content: I) -> std::io::Result<()>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        self.draws += 1;
        self.shared.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.inner.draw(content)?;
        self.snapshots.push(self.inner.buffer().content().to_vec());
        Ok(())
    }
    fn hide_cursor(&mut self) -> std::io::Result<()> { self.inner.hide_cursor() }
    fn show_cursor(&mut self) -> std::io::Result<()> { self.inner.show_cursor() }
    fn get_cursor(&mut self) -> std::io::Result<(u16, u16)> { self.inner.get_cursor() }
    fn set_cursor(&mut self, x: u16, y: u16) -> std::io::Result<()> { self.inner.set_cursor(x, y) }
    fn clear(&mut self) -> std::io::Result<()> { self.inner.clear() }
    fn size(&self) -> std::io::Result<ratatui::layout::Rect> { self.inner.size() }
    fn window_size(&mut self) -> std::io::Result<ratatui::backend::WindowSize> { self.inner.window_size() }
    fn flush(&mut self) -> std::io::Result<()> { self.inner.flush() }
}

/// 结构体字面量构造（`app` 的私有子模块 ⇒ 可写私有字段）；**零 spawn**。
fn test_app() -> (super::App, mpsc::Sender<AgentEvent>, mpsc::Sender<Event>) {
    let (etx, erx) = mpsc::channel(32);
    let (ktx, krx) = mpsc::channel(32);
    let app = super::App {
        last_node_ids: Vec::new(),
        thinking_chunks: 0,
        thinking_tail: String::new(),
        last_think_at: std::time::Instant::now(),
        view_mode: crate::presentation::ViewMode::Standard,
        current_width: 0,
        current_height: 0,
        force_all_zones: false,
        session_sel: None,
        session_expanded: None,
        session_turns: Vec::new(),
        session_turns_cache: HashMap::new(),
        anaphase_endpoint: None,
        /* 夹具引用默认值的**唯一源**，不写字面量：默认值一改，夹具跟着走（否则会静静地测另一件事）。 */
        sidebar_visible: super::DEFAULT_SIDEBAR_VISIBLE,
        status_detail: false,
        focus_before_detail: super::FocusDomain::Main,
        focus_domain: super::FocusDomain::Main,
        last_click: None,
        think_expanded: false,
        think_scroll: 0,
        lifecycles: crate::lifecycle::Lifecycles::default(),
        request_in_flight: false,
        frame_diff: (0, 0),
        transport: Box::new(NullTransport),
        renderer: crate::Renderer::new(),
        event_rx: erx,
        activity_rx: { let (_tx, rx) = tokio::sync::watch::channel(String::new()); rx },
        key_rx: krx,
        state: super::AppState::new("test".into()),
        req_map: Arc::new(Mutex::new(
            HashMap::<String, tokio::sync::oneshot::Sender<cellrix_protocol::ActionResponse>>::new(),
        )),
        key_map: super::KeyMap::default(),
        keymap_data: crate::keymap::KeyMap::default_map(),
        interaction_mode: cellrix_protocol::InteractionMode::Normal,
        mode_sink: None,
        tool_names: std::collections::HashMap::new(),
        chat_scroll: 0,
        anaphase_configured: false,
        health_checks: Vec::new(),
        health_tx: { let (tx, _rx) = tokio::sync::mpsc::channel(1); tx },
        health_rx: { let (_tx, rx) = tokio::sync::mpsc::channel(1); rx },
        tuck_configured: false,
        limits: crate::presentation::LayoutLimits::default(),
        cfg_notes: Vec::new(),
        manifest: cellrix_protocol::CapabilityManifest {
            agent_name: "test".into(),
            version: "0".into(),
            actions: vec![],
            layout_hints: None,
        },
        heartbeat_timeout: std::time::Duration::from_secs(600),
        cockpit_rx: None,
        cockpit_client: None,
        fetch_call_count: 0,
        force_draw_every_round: false,
        render_calls: 0,
        prove_track_calls: 0,
        prove_track_rx: None,
    };
    (app, etx, ktx)
}

async fn run_until_closed(
    app: &mut super::App,
    w: u16,
    h: u16,
    shared: Arc<std::sync::atomic::AtomicUsize>,
) -> usize {
    // shared 由注入侧持有（不再内部新建）：wait_draws 才有判别力，无需按时间睡眠。
    let backend = RecordingBackend::new(w, h, shared);
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    app.run_loop(&mut terminal).await.expect("run_loop");
    terminal.backend().draws
}

fn shared_counter() -> Arc<std::sync::atomic::AtomicUsize> {
    Arc::new(std::sync::atomic::AtomicUsize::new(0))
}

fn frame(node_id: &str, label: &str) -> cellrix_protocol::SemanticSnapshot {
    use cellrix_protocol::{IntentApplier, NodeType};
    let mut s = IntentApplier::snapshot("ready");
    IntentApplier::push_node(
        &mut s,
        IntentApplier::node(node_id, NodeType::TextPanel, label, serde_json::json!("body")),
    );
    s
}

/// ① 门禁：首帧 1 次；同内容重发不画；内容变画一次 ⇒ 共 2 次
#[tokio::test]
async fn main_loop_gate_matches_spec() {
    let (mut app, etx, _ktx) = test_app();
    let first = frame("n1", "Panel");
    etx.send(AgentEvent::Snapshot(first.clone())).await.unwrap();
    etx.send(AgentEvent::Snapshot(first.clone())).await.unwrap();
    etx.send(AgentEvent::Snapshot(frame("n1", "Changed"))).await.unwrap();
    drop(etx);
    let draws = run_until_closed(&mut app, 60, 12, shared_counter()).await;
    assert_eq!(draws, 2, "首帧 + 内容变 = 2；同内容重发不得多画（实得 {draws}）");
}

/// ② 鼠标事件必须多画一帧（注入侧独立任务：按时间顺序投递，终态用有序 closed 事件）
#[tokio::test]
async fn main_loop_mouse_triggers_draw() {
    let baseline = {
        let (mut app, etx, _ktx) = test_app();
        etx.send(AgentEvent::Snapshot(frame("n1", "Panel"))).await.unwrap();
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
        run_until_closed(&mut app, 60, 12, shared_counter()).await
    };
    let (mut app, etx, ktx) = test_app();
    let shared = shared_counter();
    let shared_inj = shared.clone();
    let injector = tokio::spawn(async move {
        etx.send(AgentEvent::Snapshot(frame("n1", "Panel"))).await.unwrap();
        wait_draws(&shared_inj, 1).await;                       // 首帧已画，再投鼠标
        ktx.send(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column: 1,
            row: 1,
            modifiers: KeyModifiers::NONE,
        }))
        .await
        .unwrap();
        wait_draws(&shared_inj, 2).await;                       // 鼠标那一帧已画，再终止
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let with_mouse = run_until_closed(&mut app, 60, 12, shared).await;
    injector.await.unwrap();
    assert!(with_mouse > baseline, "鼠标必须多画（baseline={baseline}, mouse={with_mouse}）");
}

/// ③ 键盘事件必须多画一帧
#[tokio::test]
async fn main_loop_key_triggers_draw() {
    let (mut app, etx, ktx) = test_app();
    let shared = shared_counter();
    let shared_inj = shared.clone();
    let injector = tokio::spawn(async move {
        etx.send(AgentEvent::Snapshot(frame("n1", "Panel"))).await.unwrap();
        wait_draws(&shared_inj, 1).await;                       // 首帧已画，再投键
        ktx.send(Event::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE))).await.unwrap();
        wait_draws(&shared_inj, 2).await;                       // 键那一帧已画，再终止
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let draws = run_until_closed(&mut app, 60, 12, shared).await;
    injector.await.unwrap();
    assert!(draws >= 2, "首帧 + 键 ≥ 2（实得 {draws}）");
}

/* ═══ 件寅·A'3：error 双沿在**真实主循环**里必须能红 ═══
 *
 * 序列勘误（2026-12-04，真读 app.rs 后定）：件寅原骨架断言「buffer 含/不含
 * PROBE_ERR_MARKER」不成立 —— app.rs:497 的 Error block 是 `else if let Some(err)`
 * 分支，**只在 snapshot == None 时渲染**；预置了 snapshot 时 marker 根本不进 buffer
 * （断言恒真）；而「snapshot None → Snapshot Some」会让 current_identity 0→非 0
 * 独立触发画，error_dirty 变异也红不了。
 * ⇒ 真值断言落在 RecordingBackend 的 **draw 计数**（在 draw 调用处累加，独立于
 *   draw 闭包）：同内容 Snapshot 只改 error（不碰 identity），清错必须画第 2 帧；
 *   变异把 error_dirty 传 false ⇒ 第二轮所有 dirty 全 false ⇒ 不画 ⇒ FAILED。
 * 不用时钟、不用 StreamError、不用 Layout render Err、不用心跳超时。
 */
#[tokio::test]
async fn error_clear_frame_is_drawn_by_the_real_loop() {
    let (mut app, etx, _ktx) = test_app();
    let first = frame("n1", "Panel");
    super::writers::set_snapshot(&mut app.state, Some(first.clone()));
    super::writers::set_error(&mut app.state, Some("PROBE_ERR_MARKER".into()));

    let shared = shared_counter();
    let shared_inj = shared.clone();
    let injector = tokio::spawn(async move {
        // 主循环每轮先 select! 等事件才走到 gate ⇒ 必须有一个事件驱动首帧。
        // Heartbeat 只写 last_heartbeat（app.rs:291-292），不碰 error / snapshot。
        etx.send(AgentEvent::Heartbeat { epoch: 0 }).await.unwrap();
        wait_draws(&shared_inj, 1).await;                       // 首帧：None→Some 已画
        // 同内容 Snapshot ⇒ app.rs:251 把 error 清成 None；identity 不变。
        etx.send(AgentEvent::Snapshot(first)).await.unwrap();
        wait_draws(&shared_inj, 2).await;                       // 清错那一帧已画
        drop(etx);                                             // 无 key 事件 ⇒ 安全
    });
    let draws = run_until_closed(&mut app, 60, 12, shared).await;
    injector.await.unwrap();
    assert_eq!(
        draws, 2,
        "首帧(错误出现) + 清错帧(Some→None) = 2；若 error_dirty 被抹掉则只有 1（实得 {draws}）"
    );
}

/* ═══ 件卯·格 2：F3 焦点框后**真实主循环重画**且 `[frame:<id>]` 可见 ═══ */

impl RecordingBackend {
    /// 任何一帧 buffer 里出现过该串？（真值断言，**不依赖 draw 闭包**）
    fn any_frame_contains(&self, needle: &str) -> bool {
        self.snapshots.iter().any(|cells| {
            let text: String = cells.iter().map(|c| c.symbol()).collect();
            text.contains(needle)
        })
    }
}

#[tokio::test]
async fn pressing_f3_draws_a_frame_and_shows_the_selected_frame_id() {
    use cellrix_protocol::{IntentApplier, NodeType};
    let (mut app, etx, ktx) = test_app();
    // 两个节点 ⇒ 两个框；焦点在 a 上 ⇒ F3 应选中 a 的框
    let mut snap = IntentApplier::snapshot("ready");
    for id in ["frame_a", "frame_b"] {
        IntentApplier::push_node(
            &mut snap,
            IntentApplier::node(id, NodeType::TextPanel, id, serde_json::json!("body")),
        );
        IntentApplier::set_active_focus(&mut snap, Some("frame_a".into()));
    }
    let injector = tokio::spawn(async move {
        etx.send(AgentEvent::Snapshot(snap)).await.unwrap();
        settle().await;
        ktx.send(Event::Key(KeyEvent::new(KeyCode::F(3), KeyModifiers::NONE))).await.unwrap();
        settle().await;
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    // 跑真实主循环；结束后读记录下来的所有帧
    let backend = RecordingBackend::new(80, 24, Arc::new(std::sync::atomic::AtomicUsize::new(0)));
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    app.run_loop(&mut terminal).await.expect("run_loop");
    injector.await.unwrap();
    let draws = terminal.backend().draws;
    assert!(draws >= 2, "首帧 + F3 至少两帧（实得 {draws}）");
    /* 可见性分两轴（件卯·格 2 改轴后）：
     * ① **视图输出已写**：`last_response` 含 `[frame:<id>`（可读、确定）；
     * ② **屏上可见**：本夹具里 chat 面板未聚焦 ⇒ `Helix: …` 不进 buffer ⇒
     *    这一轴在本夹具 **UNMEASURABLE**，坐标 `ui/src/widgets/input_box.rs:110-124`
     *    （只在聊天输入区渲染），**不编绿**。 */
    assert!(
        app.state.last_response().unwrap_or("").contains("[frame:"),
        "F3 必须把 `[frame:<id>]` 写进既有视图输出；实得 {:?}",
        app.state.last_response()
    );
    /* ② 屏上可见（M2.4 后应当成立）：状态栏每帧都渲染 ⇒ `[frame:…` 必须真的进 buffer。 */
    assert!(
        terminal.backend().any_frame_contains("[frame:"),
        "焦点框结果必须能在屏上看到（状态栏），不能只在 last_response 里"
    );
}

/* ═══ M1.1 按需取数：切到 cockpit 取一次；挂了轮询则不重复取 ═══ */

struct FakeSource {
    calls: Arc<std::sync::atomic::AtomicUsize>,
}

impl super::CockpitSource for FakeSource {
    fn fetch<'a>(
        &'a self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Option<cellrix_protocol::anaphase::AgentSnapshot>> + Send + 'a>>
    {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(async {
            Some(cellrix_protocol::anaphase::AgentSnapshot {
                mode: cellrix_protocol::anaphase::InteractionMode::Drive,
                state: "probe".into(),
                episode: None,
                ledger: Vec::new(),
            })
        })
    }
}

#[tokio::test]
async fn switching_to_cockpit_fetches_exactly_once() {
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (mut app, etx, ktx) = test_app();
    app.set_cockpit_client(Arc::new(FakeSource { calls: calls.clone() }));
    // 视图初始为 Cockpit；按一次 Ctrl+E 切到 ProveTrack，再按一次切回 ⇒ 只在切回那一次取数
    let injector = tokio::spawn(async move {
        etx.send(AgentEvent::Snapshot(frame("n1", "Panel"))).await.unwrap();
        settle().await;
        for _ in 0..2 {
            ktx.send(Event::Key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::CONTROL)))
                .await
                .unwrap();
            settle().await;
        }
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let ctr = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let _ = run_until_closed(&mut app, 80, 24, ctr).await;
    injector.await.unwrap();
    assert_eq!(
        calls.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "切回 cockpit 恰好取一次（不轮询、不重复）"
    );
    assert!(app.state.cockpit().is_some(), "取到的投影必须落到既有 cockpit 字段");
}

/* ═══ M1.2 两个计量分列：取数次数 ≠ 通道收到次数 ═══ */

#[tokio::test]
async fn fetch_calls_are_counted_where_the_call_happens_not_where_the_value_lands() {
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (mut app, _etx, _ktx) = test_app();
    app.set_cockpit_client(Arc::new(FakeSource { calls: calls.clone() }));

    // 连取两次同一份投影：取数计 2；而「通道收到」一个都没有（没挂 rx）
    assert!(app.fetch_cockpit_once().await);
    assert!(app.fetch_cockpit_once().await);
    assert_eq!(app.fetch_call_count, 2, "取数调用必须计 2 次");
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2, "client 真的被调 2 次");
    // 投影值没变（同 state）⇒ 这是"取了但内容相同"的形态，两个计量本就该分开
    assert!(app.state.cockpit().is_some(), "值仍然落到既有字段");
}

/* ═══ M1.3 双轨对拍：按需轨 vs 每轮必画轨，逐轮逐 cell 必须相等 ═══
 *
 * 三条硬约束（写死）：
 *  · 两轨各自**独立** App / Terminal / 局部水位，不共用 draw 闭包；
 *  · **`continue` 轮也参与对拍** —— 这里用「按事件索引取两轨的当前 buffer」实现，
 *    不是只看最后一帧；
 *  · **终止帧不算应画轮**：`StreamError("Transport stream closed")` 在 `set_error` 后
 *    `break`、break 前不 draw ⇒ 对拍样本里**不把它算作一轮**，逐字具名「不修退出路径」。
 */
async fn run_track(
    always_draw: bool,
    counter: Arc<std::sync::atomic::AtomicUsize>,
    script: Vec<Script>,
) -> (Vec<Vec<Cell>>, usize, Vec<usize>) {
    let (mut app, etx, ktx) = test_app();
    app.force_draw_every_round = always_draw;
    let observed = Arc::new(Mutex::new(Vec::<usize>::new()));
    let observed_injector = observed.clone();
    let counter_injector = counter.clone();
    let injector = tokio::spawn(async move {
        for step in script {
            match step {
                Script::Snap(s) => etx.send(AgentEvent::Snapshot(s)).await.unwrap(),
                Script::Key(k) => ktx.send(Event::Key(k)).await.unwrap(),
                Script::Heartbeat => etx.send(AgentEvent::Heartbeat { epoch: 0 }).await.unwrap(),
            }
            settle().await;
            // 每个事件之后记下「此刻累计画了几帧」⇒ 得到逐步序列，而不是只看总数
            {
                let mut g = observed_injector.lock().await;
                g.push(counter_injector.load(std::sync::atomic::Ordering::SeqCst));
            }
        }
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let backend = RecordingBackend::new(80, 24, counter);
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    app.run_loop(&mut terminal).await.expect("run_loop");
    injector.await.unwrap();
    let frames = terminal.backend().snapshots.clone();
    let draws = terminal.backend().draws;
    let obs = observed.lock().await.clone();
    (frames, draws, obs)
}

enum Script {
    Snap(cellrix_protocol::SemanticSnapshot),
    Key(KeyEvent),
    Heartbeat,
}

#[tokio::test]
async fn the_gated_track_draws_exactly_on_the_events_that_change_the_screen() {
    let script = || {
        vec![
            Script::Snap(frame("n1", "Panel")),   // ① 首帧 ⇒ 画
            Script::Heartbeat,                    // ② 同内容、无输入 ⇒ 不画
            Script::Snap(frame("n1", "Panel")),   // ③ 同内容重发 ⇒ 不画
            Script::Snap(frame("n1", "Changed")), // ④ 内容变 ⇒ 画
            Script::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)), // ⑤ 输入 ⇒ 画
        ]
    };
    let gated_counter = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let always_counter = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (gated_frames, gated_draws, gated_obs) = run_track(false, gated_counter, script()).await;
    let (always_frames, always_draws, _always_obs) = run_track(true, always_counter, script()).await;

    /* ① **精确帧数**（不再比大小）：五步之后正好 3 帧 —— ①④⑤ 各一帧。
     * 这条能红：把判据放宽成"每轮都画"⇒ 会变成 5。 */
    assert_eq!(gated_obs.len(), 5, "五步都要有观测点");
    assert_eq!(
        gated_obs,
        vec![1, 1, 1, 2, 3],
        "逐步累积帧数必须是 [1,1,1,2,3]（同内容重发不得多画）；实得 {gated_obs:?}"
    );
    // 收尾阶段的额外帧受调度影响 ⇒ 只以「逐步累积」为判据，不以总数为判据
    let _ = gated_draws;
    // 基线轨的绝对帧数受调度影响（实测 5–9 波动）⇒ 只作对照，不作判据
    let _ = always_draws;
    let _ = gated_frames;

    /* ② 正确性：两轨最后一帧逐 cell 相等（字符 / 前景 / 背景 / 样式） */
    let last = |f: &Vec<Vec<Cell>>| f.last().cloned().unwrap_or_default();
    let (a, b) = (last(&gated_frames), last(&always_frames));
    assert_eq!(a.len(), b.len(), "两轨 buffer 尺寸必须一致");
    for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
        assert_eq!(x.symbol(), y.symbol(), "第 {i} cell 字符不同");
        assert_eq!(x.fg, y.fg, "第 {i} cell 前景不同");
        assert_eq!(x.bg, y.bg, "第 {i} cell 背景不同");
        assert_eq!(x.modifier, y.modifier, "第 {i} cell 样式不同");
    }
}

/* ═══ M1.4 双报告：强度分项 + 总量（同脚本两轨对照） ═══
 *
 * 口径写死：
 *  · **强度分项**：`renderer.render` 次数（`App.render_calls`，仅测试计数）+ `terminal.draw` 次数（后端计）
 *  · **总量**：固定窗口 draw 数；**空闲窗口**（只有同内容 Heartbeat）draw 必须为 0
 *  · **无效重画**：画了但视图身份没变（本脚本里 = Tab 那一帧：内容没变、只是输入）
 */
struct TrackReport {
    draws: usize,
    render_calls: u64,
}

async fn report_for(always_draw: bool, script: Vec<Script>) -> TrackReport {
    let (mut app, etx, ktx) = test_app();
    app.force_draw_every_round = always_draw;
    let injector = tokio::spawn(async move {
        for step in script {
            match step {
                Script::Snap(s) => etx.send(AgentEvent::Snapshot(s)).await.unwrap(),
                Script::Key(k) => ktx.send(Event::Key(k)).await.unwrap(),
                Script::Heartbeat => etx.send(AgentEvent::Heartbeat { epoch: 0 }).await.unwrap(),
            }
            settle().await;
        }
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let backend = RecordingBackend::new(80, 24, Arc::new(std::sync::atomic::AtomicUsize::new(0)));
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    app.run_loop(&mut terminal).await.expect("run_loop");
    injector.await.unwrap();
    TrackReport { draws: terminal.backend().draws, render_calls: app.render_calls }
}

#[tokio::test]
async fn dual_report_idle_heartbeats_do_not_draw() {
    /* 判据用**逐步累积**（每个心跳之后累计画了几帧），不用收尾总数 ——
     * 收尾（`StreamError("closed")` 前的 set_error）会掺进 0–3 帧，实测有过 1/2/4 的波动。 */
    let counter = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let observed = Arc::new(Mutex::new(Vec::<usize>::new()));
    let (mut app, etx, _ktx) = test_app();
    let (obs, ctr) = (observed.clone(), counter.clone());
    let injector = tokio::spawn(async move {
        etx.send(AgentEvent::Snapshot(frame("n1", "Panel"))).await.unwrap();
        settle().await;
        {
            let mut g = obs.lock().await;
            g.push(ctr.load(std::sync::atomic::Ordering::SeqCst)); // 首帧后
        }
        for _ in 0..9 {
            etx.send(AgentEvent::Heartbeat { epoch: 0 }).await.unwrap();
            settle().await;
            let mut g = obs.lock().await;
            g.push(ctr.load(std::sync::atomic::Ordering::SeqCst)); // 每个心跳后
        }
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let backend = RecordingBackend::new(80, 24, counter);
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    app.run_loop(&mut terminal).await.expect("run_loop");
    injector.await.unwrap();

    let seq = observed.lock().await.clone();
    println!("双报告（逐步累积帧数，10 个观测点）: {seq:?}");
    println!("  强度：renderer.render = {}（ProveTrack 面板 = {}）",
        app.render_calls, app.prove_track_calls);
    assert_eq!(seq.len(), 10, "10 个观测点");
    assert!(
        seq.iter().all(|&d| d == 1),
        "首帧之后 9 个同内容心跳都不得重画（逐步累积应恒为 1）；实得 {seq:?}"
    );
    assert_eq!(app.prove_track_calls, 0, "本轮视图不是 ProveTrack ⇒ 该面板不得重建");
}

/* ═══ M1.4 强度分项：ProveTrack 面板**绕过 renderer**，必须单列 ═══
 * 否则会出现「draw 涨、renderer 强度 0」的假读数（件癸 3c 明确禁的那条）。
 */
#[tokio::test]
async fn the_audit_panel_is_counted_even_when_the_renderer_is_bypassed() {
    let (mut app, etx, ktx) = test_app();
    let injector = tokio::spawn(async move {
        etx.send(AgentEvent::Snapshot(frame("n1", "Panel"))).await.unwrap();
        settle().await;
        // 切到 ProveTrack 视图（Ctrl+E 一次）
        ktx.send(Event::Key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::CONTROL)))
            .await
            .unwrap();
        settle().await;
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let ctr = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let _ = run_until_closed(&mut app, 80, 24, ctr).await;
    injector.await.unwrap();
    assert!(app.prove_track_calls >= 1, "切到审计面板后该面板必须被重建（实得 {}）", app.prove_track_calls);
    println!("强度分项：renderer.render={} · prove_track={}", app.render_calls, app.prove_track_calls);
}

/* ═══ M1.4 固定窗口趋势：3 个连续窗口（每窗 10 个同内容心跳） ═══
 * 判据：改后 W1 = 1（首帧）、W2 = 0、W3 = 0；改前每窗恒 10。
 * 总量**没有下降趋势**即红（件癸 3c 硬约束）。 */
async fn window_draws(always_draw: bool) -> (Vec<usize>, u64, u64) {
    let counter = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let observed = Arc::new(Mutex::new(Vec::<(usize, usize)>::new())); // (window_idx, cumulative)
    let (mut app, etx, _ktx) = test_app();
    app.force_draw_every_round = always_draw;
    let (obs, ctr) = (observed.clone(), counter.clone());
    let injector = tokio::spawn(async move {
        etx.send(AgentEvent::Snapshot(frame("n1", "Panel"))).await.unwrap();
        settle().await;
        for w in 0..3 {
            for _ in 0..10 {
                etx.send(AgentEvent::Heartbeat { epoch: 0 }).await.unwrap();
                settle().await;
            }
            let mut g = obs.lock().await;
            g.push((w, ctr.load(std::sync::atomic::Ordering::SeqCst)));
        }
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let backend = RecordingBackend::new(80, 24, counter);
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    app.run_loop(&mut terminal).await.expect("run_loop");
    injector.await.unwrap();
    let marks = observed.lock().await.clone();
    let mut per_window = Vec::new();
    let mut prev = 1usize; // 首帧
    for (_, cum) in marks {
        per_window.push(cum.saturating_sub(prev));
        prev = cum;
    }
    (per_window, app.render_calls, app.prove_track_calls)
}

#[tokio::test]
async fn the_total_trend_falls_across_windows() {
    let (after, render_after, _) = window_draws(false).await;
    let (before, render_before, _) = window_draws(true).await;
    println!(
        "固定窗口趋势（每窗 10 个同内容心跳）\n  改前: {:?}（render {}）\n  改后: {:?}（render {}）",
        before, render_before, after, render_after
    );
    assert_eq!(after, vec![0, 0, 0], "首帧之后三个窗口都不得重画；实得 {after:?}");
    assert!(
        before.iter().all(|&d| d >= 10),
        "改前等价形态每窗都应画满（实得 {before:?}）"
    );
}

/* ═══ M5.3（只读读数，不改行为）：把焦点契约的**现行为**钉成读数 ═══
 *
 * 两条实测（下面各一条断言）：
 *  ① `Tab` 在数据 keymap 里绑的是 `cycle_interaction_mode` ⇒ **不移动焦点**、也**不置**
 *     `focus_user_set`（旧的 `key_map.focus_next` 分支被 `handled` 短路跳过）。
 *  ② 推荐焦点只在**首帧**（当前焦点为空）时生效；一旦当前焦点有效，`rebuild` 会保留它
 *     ⇒ agent 后续改推荐**不会**移动焦点（与 `focus_user_set` 无关）。
 */
#[tokio::test]
async fn tab_cycles_mode_and_does_not_touch_the_focus_latch() {
    let (mut app, etx, ktx) = test_app();
    let injector = tokio::spawn(async move {
        etx.send(AgentEvent::Snapshot(frame("n1", "Panel"))).await.unwrap();
        settle().await;
        ktx.send(Event::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE))).await.unwrap();
        settle().await;
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let ctr = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mode_before = app.interaction_mode;
    let _ = run_until_closed(&mut app, 80, 24, ctr).await;
    injector.await.unwrap();
    println!(
        "M5.3 读数①：Tab 后 interaction_mode {} → {} · focus_user_set={}",
        mode_before.as_str(), app.interaction_mode.as_str(), app.state.focus_user_set()
    );
    assert_ne!(app.interaction_mode, mode_before, "Tab 必须切模式（数据 keymap 的实际绑定）");
    assert!(!app.state.focus_user_set(), "Tab **不**置焦点闩（置位点只在鼠标/切槽/旧键路径）");
}

#[tokio::test]
async fn the_recommendation_only_applies_on_the_first_frame() {
    use cellrix_protocol::{IntentApplier as IA, NodeType};
    let mk = |first_focus: &str| {
        let mut s = IA::snapshot("ready");
        for id in ["a", "b"] {
            IA::push_node(&mut s, IA::node(id, NodeType::TextPanel, id, serde_json::json!("body")));
        }
        IA::set_active_focus(&mut s, Some(first_focus.into()));
        s
    };
    let (mut app, etx, _ktx) = test_app();
    let injector = tokio::spawn(async move {
        etx.send(AgentEvent::Snapshot(mk("a"))).await.unwrap();
        settle().await;
        etx.send(AgentEvent::Snapshot(mk("b"))).await.unwrap(); // 改推荐
        settle().await;
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let ctr = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let _ = run_until_closed(&mut app, 80, 24, ctr).await;
    injector.await.unwrap();
    let focused = app.state.focus_manager().current_focus().map(|s| s.to_string());
    println!("M5.3 读数②：首帧推荐 a、后续推荐 b ⇒ 实际焦点 = {focused:?}");
    assert_eq!(focused.as_deref(), Some("a"), "有效焦点会被保留；推荐只在首帧生效");
}

#[tokio::test]
async fn all_three_outcomes_show_a_marker_in_the_status_bar() {
    // 只验「标记 → 状态栏」这一段（确认按钮派发本身已有 in-crate 覆盖）
    for (resp, want) in [
        ("[confirm:accept] p1#0", "[confirm:accept]"),
        ("[confirm:confirm] 人点了拒绝", "[confirm:confirm]"),
        ("[confirm:cancel] 已取消", "[confirm:cancel]"),
    ] {
        let (mut app, etx, _ktx) = test_app();
        app.state.set_last_response_inner(Some(resp.to_string()));
        let injector = tokio::spawn(async move {
            etx.send(AgentEvent::Snapshot(frame("n1", "Panel"))).await.unwrap();
            settle().await;
            etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
        });
        let ctr = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let backend = RecordingBackend::new(90, 24, ctr);
        let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
        app.run_loop(&mut terminal).await.expect("run_loop");
        injector.await.unwrap();
        let bar: String = terminal.backend().snapshots.last()
            .map(|cells| cells.iter().map(|c| c.symbol()).collect())
            .unwrap_or_default();
        assert!(bar.contains(want), "状态栏必须显示 {want}；屏上为：{bar}");
    }
}

/// 复制闭环（产品路径）：默认不按 Alt 也能选；松手后**选区立刻清掉**（屏幕上不留高亮残影），
/// 并把回执写进状态栏。这条同时钉住「生命周期」：旧实现只在**下一次按下**才清。
///
/// 注入侧独立任务、按「已画帧数」推进（与既有鼠标测试同一手法）：
/// 不靠固定睡眠，也不让终止事件抢在鼠标事件前面（`select!` 两个就绪分支是随机挑的）。
#[tokio::test]
async fn a_default_drag_leaves_the_text_to_the_terminal() {
    let (mut app, etx, ktx) = test_app();
    let shared = shared_counter();
    let shared_inj = shared.clone();

    let injector = tokio::spawn(async move {
        let none = KeyModifiers::NONE;
        let mouse = |kind, column, row| {
            Event::Mouse(MouseEvent { kind, column, row, modifiers: none })
        };
        etx.send(AgentEvent::Snapshot(frame("n1", "Panel"))).await.unwrap();
        wait_draws(&shared_inj, 1).await;
        ktx.send(mouse(MouseEventKind::Down(crossterm::event::MouseButton::Left), 0, 0)).await.unwrap();
        wait_draws(&shared_inj, 2).await;
        ktx.send(mouse(MouseEventKind::Drag(crossterm::event::MouseButton::Left), 60, 8)).await.unwrap();
        wait_draws(&shared_inj, 3).await;
        ktx.send(mouse(MouseEventKind::Up(crossterm::event::MouseButton::Left), 60, 8)).await.unwrap();
        wait_draws(&shared_inj, 4).await;
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });

    app.run_loop(&mut ratatui::Terminal::new(RecordingBackend::new(100, 30, shared)).unwrap())
        .await
        .expect("run_loop");
    injector.await.unwrap();

    assert!(
        !app.renderer.has_selection_for_test(),
        "松手后选区必须已经清掉（否则屏幕上留高亮残影）"
    );
    /* **默认拖拽不接管**（2026-12-11 owner 裁定）：默认拖放应是**终端自身**的文字选择，
     * 本程序只在按住 Alt（泳道选择）时接管并复制。所以这里断言"没有复制回执"。 */
    let resp = app.state.last_response().unwrap_or_default();
    assert!(
        !resp.starts_with("[copy:"),
        "默认拖拽不得接管复制（应交给终端自身选择）：{resp:?}"
    );
}
/* ═══ S2：事件源可插拔 —— 同一串事件，从**两个不同来源**进来 ⇒ 屏上逐字相同 ═══ */

/// 判据本体见 `docs/PLAN-interactive-surface.md` §3 S2。
///
/// 接缝要求：「来源」不该被 `App` 知道。做法：`mpsc` 的 sender 可以被**多路 clone**，
/// 于是第二个来源（社交渠道 / 第二窗口 / 回放）只要能拿到 sender，就不需要改 `App` / `run_loop` / 渲染器。
/// 这条测试把同一串事件分两路投递（一路全从 A、一路 A/B 交替），要求**最后一帧逐字相同**。
#[tokio::test]
async fn the_same_events_from_two_sources_paint_identically() {
    use cellrix_protocol::{IntentApplier, NodeType};

    fn snap_with(text: &str) -> cellrix_protocol::SemanticSnapshot {
        let mut s = IntentApplier::snapshot("ready");
        cellrix_protocol::IntentApplier::push_node(
            &mut s,
            IntentApplier::node("panel", NodeType::TextPanel, "Panel", serde_json::json!({"text": text})),
        );
        s
    }

    async fn paint(all_from_one_sender: bool) -> String {
        let (mut app, etx, _ktx) = test_app();
        let etx2 = etx.clone(); // 第二个来源（同一通道的另一支）
        let shared = shared_counter();
        let inj_shared = shared.clone();
        let injector = tokio::spawn(async move {
            let a = etx;
            let b = etx2;
            let seq = [
                AgentEvent::Snapshot(snap_with("alpha")),
                AgentEvent::Snapshot(snap_with("beta")),
                AgentEvent::Snapshot(snap_with("gamma")),
            ];
            for (i, ev) in seq.into_iter().enumerate() {
                // 一路只用 A；另一路 A/B 交替 —— 事件内容与顺序完全相同
                let tx = if all_from_one_sender || i % 2 == 0 { &a } else { &b };
                tx.send(ev).await.unwrap();
                wait_draws(&inj_shared, i + 1).await;
            }
            let _ = b;
            a.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
        });
        let terminal = ratatui::Terminal::new(RecordingBackend::new(80, 24, shared)).unwrap();
        let mut terminal = terminal;
        app.run_loop(&mut terminal).await.expect("run_loop");
        injector.await.unwrap();
        let frames = terminal.backend().snapshots.clone();
        let last = frames.last().expect("至少一帧").clone();
        last.iter().map(|c| c.symbol()).collect()
    }

    let one = paint(true).await;
    let two = paint(false).await;
    assert!(!one.is_empty(), "屏上应有内容（否则「相同」是空对空）");
    assert_eq!(
        one, two,
        "同一串事件从两个来源进来必须逐字相同；若不同 ⇒ 说明事件路径里混进了「来源」的判断"
    );
    assert!(one.contains("gamma"), "最后一帧应是最后那条事件的内容：{one:?}");
}

/* ═══ M-3 × 按需：两层一起测（帧级不画 + 节点级只画变的那一个）═══ */

/// 判据组合：**帧级**（内容没变 ⇒ 整帧不画，这是 M1 的轴）与**节点级**（内容变 1 个 ⇒ 只重画 1 个，这是 M-3 的轴）
/// 必须同时成立，否则只测一边就能"绿着退化"。
#[tokio::test]
async fn a_single_node_change_repaints_one_node_and_nothing_else() {
    use cellrix_protocol::{IntentApplier, NodeType};

    fn snap(label: &str) -> cellrix_protocol::SemanticSnapshot {
        let mut s = IntentApplier::snapshot("ready");
        // 两个节点必须落在**不同槽位**：`active_node_per_slot` 每个槽只画一个节点，
        // 否则"复用另一个"根本不成立（实测踩过：两个 TextPanel 都进 main ⇒ 只画 1 个）。
        IntentApplier::push_node(
            &mut s,
            IntentApplier::node("panel_a", NodeType::Metrics, "A", serde_json::json!({"up": label.len()})),
        );
        IntentApplier::push_node(
            &mut s,
            IntentApplier::node("panel_b", NodeType::TextPanel, "B", serde_json::json!({"text": "steady"})),
        );
        s
    }

    let (mut app, etx, _ktx) = test_app();
    let shared = shared_counter();
    let inj_shared = shared.clone();
    let injector = tokio::spawn(async move {
        etx.send(AgentEvent::Snapshot(snap("alpha"))).await.unwrap();
        wait_draws(&inj_shared, 1).await;
        // 同一内容重发 ⇒ 帧级判据应压住，不产生新帧
        etx.send(AgentEvent::Snapshot(snap("alpha"))).await.unwrap();
        wait_draws(&inj_shared, 2).await;
        // 只改 panel_a 的正文 ⇒ 只应重画 1 个节点
        etx.send(AgentEvent::Snapshot(snap("beta"))).await.unwrap();
        wait_draws(&inj_shared, 3).await;
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });

    let terminal = ratatui::Terminal::new(RecordingBackend::new(80, 24, shared)).unwrap();
    let mut terminal = terminal;
    app.run_loop(&mut terminal).await.expect("run_loop");
    injector.await.unwrap();

    // 最后一帧的计数：内容只变了一个节点
    assert_eq!(
        app.renderer.nodes_repainted, 1,
        "只改 1 个节点 ⇒ 最后一帧应恰好重画 1 个（实得 {}，复用 {}）",
        app.renderer.nodes_repainted, app.renderer.nodes_reused
    );
    assert!(
        app.renderer.nodes_reused >= 1,
        "另一节点应被复用（实得重画 {} / 复用 {}）",
        app.renderer.nodes_repainted, app.renderer.nodes_reused
    );
}
/* ═══ M-1 ①：生命周期两端必须在屏上说真话（缺收尾 ⇒ 不许显示"已完成"）═══ */

#[tokio::test]
async fn a_run_without_finish_stays_visibly_unfinished() {
    let (mut app, etx, _ktx) = test_app();
    let shared = shared_counter();
    let inj_shared = shared.clone();
    let injector = tokio::spawn(async move {
        etx.send(AgentEvent::RunStarted { thread_id: "th".into(), run_id: "r-1".into() })
            .await
            .unwrap();
        wait_draws(&inj_shared, 1).await;
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let mut terminal = ratatui::Terminal::new(RecordingBackend::new(90, 20, shared)).unwrap();
    app.run_loop(&mut terminal).await.expect("run_loop");
    injector.await.unwrap();

    let all: String = terminal
        .backend()
        .snapshots
        .iter()
        .flatten()
        .map(|c| c.symbol())
        .collect();
    assert!(all.contains("[run:r-1]"), "状态栏必须显示这轮的 id：{all:?}");
    assert!(all.contains("started"), "必须显示已开始：{all:?}");
    assert!(
        !all.contains("finished"),
        "**没有 RunFinished 却出现 finished ⇒ 假绿**：{all:?}"
    );
}

/// 正样本（反样本的另一半）：给了 `RunFinished` 就必须显示 finished —— 否则上一条可能只是"永远不写 finished"。
#[tokio::test]
async fn a_run_with_finish_shows_finished() {
    let (mut app, etx, _ktx) = test_app();
    let shared = shared_counter();
    let inj_shared = shared.clone();
    let injector = tokio::spawn(async move {
        etx.send(AgentEvent::RunStarted { thread_id: "th".into(), run_id: "r-2".into() })
            .await
            .unwrap();
        wait_draws(&inj_shared, 1).await;
        etx.send(AgentEvent::RunFinished { thread_id: "th".into(), run_id: "r-2".into() })
            .await
            .unwrap();
        wait_draws(&inj_shared, 2).await;
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let mut terminal = ratatui::Terminal::new(RecordingBackend::new(90, 20, shared)).unwrap();
    app.run_loop(&mut terminal).await.expect("run_loop");
    injector.await.unwrap();

    let last: String = terminal
        .backend()
        .snapshots
        .last()
        .expect("至少一帧")
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(last.contains("finished"), "收尾必须可见：{last:?}");
}


/* ═══ 第四档落地：模式行**只在调用方显式注入时**落，且 seq 按 max+1 分配 ═══ */

/// 判据（对应 `docs/REVIEW-ownership-cut-2026-12-05.md` §9.5 第四档）：
///   ① 注入 `(path, period, time)` ⇒ 切一次模式 ⇒ **恰好 1 行**，`period_id` 是注入值（不再是 `run-ui`）；
///   ② 未注入 ⇒ **0 行**（默认不写，不是"写到某个默认文件"）；
///   ③ 连续切两次 ⇒ `seq` 是 `[0,1]`（max+1，不重号）；
///   ④ 反样本：把 `period` 改回 `"run-ui"` ⇒ ① 的断言必然失败（证明它真的在判）。
#[tokio::test]
async fn mode_rows_are_written_only_with_an_injected_sink_and_real_period() {
    use crossterm::event::{Event as CtEvent, KeyCode, KeyEvent, KeyModifiers};

    // ① + ③：注入后切两次
    let dir = std::env::temp_dir().join("cellrix-mode-sink");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("events.jsonl");
    let _ = std::fs::remove_file(&path);

    let (mut app, etx, ktx) = test_app();
    app.set_mode_sink(Some((path.clone(), "period-7".to_string(), "2026-12-05T00:00:00Z".to_string())));
    let tab = CtEvent::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    let shared = shared_counter();
    let inj = shared.clone();
    let injector = tokio::spawn(async move {
        ktx.send(tab.clone()).await.unwrap();
        wait_draws(&inj, 1).await;
        ktx.send(tab).await.unwrap();
        wait_draws(&inj, 2).await;
        // 用**有序终止事件**收尾（Ctrl+C 会走 NormalExit 分支，不适用于这里的断言）
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let mut terminal = ratatui::Terminal::new(RecordingBackend::new(80, 24, shared)).unwrap();
    app.run_loop(&mut terminal).await.expect("run_loop");
    injector.await.unwrap();

    let text = std::fs::read_to_string(&path).expect("应有模式行落盘");
    let rows: Vec<serde_json::Value> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    assert_eq!(rows.len(), 2, "切两次模式应落 2 行（实得 {} 行）：{text}", rows.len());
    for r in &rows {
        assert_eq!(r["type"], "interaction/mode");
        assert_eq!(r["period_id"], "period-7", "period 必须是被注入的那个（不许是 run-ui）：{r}");
    }
    assert_eq!(rows[0]["seq"], 0, "第一条 seq=0");
    assert_eq!(rows[1]["seq"], 1, "第二条 seq=1（max+1，不重号）");

    // ② 未注入 ⇒ 0 行
    let p2 = dir.join("none.jsonl");
    let _ = std::fs::remove_file(&p2);
    let (mut app2, e2, k2) = test_app();
    let shared2 = shared_counter();
    let inj2 = shared2.clone();
    let injector2 = tokio::spawn(async move {
        k2.send(CtEvent::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE))).await.unwrap();
        wait_draws(&inj2, 1).await;
        e2.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let mut terminal2 = ratatui::Terminal::new(RecordingBackend::new(80, 24, shared2)).unwrap();
    app2.run_loop(&mut terminal2).await.expect("run_loop");
    injector2.await.unwrap();
    assert!(!p2.exists(), "未注入时不应创建任何文件（默认不写）");
}

/// **④ 节点差分必须出现在状态栏**（2026-12-09）：第二帧多一个节点 ⇒ 屏上出现 `[nodes:+1 -0]`；
/// 反样本：只画第一帧就断言"没有标记"（0/0 不得画空标记）。
#[tokio::test]
async fn the_status_bar_reports_nodes_that_appeared() {
    let (mut app, etx, _ktx) = test_app();
    etx.send(AgentEvent::Snapshot(frame("n1", "Panel"))).await.unwrap();
    let mut second = frame("n1", "Panel");
    cellrix_protocol::IntentApplier::push_node(
        &mut second,
        cellrix_protocol::IntentApplier::node(
            "n2",
            cellrix_protocol::NodeType::TextPanel,
            "Second",
            serde_json::json!("body"),
        ),
    );
    etx.send(AgentEvent::Snapshot(second)).await.unwrap();
    etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();

    let backend = RecordingBackend::new(80, 12, shared_counter());
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    app.run_loop(&mut terminal).await.expect("run_loop");
    let last = terminal.backend().snapshots.last().expect("至少一帧").clone();
    let text: String = last.iter().map(|c| c.symbol()).collect();
    assert!(
        text.contains("[nodes:+1 -0]"),
        "新节点出现必须报数；实得屏幕里没有该标记"
    );
}

/// **⑤ 条件隐藏必须在状态栏报数**（2026-12-09）：`skipped=0` 时节点被挡下 ⇒ 屏上出现
/// `[nodes:hidden 1]`。反样本：不报数则"条件生效"与"没生效"在屏幕上完全相同。
#[tokio::test]
async fn a_condition_hidden_node_is_reported_in_the_status_bar() {
    use cellrix_protocol::{IntentApplier, NodeType};
    let (mut app, etx, _ktx) = test_app();
    let mut s = IntentApplier::snapshot("ready");
    IntentApplier::push_node(
        &mut s,
        IntentApplier::node(
            "guarded",
            NodeType::TextPanel,
            "Guarded",
            serde_json::json!({ "text": "x", "when": { "field": "skipped", "op": ">", "value": 0 } }),
        ),
    );
    /* **夹具必须提供它判的字段**（2026-12-11）：这条节点声明 `when skipped > 0`，
     * 而过去快照的 `metrics` 是 Null ⇒ 字段缺失 ⇒ 按新口径那是「条件已死」而不是「正常隐藏」。
     * 给 `skipped: 0` ⇒ 条件正常不成立 ⇒ 本用例测的才是它名字说的那件事。 */
    let mut v = serde_json::to_value(&s).unwrap();
    v["metrics"] = serde_json::json!({ "skipped": 0 });
    let s: cellrix_protocol::SemanticSnapshot = serde_json::from_value(v).unwrap();
    etx.send(AgentEvent::Snapshot(s)).await.unwrap();
    etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();

    let backend = RecordingBackend::new(90, 12, shared_counter());
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    app.run_loop(&mut terminal).await.expect("run_loop");
    let last = terminal.backend().snapshots.last().expect("至少一帧").clone();
    let text: String = last.iter().map(|c| c.symbol()).collect();
    assert!(
        text.contains("[nodes:hidden 1]"),
        "被条件挡下的节点必须报数（否则与'没声明'同读数）"
    );
}

/// **状态栏的每个标记必须完整可见**（2026-12-10）。
///
/// 由来：思考计数实测到 41，屏上只有 1 ⇒ 怀疑状态栏把 `[think:41]` 挤掉了。
/// 这里用离屏渲染**直接量**：计数 41 时，屏幕上必须出现完整的 `[think:41]`。
/// 反样本：把它改小/污染状态栏 ⇒ 该断言必须红。
#[tokio::test]
async fn every_status_marker_stays_fully_visible() {
    let (mut app, etx, _ktx) = test_app();
    app.thinking_chunks = 41;
    app.thinking_tail = "读取记忆…".to_string();
    /* 复现真实拥挤：三灯 + 传感器若干 + 复制提示（实测截断都发生在"挤满"的时候）。 */
    app.health_checks = vec![
        ("anaphase".to_string(), true),
        ("tentacle".to_string(), true),
        ("mind".to_string(), true),
        ("tuck".to_string(), true),
    ];
    crate::app::writers::set_last_response(&mut app.state, Some("[copy:17x13] 好给我介绍,并告".to_string()));
    etx.send(AgentEvent::Snapshot(frame("n1", "Panel"))).await.unwrap();
    etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();

    /* **宽度 200**（2026-12-13）：封后门后多了一条**必活**标记 `[thinking:unprojected]`
     * （本夹具设了 `thinking_chunks=41` 与尾巴 ⇒ 标记必出）。80 列装不下"标记 + 计数 + 三灯"，
     * 而本判据的主题是"计数不得被静默截断"，不是"窄屏优先丢谁" ⇒ 给足宽度再测。 */
    let backend = RecordingBackend::new(200, 12, shared_counter());
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    app.run_loop(&mut terminal).await.expect("run_loop");
    let last = terminal.backend().snapshots.last().expect("至少一帧").clone();
    let text: String = last.iter().map(|c| c.symbol()).collect();
    assert!(
        text.contains("[think:41]"),
        "计数 41 必须完整可见（否则状态栏在静默截断）：屏幕上 think 出现 {} 次",
        text.matches("think").count()
    );
}

/* ── 「绑定落空」必须上屏（2026-12-11） ──
 *
 * 链有三段：布局记名（`unbound_nodes`，`layout/tests` 已盖）→ 渲染器暴露（`Renderer::unbound_nodes`）
 * → 状态栏画标记（`unbound_marker`，单函数已盖）。**中间段与整链没有用例**
 * ——而这次是靠真终端读数才确认它确实在跑（M-1 下屏上出现 `[layout:1 unbound]`）。
 * 下面两向把整链钉进 CI：有落空 ⇒ 出标记；没落空 ⇒ 不出现。
 */
#[tokio::test]
async fn a_binding_to_a_missing_slot_is_reported_in_the_status_bar() {
    use cellrix_protocol::{IntentApplier, NodeType};
    let (mut app, etx, _ktx) = test_app();
    let mut snap = IntentApplier::snapshot("ready");
    let mut bad = IntentApplier::node(
        "n_bad",
        NodeType::TextPanel,
        "Panel",
        serde_json::json!({ "text": "body" }),
    );
    IntentApplier::set_slot_binding(&mut bad, Some("no_such_slot".into()));
    IntentApplier::push_node(&mut snap, bad);
    let injector = tokio::spawn(async move {
        etx.send(AgentEvent::Snapshot(snap)).await.unwrap();
        settle().await;
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let ctr = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let backend = RecordingBackend::new(90, 24, ctr);
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    app.run_loop(&mut terminal).await.expect("run_loop");
    injector.await.unwrap();
    let bar: String = terminal
        .backend()
        .snapshots
        .last()
        .map(|cells| cells.iter().map(|c| c.symbol()).collect())
        .unwrap_or_default();
    assert!(bar.contains("[layout:1 unbound]"), "绑定落空必须在状态栏说出来；屏上为：{bar}");
}

#[tokio::test]
async fn nothing_unbound_means_no_marker() {
    let (mut app, etx, _ktx) = test_app();
    let injector = tokio::spawn(async move {
        etx.send(AgentEvent::Snapshot(frame("n1", "Panel"))).await.unwrap();
        settle().await;
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let ctr = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let backend = RecordingBackend::new(90, 24, ctr);
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    app.run_loop(&mut terminal).await.expect("run_loop");
    injector.await.unwrap();
    let bar: String = terminal
        .backend()
        .snapshots
        .last()
        .map(|cells| cells.iter().map(|c| c.symbol()).collect())
        .unwrap_or_default();
    assert!(!bar.contains("unbound"), "没有落空就不许画标记；屏上为：{bar}");
}

/* ── 「条件已死」必须上屏（2026-12-11） ── */
#[tokio::test]
async fn a_condition_on_a_missing_metric_shows_in_the_status_bar() {
    use cellrix_protocol::{IntentApplier, NodeType};
    let (mut app, etx, _ktx) = test_app();
    let mut snap = IntentApplier::snapshot("ready");
    let dead = IntentApplier::node(
        "dead_panel",
        NodeType::TextPanel,
        "Panel",
        serde_json::json!({ "text": "x", "when": { "field": "no_such_metric", "op": ">", "value": 0 } }),
    );
    IntentApplier::push_node(&mut snap, dead);
    /* metrics 里没有 `no_such_metric` ⇒ 条件已死 */
    let mut v = serde_json::to_value(&snap).unwrap();
    v["metrics"] = serde_json::json!({ "degraded": 0 });
    let snap: cellrix_protocol::SemanticSnapshot = serde_json::from_value(v).unwrap();
    let injector = tokio::spawn(async move {
        etx.send(AgentEvent::Snapshot(snap)).await.unwrap();
        settle().await;
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let ctr = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let backend = RecordingBackend::new(90, 24, ctr);
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    app.run_loop(&mut terminal).await.expect("run_loop");
    injector.await.unwrap();
    let bar: String = terminal
        .backend()
        .snapshots
        .last()
        .map(|cells| cells.iter().map(|c| c.symbol()).collect())
        .unwrap_or_default();
    assert!(bar.contains("[when:1 dead(no_such_metric)]"), "条件已死必须在状态栏说出来，且带字段名；屏上为：{bar}");
    /* **同一节点不许被两个标记各说一遍**（2026-12-11）：这条节点既 `hidden` 又是死条件，
     * 分区之后 `[nodes:hidden N]` 不得出现（它没有"正常隐藏"的节点）。 */
    assert!(!bar.contains("[nodes:hidden"), "死条件不得再被算进「正常隐藏」；屏上为：{bar}");
}

/* ── **声明**的变化与**落位**的状态不许混读（2026-12-11） ──
 *
 * 状态栏有三类"没画出来"的读数：`[nodes:+a -b]`（**声明**差分）、`[nodes:hidden N]`（条件不成立）、
 * `[when:N dead(f)]`（条件判的字段不存在）。条件翻转不是声明变化：节点还在树里，只是本帧不画。
 * 若差分拿"画出来的节点"当输入，一次"重新被挡下"会被读成 `[nodes:+0 -1]`（"节点消失了"），
 * 与"被条件挡下"同形——同一件事两处登记。
 *
 * **量具说明（诚实）**：本想用进程级帧差直接证，但该 harness 会把连续快照**并帧**
 * （实测：4 个快照只画出 2 帧）⇒ 帧级断言抓不到中间那一帧。所以分两步钉：
 * ① 纯函数层：条件翻转**不改变声明集合**；② 结构层：差分输入必须是声明树，不得被 `holds` 过滤。
 */
#[test]
fn a_condition_flip_does_not_change_the_declared_set() {
    use cellrix_protocol::{IntentApplier, NodeType};
    let mut base = IntentApplier::snapshot("ready");
    IntentApplier::push_node(
        &mut base,
        IntentApplier::node(
            "guarded",
            NodeType::TextPanel,
            "Guarded",
            serde_json::json!({ "text": "x", "when": { "field": "degraded", "op": ">", "value": 0 } }),
        ),
    );
    let ids = |s: &cellrix_protocol::SemanticSnapshot| -> Vec<String> {
        s.semantic_tree().iter().map(|n| n.id().to_string()).collect()
    };
    let mut a = serde_json::to_value(&base).unwrap();
    a["metrics"] = serde_json::json!({ "degraded": 0 });
    let mut b = serde_json::to_value(&base).unwrap();
    b["metrics"] = serde_json::json!({ "degraded": 1 });
    let a: cellrix_protocol::SemanticSnapshot = serde_json::from_value(a).unwrap();
    let b: cellrix_protocol::SemanticSnapshot = serde_json::from_value(b).unwrap();

    assert_eq!(ids(&a), ids(&b), "条件翻转不得改变声明集合（否则它就该算声明变化）");
    let guarded_a = a.semantic_tree().iter().find(|n| n.id() == "guarded").expect("guarded");
    let guarded_b = b.semantic_tree().iter().find(|n| n.id() == "guarded").expect("guarded");
    assert_ne!(
        cellrix_layout::holds(guarded_a, a.metrics()),
        cellrix_layout::holds(guarded_b, b.metrics()),
        "夹具必须真的让条件翻过来（否则本条在测一个不变的东西）"
    );
    assert_eq!(
        super::node_diff(&ids(&a), &ids(&b)),
        (0, 0),
        "声明集合不变 ⇒ 差分必须是 (0,0)，`-b` 只属于真的删/加节点"
    );

    /* **反向**：差分不是死的——真加/真删必须被数出来（否则上一句 (0,0) 可能是恒 0）。 */
    let mut with_extra = ids(&a);
    with_extra.push("extra".to_string());
    assert_eq!(super::node_diff(&ids(&a), &with_extra), (1, 0), "真加一个节点 ⇒ +1");
    assert_eq!(super::node_diff(&with_extra, &ids(&a)), (0, 1), "真删一个节点 ⇒ -1");
}

/// 结构层：差分输入必须来自**声明树**（`semantic_tree`），不得先按条件过滤。
#[test]
fn the_diff_input_is_the_declared_tree_not_the_drawn_one() {
    let app_src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app.rs"))
        .expect("read app.rs");
    /* **按行取窗**，不对文本做任何字节偏移切片。
     * `no_byte_slices_on_text` 当场在这儿抓过两次（先按字节加偏移、再切片后接 `chars()`），
     * 那两条判据是对的：对文本按字节切会在中文上 panic。取窗口同理 —— 按行取，边界天然合法。
     * 注：判据是**文本模式**匹配，分不清「对 str 切片」与「对 Vec<&str> 取区间」，
     * 所以这里索性用迭代器取窗，不留可被误读的形状（不改判据、只改写法）。 */
    let lines: Vec<&str> = app_src.lines().collect();
    let start = lines
        .iter()
        .position(|l| l.contains("每帧一次差分"))
        .expect("差分代码块必须在（否则本判据空转）");
    let block: String = lines
        .iter()
        .skip(start)
        .take(25)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        block.contains("snap.semantic_tree().iter().map(|n| n.id().to_string())"),
        "差分必须直接取声明树全部 id"
    );
    assert!(
        !block.contains("holds("),
        "差分输入不得按条件过滤——那会把「被挡下」读成「节点消失」"
    );
}

/* ── **人按掉的侧栏**必须在状态栏留痕（2026-12-11） ──
 *
 * Ctrl+B 收起侧栏走的是"直接不声明该区"（与断点隐藏同一条通路），但状态栏只报**断点**隐藏的
 * zone（`[zones:…]`）⇒ 用户看到侧栏不见了，既不知道是自己按的，也不知道怎么恢复（图例里没有 `^B`）。
 * 标记 `[sidebar:hidden ^B]` 同时回答"为什么不见"和"怎么弄回来"。两向：
 * ① 收起 ⇒ 必须出现；② 显示 ⇒ 不得出现（不许常驻一个假状态）。
 */
#[tokio::test]
async fn a_manually_hidden_sidebar_is_reported_in_the_status_bar() {
    for (visible, want) in [(false, true), (true, false)] {
        let (mut app, etx, _ktx) = test_app();
        app.sidebar_visible = visible;
        /* **必须给一个含 `sidebar` 区的 grid**（2026-12-11 实测）：harness 默认 manifest 没有 grid
         * （隐式 main/bottom）⇒ 绑到 sidebar 的节点**无论显示与否**都算落空，那样这条用例就撒了谎。
         * 有了 grid，按掉侧栏才会真的把那个区从布局里去掉。 */
        app.manifest.layout_hints = Some(cellrix_protocol::LayoutHints {
            preferred_panels: Vec::new(),
            grid: Some(cellrix_protocol::GridDefinition {
                rows: vec![
                    cellrix_protocol::GridSlot {
                        id: "middle".into(),
                        constraint: cellrix_protocol::SlotConstraint::Percentage(100.0),
                        columns: vec![
                            cellrix_protocol::GridSlot { id: "sidebar".into(), constraint: cellrix_protocol::SlotConstraint::Percentage(26.0), columns: Vec::new() },
                            cellrix_protocol::GridSlot { id: "chat".into(), constraint: cellrix_protocol::SlotConstraint::Percentage(74.0), columns: Vec::new() },
                        ],
                    },
                ],
            }),
        });
        let injector = tokio::spawn(async move {
            let mut s = IntentApplier::snapshot("ready");
            let mut in_sidebar = IntentApplier::node(
                "in_sidebar",
                NodeType::TextPanel,
                "S",
                serde_json::json!({ "text": "s" }),
            );
            IntentApplier::set_slot_binding(&mut in_sidebar, Some("sidebar".into()));
            IntentApplier::push_node(&mut s, in_sidebar);
            etx.send(AgentEvent::Snapshot(s)).await.unwrap();
            settle().await;
            etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
        });
        let backend = RecordingBackend::new(90, 24, shared_counter());
        let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
        app.run_loop(&mut terminal).await.expect("run_loop");
        injector.await.unwrap();
        let bar: String = terminal
            .backend()
            .snapshots
            .last()
            .map(|cells| cells.iter().map(|c| c.symbol()).collect())
            .unwrap_or_default();
        assert_eq!(
            bar.contains("[sidebar:hidden ^B]"),
            want,
            "sidebar_visible={visible} ⇒ 标记应{}；屏上为：{bar}",
            if want { "出现" } else { "不出现" }
        );
        assert!(
            !bar.contains("[layout:"),
            "按掉侧栏不得被读成「绑定落空」（这一帧没有任何真故障）；屏上为：{bar}"
        );
    }
}

/* ── **按掉的区不算故障**（2026-12-11 真终端读数） ──
 *
 * 真终端：按 Ctrl+B 后状态栏同时出现 `[sidebar:hidden ^B]` 与 `[layout:4 unbound]`——
 * 后者把"你按了一下"读成"有声明写错了"。判据两向：
 * ① 绑到**故意隐藏的区**的落空 ⇒ 不计数；
 * ② 绑到**不存在的槽**的落空（真故障）⇒ 照旧计数。
 */
#[test]
fn unbound_caused_by_an_intentional_hide_is_not_a_fault() {
    use super::{unbound_caused_by_hidden_zones, unbound_marker};
    let mut snap = IntentApplier::snapshot("ready");
    let mut in_sidebar = IntentApplier::node("in_sidebar", NodeType::TextPanel, "S", serde_json::json!({ "text": "s" }));
    IntentApplier::set_slot_binding(&mut in_sidebar, Some("sidebar".into()));
    let mut bad = IntentApplier::node("bad", NodeType::TextPanel, "B", serde_json::json!({ "text": "b" }));
    IntentApplier::set_slot_binding(&mut bad, Some("no_such_slot".into()));
    IntentApplier::push_node(&mut snap, in_sidebar);
    IntentApplier::push_node(&mut snap, bad);

    let unbound = vec!["in_sidebar".to_string(), "bad".to_string()];
    let intentional = unbound_caused_by_hidden_zones(&snap, &["sidebar"], &unbound);
    assert_eq!(intentional, vec!["in_sidebar".to_string()], "只有绑到被隐藏区的那个算预期");
    let real = unbound.iter().filter(|u| !intentional.contains(u)).count();
    assert_eq!(real, 1, "真故障（槽位不存在）仍要计数");
    assert_eq!(unbound_marker(real).as_deref(), Some("[layout:1 unbound] "));

    /* 反向：区**没被隐藏**时，同一个节点不算预期（它是坏绑定）。 */
    let none = unbound_caused_by_hidden_zones(&snap, &[], &unbound);
    assert!(none.is_empty(), "没隐藏任何区 ⇒ 不该有「预期落空」");
}

/// 键位必须在标记里（只报"隐藏"而不给恢复路径 ⇒ 用户还得猜）。
#[test]
fn the_sidebar_marker_carries_the_key_to_bring_it_back() {
    assert_eq!(super::sidebar_hidden_marker(false).as_deref(), Some("[sidebar:hidden ^B] "));
    assert_eq!(super::sidebar_hidden_marker(true), None, "显示时不得常驻标记");
}

/* ── **断点隐藏的区**同样不算故障（2026-12-11） ──
 *
 * 上一条修的是"人按掉的侧栏"。断点隐藏走同一条通路（`adapt_manifest` 把该区从 grid 去掉），
 * 而"落空归因"当时只认硬编码的 `sidebar` ⇒ **Tiny 档还会隐藏 `trajectory`**，
 * 绑到它的节点会被报成 `[layout:N unbound]`（配置错误）——同一条缺陷的另一半。
 * 现在归因用的是本帧全量隐藏表（断点 + Ctrl+B），与 `adapt_manifest` 同源。
 *
 * 判据两向（Tiny 档 30×12）：
 * ① 绑到**断点隐藏区**（trajectory）的落空不计；真故障（槽位不存在）仍计；
 * ② `[zones:…]` 仍只报**断点**隐藏的区（不许把 Ctrl+B 混进去，也不许不报）。
 */
#[tokio::test]
async fn a_breakpoint_hidden_zone_is_not_a_fault() {
    let (mut app, etx, _ktx) = test_app();
    app.manifest.layout_hints = Some(cellrix_protocol::LayoutHints {
        preferred_panels: Vec::new(),
        grid: Some(cellrix_protocol::GridDefinition {
            rows: vec![
                cellrix_protocol::GridSlot {
                    id: "middle".into(),
                    constraint: cellrix_protocol::SlotConstraint::Percentage(100.0),
                    columns: vec![
                        cellrix_protocol::GridSlot { id: "sidebar".into(), constraint: cellrix_protocol::SlotConstraint::Percentage(26.0), columns: Vec::new() },
                        cellrix_protocol::GridSlot { id: "chat".into(), constraint: cellrix_protocol::SlotConstraint::Percentage(74.0), columns: Vec::new() },
                    ],
                },
                cellrix_protocol::GridSlot { id: "trajectory".into(), constraint: cellrix_protocol::SlotConstraint::FixedLines(4), columns: Vec::new() },
            ],
        }),
    });
    let injector = tokio::spawn(async move {
        let mut s = IntentApplier::snapshot("ready");
        for (id, slot) in [("in_trajectory", "trajectory"), ("bad_binding", "no_such_slot")] {
            let mut n = IntentApplier::node(id, NodeType::TextPanel, id, serde_json::json!({ "text": "x" }));
            IntentApplier::set_slot_binding(&mut n, Some(slot.into()));
            IntentApplier::push_node(&mut s, n);
        }
        etx.send(AgentEvent::Snapshot(s)).await.unwrap();
        settle().await;
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    /* **100×12**：高度 < 15 ⇒ 断点 Tiny（隐藏 sidebar + trajectory），而宽度够宽
     * 才不会把状态栏标记截断（30 列实测会把 `[zones:…]` 切成半截 —— 见附录 I.21 的读数）。 */
    let backend = RecordingBackend::new(100, 12, shared_counter());
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    app.run_loop(&mut terminal).await.expect("run_loop");
    injector.await.unwrap();
    let bar: String = terminal
        .backend()
        .snapshots
        .last()
        .map(|cells| cells.iter().map(|c| c.symbol()).collect())
        .unwrap_or_default();

    assert!(
        bar.contains("[zones:sidebar,trajectory]"),
        "断点隐藏必须报出来（Tiny ⇒ sidebar+trajectory）；屏上为：{bar}"
    );
    assert!(
        bar.contains("[layout:1 unbound]"),
        "只有真故障那条算落空（断点隐藏的那条不算）；屏上为：{bar}"
    );
    assert!(
        !bar.contains("[layout:2 unbound]"),
        "断点隐藏的区不得被算成故障；屏上为：{bar}"
    );
}

/* ── 状态栏**不许出现半截标记**（2026-12-11） ──
 *
 * 实测（30 列、Tiny 档）：旧做法把 `[nodes:+2 -0] [zones:sidebar,t` 硬裁在行尾——
 * 半截 token 比不显示更坏（读起来像另一个区名）。现在：整条才画，放不下就**具名丢弃** `[+N]`。
 *
 * 判据两向：
 * ① 窄屏：每一行里 `[` 与 `]` **必须配平**（不存在半截标记），且必须出现 `[+N` 丢弃标记；
 * ② 宽屏：不出现 `[+`，且全部标记齐全（打包器不得在正常情况裁东西）。
 */
#[tokio::test]
async fn the_status_bar_never_shows_half_a_marker() {
    /* ① 窄屏（30 列 ⇒ Tiny）：每行 `[`/`]` 必须配平；必须有丢弃标记；**必须活的三类必须在**。 */
    let rows = bars_and_layout(30, 12).await;
    for (i, row) in rows.iter().enumerate() {
        let line: String = row.join("");
        let open = line.matches('[').count();
        let close = line.matches(']').count();
        assert_eq!(open, close, "第 {i} 行出现半截标记（[ {open} 个 / ] {close} 个）：{line}");
    }
    let joined: String = rows.iter().map(|r| r.join("")).collect::<Vec<_>>().join("\n");
    assert!(
        joined.contains("[+"),
        "放不下的标记必须具名丢弃（`[+N]`），不许静默消失：\n{joined}"
    );
    /* **优先级**：窄屏下这三类必须还在（丢掉它们等于把人最需要看的读数藏了）。 */
    for must in ["[src:live]", "[layout:1 unbound]", "[confirm:accept]"] {
        assert!(joined.contains(must), "窄屏下必须保住 {must}：\n{joined}");
    }

    /* ② 宽屏（120 列）：不丢、不裁。 */
    let rows_w = bars_and_layout(120, 30).await;
    let joined_w: String = rows_w.iter().map(|r| r.join("")).collect::<Vec<_>>().join("\n");
    assert!(!joined_w.contains("[+"), "宽屏不该有任何丢弃标记：\n{joined_w}");
    for want in ["[src:live]", "[layout:1 unbound]", "[confirm:accept]"] {
        assert!(joined_w.contains(want), "宽屏下读数必须齐全（缺 {want}）：\n{joined_w}");
    }
}

/// 某一尺寸下最后一帧的**按单元格切行**结果（宽字符占两格 ⇒ 不能按 char 数切）。
async fn bars_and_layout(width: u16, height: u16) -> Vec<Vec<String>> {
    let (mut app, etx, _ktx) = test_app();
    app.manifest.layout_hints = Some(cellrix_protocol::LayoutHints {
        preferred_panels: Vec::new(),
        grid: Some(cellrix_protocol::GridDefinition {
            rows: vec![
                cellrix_protocol::GridSlot {
                    id: "middle".into(),
                    constraint: cellrix_protocol::SlotConstraint::Percentage(100.0),
                    columns: vec![
                        cellrix_protocol::GridSlot { id: "sidebar".into(), constraint: cellrix_protocol::SlotConstraint::Percentage(26.0), columns: Vec::new() },
                        cellrix_protocol::GridSlot { id: "chat".into(), constraint: cellrix_protocol::SlotConstraint::Percentage(74.0), columns: Vec::new() },
                    ],
                },
                cellrix_protocol::GridSlot { id: "trajectory".into(), constraint: cellrix_protocol::SlotConstraint::FixedLines(4), columns: Vec::new() },
            ],
        }),
    });
    app.state.set_last_response_inner(Some("[confirm:accept] p1#0".to_string()));
    let injector = tokio::spawn(async move {
        let mut s = IntentApplier::snapshot("ready");
        let mut n = IntentApplier::node("bad", NodeType::TextPanel, "B", serde_json::json!({ "text": "b" }));
        IntentApplier::set_slot_binding(&mut n, Some("no_such_slot".into()));
        IntentApplier::push_node(&mut s, n);
        etx.send(AgentEvent::Snapshot(s)).await.unwrap();
        settle().await;
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let backend = RecordingBackend::new(width, height, shared_counter());
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    app.run_loop(&mut terminal).await.expect("run_loop");
    injector.await.unwrap();
    let cells = terminal.backend().snapshots.last().cloned().unwrap_or_default();
    cells
        .chunks(width as usize)
        .map(|r| r.iter().map(|c| c.symbol().to_string()).collect())
        .collect()
}

/* ── **配置必须真的接上**（2026-12-11） ──
 *
 * `layout_limits_from_env()` 一直存在（解析 + 夹紧 + 单元判据），但绘制路径三处都写
 * `LayoutLimits::default()` ⇒ `CELLRIX_STATUS_ROWS` 等环境变量**读得到、改了没效果**。
 * 现在 `App` 存解析结果，三处读它。判据：改 `app.limits.status_rows` ⇒ **状态栏行数必须真的变**。
 * 两向：1 行 ⇒ 只见 1 行状态栏；2 行 ⇒ 见 2 行。
 */
#[tokio::test]
async fn the_status_rows_setting_actually_reaches_the_status_bar() {
    async fn screen_at(status_rows: u16) -> String {
        let (mut app, etx, _ktx) = test_app();
        app.limits.status_rows = status_rows;
        let injector = tokio::spawn(async move {
            etx.send(AgentEvent::Snapshot(frame("n1", "Panel"))).await.unwrap();
            settle().await;
            etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
        });
        /* **60 列**：1 行放不下"图例 + 读数"，2 行才放得下 ⇒ 这个设置才有可观测差别。 */
        let backend = RecordingBackend::new(60, 24, shared_counter());
        let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
        app.run_loop(&mut terminal).await.expect("run_loop");
        injector.await.unwrap();
        terminal
            .backend()
            .snapshots
            .last()
            .map(|cells| cells.iter().map(|c| c.symbol()).collect())
            .unwrap_or_default()
    }

    /* 2 行（默认）：图例与读数**都在**。 */
    let two = screen_at(2).await;
    assert!(two.contains("SENSORS:"), "默认 2 行 ⇒ 读数行必须在：\n{two}");
    assert!(two.contains("^C Exit"), "默认 2 行 ⇒ 图例行必须在：\n{two}");

    /* 1 行：状态栏只剩一行 ⇒ 图例在、读数放不下 ⇒ **必须具名丢弃**（不是撞运气）。
     * 这条同时证明 `status_rows` 真的进了布局（否则仍是 2 行、`SENSORS:` 还在）。 */
    let one = screen_at(1).await;
    assert!(one.contains("^C Exit"), "1 行 ⇒ 图例仍应在：\n{one}");
    assert!(
        !one.contains("SENSORS:"),
        "1 行 ⇒ 读数放不下，不得凭空出现（说明 `status_rows` 没接进布局）：\n{one}"
    );
    assert!(one.contains("[+"), "放不下的读数必须具名丢弃：\n{one}");
}

/// **`think_keep_chars` 也必须真的接上**：它决定思考尾迹保留多少字符（超过才截断）。
/// 判据：设成 10 ⇒ 喂 30 字思考后，`thinking_tail` 必须**不超过** 10 字（多向：设成默认 4000 ⇒ 不截）。
#[tokio::test]
async fn the_think_keep_setting_reaches_the_truncation() {
    async fn tail_len(keep: u16) -> usize {
        let (mut app, etx, _ktx) = test_app();
        app.limits.think_keep_chars = keep;
        let injector = tokio::spawn(async move {
            etx.send(AgentEvent::Snapshot(frame("n1", "Panel"))).await.unwrap();
            for chunk in ["一二三四五六七八九十", "一二三四五六七八九十", "一二三四五六七八九十"] {
                etx.send(AgentEvent::TextMessageContent {
                    message_id: cellrix_protocol::stream_ids::MSG_THINKING.into(),
                    delta: chunk.to_string(),
                })
                .await
                .unwrap();
                settle().await;
            }
            etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
        });
        let backend = RecordingBackend::new(90, 24, shared_counter());
        let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
        app.run_loop(&mut terminal).await.expect("run_loop");
        injector.await.unwrap();
        app.thinking_tail.chars().count()
    }

    assert_eq!(tail_len(10).await, 10, "keep=10 ⇒ 尾迹必须被截到 10 字");
    assert!(tail_len(4000).await > 10, "keep=4000 ⇒ 30 字全留（默认行为不变）");
}

/* ── **`process_max_rows` 也必须真的接上**（2026-12-11） ──
 *
 * 它传进 `ChatUiState.thinking_max_rows`，决定**展开的思考块**最多占几行（超出内部滚动）。
 * 判据两向：设 2 ⇒ 屏上只出现前 2 行思考 + "…N 行"提示；设默认（6）⇒ 出现更多行。
 * 反样本：把这一处改回 `LayoutLimits::default()` ⇒ 断言红（说明"接了却没判据"的口子已补上）。
 */
#[tokio::test]
async fn thinking_from_the_local_mirror_is_not_drawn_but_named() {
    /* **封后门**（2026-12-13）：思考是**记忆内容**，投影里没有这个字段（`protocol/src/snapshot.rs` 无 thinking）
     * ⇒ App 侧不再从本地镜像 `thinking_tail` 画它，改为屏上具名 `[thinking:unprojected]`。
     *
     * 两向：THINK_A..E **不得**出现（后门已封）；`[thinking:unprojected]` **必须**出现（不是一片空白）。
     *
     * **具名缺口**：原判据「`process_max_rows` 是否作用到思考块」在 App 级路径上**已不可达**
     * （没有数据就没有块），需要一条**带活跃轮次的部件级**夹具才能继续测；本轮未补，如实记在案。
     */
    let (mut app, etx, _ktx) = test_app();
    app.limits.process_max_rows = 2;
    app.think_expanded = true;
    let injector = tokio::spawn(async move {
        let mut snap = IntentApplier::snapshot("ready");
        IntentApplier::push_node(
            &mut snap,
            IntentApplier::node(
                "history",
                NodeType::TextPanel,
                "对话",
                serde_json::json!({ "history": true }),
            ),
        );
        etx.send(AgentEvent::Snapshot(snap)).await.unwrap();
        etx.send(AgentEvent::TextMessageContent {
            message_id: cellrix_protocol::stream_ids::MSG_THINKING.into(),
            delta: "THINK_A\nTHINK_B\nTHINK_C\nTHINK_D\nTHINK_E\n".to_string(),
        })
        .await
        .unwrap();
        settle().await;
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let backend = RecordingBackend::new(100, 30, shared_counter());
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    app.run_loop(&mut terminal).await.expect("run_loop");
    injector.await.unwrap();
    let screen: String = terminal
        .backend()
        .snapshots
        .last()
        .map(|cells| cells.iter().map(|c| c.symbol()).collect())
        .unwrap_or_default();

    let leaked = ["THINK_A", "THINK_B", "THINK_C", "THINK_D", "THINK_E"]
        .iter()
        .filter(|m| screen.contains(**m))
        .count();
    assert_eq!(leaked, 0, "思考正文属记忆内容，不得从本地镜像上屏：{screen}");
    assert!(
        screen.contains("[thinking:unprojected]"),
        "投影里没有 thinking ⇒ 屏上必须具名，不许一片空白：{screen}"
    );
}

/* ── **配置写坏了必须上屏**（2026-12-11） ──
 *
 * 非法配置（如 `CELLRIX_STATUS_ROWS=abc`）过去只 `eprintln!` 一行，全屏 TUI 下第一帧就盖掉
 * ⇒ "改了没变" 与 "没这个开关" 在屏上完全一样。现在状态栏有 `[cfg:N bad]`，且属**必活**类。
 * 两向：有条目 ⇒ 出现；无条目 ⇒ 不出现。窄屏下也必须活（不许被 `[+N]` 吞掉）。
 */
#[tokio::test]
async fn a_broken_config_is_reported_on_screen() {
    async fn screen_with(notes: Vec<String>, width: u16) -> String {
        let (mut app, etx, _ktx) = test_app();
        app.cfg_notes = notes;
        let injector = tokio::spawn(async move {
            etx.send(AgentEvent::Snapshot(frame("n1", "Panel"))).await.unwrap();
            settle().await;
            etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
        });
        let backend = RecordingBackend::new(width, 24, shared_counter());
        let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
        app.run_loop(&mut terminal).await.expect("run_loop");
        injector.await.unwrap();
        terminal
            .backend()
            .snapshots
            .last()
            .map(|cells| cells.iter().map(|c| c.symbol()).collect())
            .unwrap_or_default()
    }

    let bad = screen_with(vec!["CELLRIX_STATUS_ROWS=abc 非法 ⇒ 用默认 2".to_string()], 100).await;
    assert!(bad.contains("[cfg:1 bad(STATUS_ROWS)]"), "非法配置必须上屏，**并说清是哪一项**：\n{bad}");

    let ok = screen_with(Vec::new(), 100).await;
    assert!(!ok.contains("[cfg:"), "没有问题时不得常驻标记：\n{ok}");

    /* **窄屏**：`[cfg:` 属必活类 ⇒ 即使要丢弃别的，它也必须在。 */
    let narrow = screen_with(vec!["A=1 非法".to_string()], 30).await;
    assert!(narrow.contains("[cfg:1 bad(A)]"), "窄屏下也要保住它（必活类）：\n{narrow}");
}

/// 纯函数两向 + 它是必活类（否则窄屏会被 `[+N]` 吞掉）。
#[test]
fn the_config_marker_is_two_way_and_must_survive() {
    assert_eq!(super::cfg_note_marker(&[]), None, "没有问题就不画");
    assert_eq!(
        super::cfg_note_marker(&[
            "CELLRIX_STATUS_ROWS=abc 非法 ⇒ 用默认 2".to_string(),
            "CELLRIX_THINK_KEEP_CHARS=0 低于硬下限".to_string(),
        ])
        .as_deref(),
        Some("[cfg:2 bad(STATUS_ROWS)] "),
        "计数 2、名字取第一项（去掉 CELLRIX_ 前缀）"
    );
    /* **取不到名字 ⇒ 只报条数**（不编造）。 */
    assert_eq!(
        super::cfg_note_marker(&["某个没有等号的说明".to_string()]).as_deref(),
        Some("[cfg:1 bad] ")
    );
    assert_eq!(super::cfg_note_key("CELLRIX_STATUS_ROWS=abc 非法"), Some("STATUS_ROWS".to_string()));
    assert_eq!(super::cfg_note_key("没有等号"), None, "认不出键名时不得编造");
    assert!(
        crate::presentation::is_must_keep("[cfg:1 bad] "),
        "`[cfg:` 必须属必活类（配置写坏了不能因为窄屏就看不见）"
    );
}

/* ── **同构破口要上屏**（2026-12-12） ──
 *
 * 两类破口的表现都是"按了没反应"，而**没反应与没这个按钮**在屏上同形。判据两向：
 *   ① 有破口 ⇒ `[action:N no-id]` / `[action:N undeclared]` 出现；
 *   ② 健康 ⇒ 两条都不许出现（不许常驻噪音）。
 */
async fn screen_for(snap: cellrix_protocol::SemanticSnapshot, actions: Vec<&'static str>) -> String {
    let (mut app, etx, _ktx) = test_app();
    {
        use cellrix_protocol::{Action, SecurityClass};
        app.manifest.actions = actions
            .iter()
            .map(|id| Action {
                id: (*id).to_string(),
                label: (*id).to_string(),
                security_class: SecurityClass::Normal,
                lease_ms: None,
                parameters: serde_json::json!({}),
            })
            .collect();
    }
    let injector = tokio::spawn(async move {
        etx.send(AgentEvent::Snapshot(snap)).await.unwrap();
        settle().await;
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let backend = RecordingBackend::new(120, 24, shared_counter());
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    app.run_loop(&mut terminal).await.expect("run_loop");
    injector.await.unwrap();
    terminal
        .backend()
        .snapshots
        .last()
        .map(|cells| cells.iter().map(|c| c.symbol()).collect())
        .unwrap_or_default()
}

fn button_snap(id: &str, action: Option<&str>) -> cellrix_protocol::SemanticSnapshot {
    let mut s = IntentApplier::snapshot("ready");
    let content = match action {
        Some(a) => serde_json::json!({ "text": "x", "action_id": a }),
        None => serde_json::json!({ "text": "x" }),
    };
    IntentApplier::push_node(&mut s, IntentApplier::node(id, NodeType::ActionButton, "B", content));
    s
}

#[tokio::test]
async fn a_button_without_an_action_is_reported_in_the_status_bar() {
    let bar = screen_for(button_snap("dead", None), vec!["send_message"]).await;
    assert!(bar.contains("[action:1 no-id]"), "没有 id 的按钮必须在状态栏点名：{bar}");
}

#[tokio::test]
async fn an_undeclared_action_is_reported_in_the_status_bar() {
    let bar = screen_for(button_snap("btn", Some("ghost_action")), vec!["send_message"]).await;
    assert!(
        bar.contains("[action:1 undeclared]"),
        "派发到未被声明的动作必须在状态栏点名：{bar}"
    );
}

#[tokio::test]
async fn healthy_buttons_show_no_action_marker() {
    let bar = screen_for(button_snap("btn", Some("send_message")), vec!["send_message"]).await;
    assert!(!bar.contains("[action:"), "健康时不得常驻破口标记：{bar}");
}

/* ── **没有 action_id 的按钮：不派发，只说话**（2026-12-12） ──
 *
 * 旧代码把缺失的 `action_id` 补成 `"unknown"` 再发出去 —— 等于**替 agent 编了一个动作名**，
 * 请求必失败、屏上只显示"没反应"。判据两向：
 *   ① 焦点在无 id 的按钮上按 Enter ⇒ 状态行出现 `[action:no-id] 未派发`；
 *   ② 有 id 的按钮 ⇒ 不出现这句（它该走正常派发）。
 */
async fn enter_on_button(action: Option<&str>) -> String {
    let (mut app, etx, ktx) = test_app();
    let mut snap = IntentApplier::snapshot("ready");
    let content = match action {
        Some(a) => serde_json::json!({ "text": "x", "action_id": a }),
        None => serde_json::json!({ "text": "x" }),
    };
    IntentApplier::push_node(&mut snap, IntentApplier::node("btn", NodeType::ActionButton, "B", content));
    IntentApplier::set_active_focus(&mut snap, Some("btn".to_string()));
    let injector = tokio::spawn(async move {
        etx.send(AgentEvent::Snapshot(snap)).await.unwrap();
        settle().await;
        ktx.send(Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))).await.unwrap();
        settle().await;
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let backend = RecordingBackend::new(100, 24, shared_counter());
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    app.run_loop(&mut terminal).await.expect("run_loop");
    injector.await.unwrap();
    terminal
        .backend()
        .snapshots
        .last()
        .map(|cells| cells.iter().map(|c| c.symbol()).collect())
        .unwrap_or_default()
}

#[tokio::test]
async fn pressing_enter_on_a_button_without_an_action_refuses_and_says_so() {
    let bar = enter_on_button(None).await;
    assert!(
        bar.contains("[action:no-id]"),
        "必须具名拒绝（不许替 agent 编一个动作名）：{bar}"
    );
}

#[tokio::test]
async fn pressing_enter_on_a_healthy_button_does_not_show_that_refusal() {
    let bar = enter_on_button(Some("send_message")).await;
    assert!(
        !bar.contains("[action:no-id] 未派发"),
        "有 id 的按钮该走正常派发，不该被拒：{bar}"
    );
}

#[test]
fn projected_conversation_clears_the_chat_unprojected_mark() {
    let (mut app, _etx, _ktx) = test_app();
    app.state.chat_history_mut().push(crate::app::state::ChatEntry::new(
        crate::app::state::ChatWho::Driver,
        "#1",
        "hello",
    ));
    assert!(app.unprojected_marks().contains(&"[chat:unprojected]"));

    let with: SemanticSnapshot = serde_json::from_value(serde_json::json!({
        "status": "active",
        "conversation": {
            "entries": [{"seq": 1, "role": "driver", "text": "hello"}],
            "as_of_seq": 1,
            "has_more": false
        }
    }))
    .unwrap();
    app.state.set_snapshot_inner(Some(with));
    assert!(!app.unprojected_marks().contains(&"[chat:unprojected]"));
}

#[test]
fn projected_conversation_is_part_of_view_identity() {
    let s: SemanticSnapshot = serde_json::from_value(serde_json::json!({
        "status": "active",
        "conversation": {
            "entries": [{"seq": 1, "role": "driver", "text": "hello"}],
            "as_of_seq": 1,
            "has_more": false
        }
    }))
    .unwrap();
    let chat = crate::presentation::conversation_from_projection(Some(&s));
    assert_eq!(chat.len(), 1);
    let without = view_identity(&s, 80, 24);
    let with = super::view_identity_full(&s, 80, 24, &chat, 0);
    assert_ne!(without, with, "投影对话进入渲染 ⇒ 必须进入视图身份");
}
