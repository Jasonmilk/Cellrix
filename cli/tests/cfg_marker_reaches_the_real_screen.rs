//! **非法配置必须在真终端上被看见**（2026-12-13）。
//!
//! 由来：`[cfg:N bad(KEY)]` 此前**只有离屏判据**（`render_on_demand_tests` 的 TestBackend）。
//! 离屏绿不等于屏上有：状态栏高亮/裁剪/断点都在真链上决定它活着没有。本文件补真 TTY 读数。
//!
//! 两向：
//! 1. 配置写坏 ⇒ 屏上必须出现 `[cfg:1 bad(CONV_MIN_PCT)]`（名字带出来，用户不用翻 stderr）；
//! 2. 配置正常 ⇒ 屏上**不得**出现 `[cfg:`（否则这个标记变成常驻噪声，等于没有）。
//!
//! 纪律：只搜 **ASCII** 标记，不搜宽字符（见 `no_cjk_grep_in_terminal_assertions`）。

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use cellrix_transport::pty::{spawn_isolated, Pane};

mod common;

static TRACE_SEQ: AtomicU64 = AtomicU64::new(0);

fn read_until_contains(pane: &mut Pane, needle: &str, limit: Duration) -> String {
    let deadline = Instant::now() + limit;
    let mut acc = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        match pane.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                acc.extend_from_slice(&buf[..n]);
                if String::from_utf8_lossy(&acc).contains(needle) {
                    break;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => break,
        }
        if Instant::now() >= deadline {
            break;
        }
    }
    String::from_utf8_lossy(&acc).to_string()
}

/// Keep draining for a short, bounded settle window after the target screen
/// content has appeared (catches late status-bar updates without relying on
/// a fixed "everything must finish in 5s" startup budget).
fn drain_for(pane: &mut Pane, limit: Duration) -> String {
    let deadline = Instant::now() + limit;
    let mut acc = Vec::new();
    let mut buf = [0u8; 8192];
    while Instant::now() < deadline {
        match pane.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => acc.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&acc).to_string()
}

extern "C" {
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
}

const WNOHANG: i32 = 1;

/// Signal the pane, keep draining the PTY (a TUI that cannot flush its output
/// buffer can wedge during exit), and reap with a bounded WNOHANG loop.
fn stop_and_reap(pane: &mut Pane) {
    let _ = pane.signal(15);
    let mut status: i32 = 0;
    let mut deadline = Instant::now() + Duration::from_secs(5);
    let mut killed = false;
    let mut buf = [0u8; 8192];
    loop {
        loop {
            match pane.read(&mut buf) {
                Ok(0) => break,
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
        let pid = pane.pid();
        let rc = unsafe { waitpid(pid, &mut status, WNOHANG) };
        if rc == pid || rc < 0 {
            break;
        }
        if Instant::now() >= deadline {
            if !killed {
                let _ = pane.signal(9);
                killed = true;
                deadline = Instant::now() + Duration::from_secs(5);
            } else {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn run_tui(extra_env: &[(&str, String)], wait_marker: Option<&str>) -> String {
    let trace = std::env::temp_dir().join(format!(
        "cellrix-cfg-{}-{}-{}.jsonl",
        std::process::id(),
        TRACE_SEQ.fetch_add(1, Ordering::Relaxed),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_file(&trace);
    let argv = vec![
        env!("CARGO_BIN_EXE_cellrix-cli").to_string(),
        "run".to_string(),
        "--mode".to_string(),
        "stdio".to_string(),
        "--exec".to_string(),
        common::fresh_binary("live-agent").to_string_lossy().to_string(),
    ];
    let mut env = vec![
        ("TERM".to_string(), "xterm-256color".to_string()),
        ("LANG".to_string(), "en_US.UTF-8".to_string()),
        ("CELLRIX_LIVE_TRACE".to_string(), trace.to_string_lossy().to_string()),
        // 自断上游：live-agent 默认会连真 anaphase。
        ("ANAPHASE_ENDPOINT".to_string(), "http://127.0.0.1:9".to_string()),
    ];
    for (k, v) in extra_env {
        env.push((k.to_string(), v.clone()));
    }
    let mut pane = spawn_isolated(&argv, &env, 120, 32).expect("真 TTY 里拉起 TUI");
    let out = match wait_marker {
        Some(marker) => read_until_contains(&mut pane, marker, Duration::from_secs(20)),
        None => {
            // "Exit" is part of the initial key-hint footer rendered together
            // with the status bar; wait for it (bounded) rather than a fixed 5s.
            let mut screen = read_until_contains(&mut pane, "Exit", Duration::from_secs(20));
            screen.push_str(&drain_for(&mut pane, Duration::from_millis(400)));
            screen
        }
    };
    stop_and_reap(&mut pane);
    let _ = std::fs::remove_file(&trace);
    out
}

#[test]
fn a_broken_config_is_visible_on_the_real_screen() {
    let bad = run_tui(
        &[("CELLRIX_CONV_MIN_PCT", "abc".to_string())],
        Some("[cfg:1 bad(CONV_MIN_PCT)]"),
    );
    assert!(!bad.is_empty(), "TUI 在 20s 内没有任何屏幕输出");
    assert!(!bad.contains("panicked"), "不得 panic");
    assert!(
        bad.contains("[cfg:1 bad(CONV_MIN_PCT)]"),
        "非法配置必须在真终端上出现，且带出是哪一项：\n{bad}"
    );
}

#[test]
fn a_sane_config_leaves_no_marker_on_the_real_screen() {
    let ok = run_tui(&[("CELLRIX_CONV_MIN_PCT", "40".to_string())], None);
    assert!(!ok.is_empty(), "TUI 在 20s 内没有任何屏幕输出");
    assert!(!ok.contains("panicked"), "不得 panic");
    assert!(
        !ok.contains("[cfg:"),
        "配置正常时不得常驻标记（常驻就等于没有）：\n{ok}"
    );
}
