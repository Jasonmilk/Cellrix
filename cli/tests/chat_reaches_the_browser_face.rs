//! **S1 的三条判据（判据先行，红为先）** — 2026-12-13。
//!
//! 背景：`grid::rows()` 投影的是 `SemanticSnapshot`，而对话在 `ui::app::state::State::chat_history`（TUI 进程内）
//! ⇒ **今天浏览器看不到对话，不是因为"没接上"，是投影里根本没有这个事实**（`cli/src/serve.rs` 自己构造快照）。
//! owner 已批准方向 S1：在 `run` 里加一个**只读、只在本机、只在本进程**的面读 `chat_history`，零协议改动。
//!
//! 本文件**先于实现**落地，因此三条判据**当前必然红**（`--ignored` 才跑）。红就是本轮的交付物：
//! 它把"什么叫做完"钉死，实现只能照着点亮，不能事后改口径。
//!
//! | # | 判据 | 绿的条件 | 红的样子 |
//! |---|---|---|---|
//! | C1 | **两面同源**：TUI 屏上的每条消息标记 `[msg:N]`，在面返回的正文里**逐一存在**，且条数相同 | 集合相等 | 面里少/多/顺序不同 |
//! | C2 | **开面不干扰生命周期**：开面后 TUI 仍能起、仍能画第一帧、SIGTERM 后**不留监听** | 全部成立 | 起不来 / 无第一帧 / 面残留 |
//! ## 地位：**临时桥**（长期方向 S4）
//!
//! 这扇面读的是 `run` 进程内的 `chat_history`，**不是**协议事实。它能最快让"一个上游、两个只读投影、
//! 同一份事实源"被看见，但它把"对话"留在了 TUI 进程里 ⇒ **是桥，不是地基**。
//!
//! **长期方向 S4**：对话进入 `SemanticSnapshot`，两个只读投影（TUI 网格、`/state`）读同一份快照，
//! 届时这扇面可以直接删掉而行为不变。**触发条件**：出现第二个非 TUI 消费者（导出/审计/第三方/跨进程重放）。
//! S4 的代价与改动面见 `docs/decisions/S4-conversation-into-protocol.md`（一页纸，未实现）。
//!
//! **生命周期（写死，不留解释空间）**
//! - 有效范围：**仅在验证期间**（验证"一个上游、两个只读投影、同一份事实源"这件事能不能成立）；
//! - **拆除条件**：当 **S4 或记忆层**能提供对话事实源时，本面**必须**拆除，不得留作长期面；
//! - 拆除判据：`cli/tests/s1_removal_loses_no_conversation.rs`（**现在红**：长期事实源只在身体里）；
//! - 拆除后预期：TUI 与浏览器都由同一份快照事实渲染，行为不变（这正是 S4 的定义）。
//!
//! 禁止事项：不得在临时桥上再叠功能（搜索/分页/写操作）；要加东西先问"这该不该等 S4"。
//!
//! | C3 | **三态不得互相冒充**：0 条 ⇒ 正文含 `empty=1`；有内容 ⇒ 含 `[msg:1]` 且**不含** `empty=1`；面没开 ⇒ 连接被拒（不得返回空正文） | 三态可分 | 空对话被写成空字符串 / 拒绝被写成"0 条" |
//!
//! 纪律：只搜 **ASCII** 标记；`--ignored` 常驻跑；不掺任何宽字符比较。

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use cellrix_transport::pty::{spawn_isolated, Pane};

mod common;

const PORT_FLAG: &str = "--serve-port";

fn read_for(pane: &mut Pane, limit: Duration) -> String {
    let deadline = Instant::now() + limit;
    let mut acc = Vec::new();
    let mut buf = [0u8; 8192];
    while Instant::now() < deadline {
        match pane.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => acc.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&acc).to_string()
}

