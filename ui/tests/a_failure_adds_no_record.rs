//! **失败不新增、也不留下助手记录**（2026-12-11 · F5 余项）。
//!
//! 旧形态（两处互为因果）：
//! ① `TextMessageStart` 先建一条**空的** Helix 记录再等增量 ⇒ 本轮失败时空气泡留在对话里；
//! ② 「答了没有」按「最后一条是不是 Helix」判 ⇒ 那条空记录被当成
//!    「答案已由事件流提供」，状态行于是说 `[chat:stream] 答案由事件流提供`，而屏幕上没有一个字。
//!
//! **判据两向**：
//!  - 一个字没说 + 失败 ⇒ 记录数不变（不留空气泡），状态行必须报 `✗`；
//!  - 已产出正文 + 可恢复失败 ⇒ 记录保留、正文不动，状态行**中性**（不得出现 `✗`）。
//!
//! 边界（诚实命名）：本文件的**行为**判据守的是 `writers` 这个唯一落点；
//! 「事件循环不许自己建记录」是**结构**判据（读源码），两者合起来才覆盖旧形态的 ①。
//! 只测 `writers` 而不测结构，就无法发现有人在 `app.rs` 里把空记录加回去。

use cellrix_ui::app::state::{AppState, ChatEntry, ChatWho};
use cellrix_ui::app::writers;

fn after_a_driver_turn() -> AppState {
    let mut s = AppState::new("test-agent".to_string());
    writers::push_chat_entry(&mut s, ChatEntry::new(ChatWho::Driver, "12:00", "你好"));
    s
}

fn helix_records(s: &AppState) -> usize {
    s.chat_history().iter().filter(|e| e.who == ChatWho::Helix).count()
}

/* ── ① 流开始但一个字没说 + 失败 ⇒ 不得留下助手记录 ── */
#[test]
fn a_failure_after_an_empty_stream_leaves_no_assistant_record() {
    let mut s = after_a_driver_turn();
    /* 内容路径确实会先建一个「占位」尾（思考/正文/工具到达时需要落点）——
     * 夹具必须走这一步，否则测不到「空记录会被收走」这件事。 */
    writers::ensure_helix_tail(&mut s);
    assert_eq!(helix_records(&s), 1, "夹具必须真的有一条占位记录");
    assert!(s.chat_history().last().unwrap().is_blank(), "占位记录此刻必须是空的");

    writers::record_failure(&mut s, "动作定稿未接线", true);

    assert_eq!(
        helix_records(&s),
        0,
        "一个字都没说 ⇒ 不得留下助手记录：{:?}",
        s.chat_history()
    );
    assert_eq!(s.chat_history().len(), 1, "只有司机那句；空气泡必须收走");
    let status = s.last_response().unwrap_or("");
    assert!(
        status.contains('✗'),
        "没有任何正文产出 ⇒ 必须报错，不得说「答案由事件流提供」：{status}"
    );
}

/* ── ② 已产出正文 + 可恢复失败 ⇒ 记录保留、正文不动、状态中性 ── */
#[test]
fn a_recoverable_failure_after_real_text_keeps_the_record_and_stays_neutral() {
    let mut s = after_a_driver_turn();
    writers::ensure_helix_tail(&mut s);
    writers::append_stream_delta(&mut s, "答案");

    writers::record_failure(&mut s, "动作定稿未接线", true);

    assert_eq!(helix_records(&s), 1, "答了就答了：记录不得被当成空记录收走");
    assert_eq!(s.chat_history().last().unwrap().text(), "答案", "正文一个字符都不许丢");
    let status = s.last_response().unwrap_or("");
    assert!(!status.contains('✗'), "答案来自事件流 ⇒ 状态行不得报错：{status}");
    assert!(status.contains("[chat:stream]"), "必须说明答案来自事件流：{status}");
}

/* ── ③ 只有思考、没有正文 + 可恢复失败 ⇒ 记录留（有内容），但不算「答了」 ── */
#[test]
fn thinking_alone_is_content_but_is_not_an_answer() {
    let mut s = after_a_driver_turn();
    writers::ensure_helix_tail(&mut s);
    writers::append_thinking_delta(&mut s, "先想想");
    assert!(!s.chat_history().last().unwrap().is_blank(), "思考是非空内容");

    writers::record_failure(&mut s, "动作定稿未接线", true);

    assert_eq!(helix_records(&s), 1, "有内容的记录是发生过的事实，不得删");
    let status = s.last_response().unwrap_or("");
    assert!(
        status.contains('✗'),
        "思考不是答案 ⇒ 不得声称「答案由事件流提供」：{status}"
    );
}

/* ── ④ 不可恢复失败：有正文也照旧报错，但记录不动 ── */
#[test]
fn an_unrecoverable_failure_reports_and_keeps_what_was_said() {
    let mut s = after_a_driver_turn();
    writers::ensure_helix_tail(&mut s);
    writers::append_stream_delta(&mut s, "半句");

    writers::record_failure(&mut s, "连不上", false);

    assert_eq!(s.chat_history().last().unwrap().text(), "半句");
    assert!(s.last_response().unwrap_or("").contains('✗'), "不可恢复 ⇒ 必须报错");
}

/* ── ⑤ 结构判据：事件循环不得因为「流开始了」建记录 ── */
#[test]
fn the_event_loop_never_creates_a_record_because_a_stream_started() {
    let ui = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let app = std::fs::read_to_string(ui.join("src/app.rs")).expect("read ui/src/app.rs");
    let handler = std::fs::read_to_string(ui.join("src/app/handler.rs")).expect("read handler.rs");

    /* 正向：内容到达时必须仍有落点（否则下面那条会变成空断言）。
     * **量具自证**（2026-12-11）：这里必须数**调用点**，不能数名字出现次数——
     * 注释里提到 `ensure_helix_tail` 也会被数进去；第一次写时就是这么错的：
     * 删掉正文分支的调用后计数仍是 3（两条调用 + 一行注释），判据仍然绿。 */
    assert!(
        app.matches("ensure_helix_tail(&mut self.state)").count() >= 3,
        "思考/正文/工具三条内容路径都必须能建落点（否则内容会被静默丢弃）"
    );
    /* 反向：事件循环里**不得**直接建记录——建记录只发生在内容到达时。 */
    assert!(
        !app.contains("push_chat_entry"),
        "事件循环不得直接建记录（`TextMessageStart` 曾在此建空记录，失败时变成空气泡）"
    );
    /* 失败落点只有一个：判据只算一次。 */
    assert!(handler.contains("record_failure"), "失败必须走唯一落点 writers::record_failure");
    assert!(
        !handler.contains("failure_status"),
        "状态行的失败判据只许在 writers::record_failure 里算一次（两处各判一套必有分歧）"
    );
}
