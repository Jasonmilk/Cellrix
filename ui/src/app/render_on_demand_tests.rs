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
 *  · `ktx` 全程存活、**禁止 drop**（drop 它不会终止循环，只会每轮空转）；
 *    终止只用 `drop(etx)` ⇒ `event_rx.recv() == None ⇒ break`。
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
        transport: Box::new(NullTransport),
        renderer: crate::Renderer::new(),
        event_rx: erx,
        key_rx: krx,
        state: super::AppState::new("test".into()),
        req_map: Arc::new(Mutex::new(
            HashMap::<String, tokio::sync::oneshot::Sender<cellrix_protocol::ActionResponse>>::new(),
        )),
        key_map: super::KeyMap::default(),
        keymap_data: crate::keymap::KeyMap::default_map(),
        interaction_mode: cellrix_protocol::InteractionMode::Normal,
        mode_events_path: None,
        mode_seq: 0,
        heartbeat_timeout: std::time::Duration::from_secs(600),
        cockpit_rx: None,
        prove_track_rx: None,
    };
    (app, etx, ktx)
}

async fn run_until_closed(app: &mut super::App, w: u16, h: u16) -> usize {
    let backend = RecordingBackend::new(w, h, Arc::new(std::sync::atomic::AtomicUsize::new(0)));
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    app.run_loop(&mut terminal).await.expect("run_loop");
    terminal.backend().draws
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

/// 等到后台共享计数到达 `n`（带超时），再关事件流。
async fn wait_draws(c: &Arc<std::sync::atomic::AtomicUsize>, n: usize) {
    for _ in 0..200 {
        if c.load(std::sync::atomic::Ordering::SeqCst) >= n {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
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
    let draws = run_until_closed(&mut app, 60, 12).await;
    assert_eq!(draws, 2, "首帧 + 内容变 = 2；同内容重发不得多画（实得 {draws}）");
}

/// ② 鼠标事件必须多画一帧（注入侧独立任务：按时间顺序投递，终态用有序 closed 事件）
#[tokio::test]
async fn main_loop_mouse_triggers_draw() {
    let baseline = {
        let (mut app, etx, _ktx) = test_app();
        etx.send(AgentEvent::Snapshot(frame("n1", "Panel"))).await.unwrap();
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
        run_until_closed(&mut app, 60, 12).await
    };
    let (mut app, etx, ktx) = test_app();
    let injector = tokio::spawn(async move {
        etx.send(AgentEvent::Snapshot(frame("n1", "Panel"))).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(60)).await;
        ktx.send(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column: 1,
            row: 1,
            modifiers: KeyModifiers::NONE,
        }))
        .await
        .unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(60)).await;
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let with_mouse = run_until_closed(&mut app, 60, 12).await;
    injector.await.unwrap();
    assert!(with_mouse > baseline, "鼠标必须多画（baseline={baseline}, mouse={with_mouse}）");
}

/// ③ 键盘事件必须多画一帧
#[tokio::test]
async fn main_loop_key_triggers_draw() {
    let (mut app, etx, ktx) = test_app();
    let injector = tokio::spawn(async move {
        etx.send(AgentEvent::Snapshot(frame("n1", "Panel"))).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(60)).await;
        ktx.send(Event::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE))).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(60)).await;
        etx.send(AgentEvent::StreamError("Transport stream closed".into())).await.unwrap();
    });
    let draws = run_until_closed(&mut app, 60, 12).await;
    injector.await.unwrap();
    assert!(draws >= 2, "首帧 + 键 ≥ 2（实得 {draws}）");
}