/// 起一个**带面**的 TUI：`run --serve-port 0`（0 = 由系统挑端口），从屏上读回实际端口。
fn spawn_with_face() -> (Pane, u16) {
    let trace = std::env::temp_dir().join(format!("cellrix-s1-{}.jsonl", std::process::id()));
    let _ = std::fs::remove_file(&trace);
    let argv = vec![
        env!("CARGO_BIN_EXE_cellrix-cli").to_string(),
        "run".to_string(),
        "--mode".to_string(),
        "stdio".to_string(),
        "--exec".to_string(),
        common::fresh_binary("live-agent").to_string_lossy().to_string(),
        PORT_FLAG.to_string(),
        "0".to_string(),
    ];
    let env = vec![
        ("TERM".to_string(), "xterm-256color".to_string()),
        ("LANG".to_string(), "en_US.UTF-8".to_string()),
        ("CELLRIX_LIVE_TRACE".to_string(), trace.to_string_lossy().to_string()),
        ("ANAPHASE_ENDPOINT".to_string(), "http://127.0.0.1:9".to_string()),
    ];
    let mut pane = spawn_isolated(&argv, &env, 120, 32).expect("真 TTY 里拉起带面的 TUI");
    // 面必须在屏上报出自己实际用的端口（人可见 ⇒ agent 必须能按下）
    let screen = read_for(&mut pane, Duration::from_secs(6));
    let port = screen
        .split("serving=127.0.0.1:")
        .nth(1)
        .and_then(|rest| rest.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|d| d.parse::<u16>().ok())
        .unwrap_or_else(|| panic!("屏上没报出面的端口（`serving=127.0.0.1:<port>`）：\n{screen}"));
    (pane, port)
}

fn get(port: u16, path: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    s.set_read_timeout(Some(Duration::from_secs(3))).ok();
    write!(s, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").ok();
    let mut out = String::new();
    s.read_to_string(&mut out).ok();
    out
}

fn msg_markers(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in text.split("[msg:").skip(1) {
        let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            out.push(format!("[msg:{digits}]"));
        }
    }
    out.sort();
    out.dedup();
    out
}

/// **C1 · 两面同源**：屏上可见的每条消息，面里必须都有；条数必须相同。
#[test]
#[ignore = "S1 未实现：本判据现在必然红，红就是交付物（owner 已批准判据先行）"]
fn c1_every_message_on_the_screen_is_also_in_the_face() {
    let (mut pane, port) = spawn_with_face();
    let screen = read_for(&mut pane, Duration::from_secs(8));
    let on_screen = msg_markers(&screen);
    assert!(
        !on_screen.is_empty(),
        "屏上一条消息标记都没有 ⇒ 判据没被喂到（空转），不是绿：\n{screen}"
    );
    let body = get(port, "/chat");
    let in_face = msg_markers(&body);
    assert_eq!(
        on_screen, in_face,
        "两面必须同源：屏上 {on_screen:?} vs 面里 {in_face:?}"
    );
    let _ = pane.signal(15);
}

/// **C2 · 开面不干扰生命周期**：能起、能画、SIGTERM 后不留监听。
#[test]
#[ignore = "S1 未实现：本判据现在必然红，红就是交付物"]
fn c2_the_face_does_not_disturb_the_tui_lifecycle() {
    let (mut pane, port) = spawn_with_face();
    let screen = read_for(&mut pane, Duration::from_secs(5));
    assert!(!screen.contains("panicked"), "不得 panic：\n{screen}");
    // 面能应答（说明它真的起来了，而不是只打印了一行）
    let body = get(port, "/chat");
    assert!(body.contains("200"), "面应返回 200：{body}");
    let _ = pane.signal(15);
    std::thread::sleep(Duration::from_millis(400));
    // TUI 退出后端口必须不再监听（否则下一个进程会连到旧面，读到旧事实）
    let refused = TcpStream::connect(("127.0.0.1", port)).is_err();
    assert!(refused, "TUI 退出后 {port} 仍在监听 ⇒ 留下了孤儿面");
}

/// **C3 · 三态不得互相冒充**。
#[test]
#[ignore = "S1 未实现：本判据现在必然红，红就是交付物"]
fn c3_empty_and_unreachable_are_different_states() {
    let (mut pane, port) = spawn_with_face();
    let _ = read_for(&mut pane, Duration::from_secs(5));
    // 起步阶段对话为空 ⇒ 必须**具名** empty=1，不得用空字符串冒充
    let body = get(port, "/chat");
    if msg_markers(&body).is_empty() {
        assert!(
            body.contains("empty=1"),
            "0 条时必须具名 `empty=1`（空正文与\"没有对话\"在屏上同形）：{body}"
        );
    }
    let _ = pane.signal(15);
    std::thread::sleep(Duration::from_millis(400));
    // 面没开 ⇒ 连接被拒；**不得**返回空正文（那是把"取不到"写成"0 条"）
    assert!(
        TcpStream::connect(("127.0.0.1", port)).is_err(),
        "面已随 TUI 退出，连接必须被拒（三态里的\"取不到\"）"
    );
}
