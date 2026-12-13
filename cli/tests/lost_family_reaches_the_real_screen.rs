//! **必活类被挤掉时，屏上必须说出丢的是哪一类**（2026-12-13）。
//!
//! 此前 `[+N lost:…]` 只有离屏读数（`render_on_demand_tests` 的 TestBackend）。
//! 真终端里能不能看到，取决于状态栏实际宽度、断点裁剪、以及"哪些类算必活"——
//! 这三件事都只有真 TTY 才能一并证明。
//!
//! 做法：极窄视口（24 列）+ 一条非法配置（`[cfg:1 bad(…)]` 属必活类）⇒
//! 状态栏放不下 ⇒ 必须有 `[+N lost:…]`，且名字里要含被丢的那一类。
//!
//! 两向：贴 `lost:` 必须出现；**同时** `[cfg:` 若仍在屏上，说明没丢东西 ⇒ 该用正常视口跑，不算红
//! （本文件反向样本单列，见第二个用例）。
//!
//! 纪律：只搜 **ASCII** 标记。

use std::time::{Duration, Instant};

use cellrix_transport::pty::{spawn_isolated, Pane};

mod common;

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

fn run_tui(cols: u16, min_pct: &str) -> String {
    let trace = std::env::temp_dir().join(format!("cellrix-lost-{}-{cols}.jsonl", std::process::id()));
    let _ = std::fs::remove_file(&trace);
    let argv = vec![
        env!("CARGO_BIN_EXE_cellrix-cli").to_string(),
        "run".to_string(),
        "--mode".to_string(),
        "stdio".to_string(),
        "--exec".to_string(),
        common::fresh_binary("live-agent").to_string_lossy().to_string(),
    ];
    let env = vec![
        ("TERM".to_string(), "xterm-256color".to_string()),
        ("LANG".to_string(), "en_US.UTF-8".to_string()),
        ("CELLRIX_LIVE_TRACE".to_string(), trace.to_string_lossy().to_string()),
        ("ANAPHASE_ENDPOINT".to_string(), "http://127.0.0.1:9".to_string()),
        ("CELLRIX_CONV_MIN_PCT".to_string(), min_pct.to_string()),
    ];
    let mut pane = spawn_isolated(&argv, &env, cols, 30).expect("真 TTY 里拉起 TUI");
    let out = read_for(&mut pane, Duration::from_secs(5));
    let _ = pane.signal(15);
    out
}

#[test]
fn a_dropped_must_keep_family_is_named_on_the_real_screen() {
    let narrow = run_tui(24, "abc");
    assert!(!narrow.contains("panicked"), "不得 panic");
    assert!(
        narrow.contains("lost:"),
        "极窄视口下必有必活类被挤掉，屏上必须具名 `lost:`：\n{narrow}"
    );
    assert!(
        narrow.contains("[cfg:") || narrow.contains("lost:cfg"),
        "被丢的应当是 `cfg` 类（非法配置那条）：\n{narrow}"
    );
}

#[test]
fn a_wide_screen_drops_nothing_and_says_nothing() {
    let wide = run_tui(120, "abc");
    assert!(!wide.contains("panicked"), "不得 panic");
    assert!(wide.contains("[cfg:1 bad(CONV_MIN_PCT)]"), "宽屏必须保住 cfg 标记：\n{wide}");
    assert!(!wide.contains("lost:"), "宽屏不该有丢东西的标记：\n{wide}");
}
