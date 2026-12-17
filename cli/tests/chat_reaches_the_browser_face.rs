//! **同构判据（2026-12-17 改版）**：TUI 与原生 Web 的 `/api/state` 消费同一份
//! `SemanticSnapshot.conversation`。
//!
//! 旧 S1 的 `/chat` + `--serve-port` 随 `after-helixmind-lands` 拆除，旧 C1/C2/C3 不能
//! 只删 `#[ignore]`。这里保留“两个面看同一份事实”的问题，改用当下真实入口：
//! `cellrix-cli serve` 的 `GET /api/state`，与 `cellrix-cli run` 的 TUI。
//!
//! 判据：同一 `mock-agent`（`MOCK_CONVERSATION=1` 提供协议级 conversation）下，
//! 两个面上都出现相同的两条投影消息；不要求像素/布局相同（同构 ≠ 同形）。
//! 固定标记避免把“hi”这样的普通字样当证据。

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use cellrix_transport::pty::{spawn_isolated, Pane};

mod common;

struct KillOnDrop(Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn get(port: u16, path: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    s.set_read_timeout(Some(Duration::from_secs(3))).ok();
    write!(s, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").ok();
    let mut out = String::new();
    s.read_to_string(&mut out).ok();
    out
}

/// 起一个当前真实入口的 serve 面；读它自己报出的端口。
fn spawn_serve() -> (KillOnDrop, u16) {
    let agent = common::fresh_binary("mock-agent");
    let mut child = Command::new(env!("CARGO_BIN_EXE_cellrix-cli"))
        .args([
            "serve",
            "--mode",
            "stdio",
            "--exec",
            agent.to_string_lossy().as_ref(),
            "--bind",
            "127.0.0.1:0",
        ])
        .env("MOCK_CONVERSATION", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn serve");
    let mut line = String::new();
    BufReader::new(child.stdout.take().expect("stdout"))
        .read_line(&mut line)
        .expect("read ready line");
    let port: u16 = line
        .rsplit_once(':')
        .and_then(|(_, rest)| rest.split('/').next())
        .and_then(|p| p.parse().ok())
        .unwrap_or_else(|| panic!("serve 未报出端口：{line}"));
    (KillOnDrop(child), port)
}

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

#[test]
fn projected_conversation_is_on_the_tui_and_the_web_face_from_the_same_snapshot() {
    let (_serve, port) = spawn_serve();
    let body = get(port, "/api/state");
    let json_part = body.split("\r\n\r\n").nth(1).unwrap_or(&body);
    let v: serde_json::Value = serde_json::from_str(json_part.trim()).expect("JSON");
    assert_eq!(v["messages"]["unprojected"], serde_json::json!(false), "{v}");
    let items = v["messages"]["items"].as_array().expect("messages.items");
    assert_eq!(items.len(), 2, "应读回两条协议级对话：{v}");
    assert_eq!(items[0]["text"], serde_json::json!("PROJECTION_ONE_OK"), "{v}");
    assert_eq!(
        items[1]["text"],
        serde_json::json!(format!("PROJECTION_TWO_OK {} ", "L".repeat(400))),
        "{v}"
    );

    let agent = common::fresh_binary("mock-agent");
    let argv = vec![
        env!("CARGO_BIN_EXE_cellrix-cli").to_string(),
        "run".to_string(),
        "--mode".to_string(),
        "stdio".to_string(),
        "--exec".to_string(),
        agent.to_string_lossy().to_string(),
    ];
    let env = vec![
        ("TERM".to_string(), "xterm-256color".to_string()),
        ("LANG".to_string(), "en_US.UTF-8".to_string()),
        ("MOCK_CONVERSATION".to_string(), "1".to_string()),
    ];
    let mut pane = spawn_isolated(&argv, &env, 120, 32).expect("真 TTY");
    let screen = read_for(&mut pane, Duration::from_secs(8));
    assert!(
        screen.contains("PROJECTION_ONE_OK"),
        "TUI 同源投影里缺少第一条消息：\n{screen}"
    );
    assert!(
        screen.contains("PROJECTION_TWO_OK"),
        "TUI 同源投影里缺少第二条消息：\n{screen}"
    );
}
