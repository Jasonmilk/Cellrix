//! **真机 resize 不得打乱布局**（2026-12-11 · A6）。
//!
//! 纯数学判据在 `layout/tests/proportional_at_any_size.rs`（五尺寸、zone 非零、列宽之和）。
//! 这里验的是**进程级**：连续 resize（SIGWINCH）之后进程仍在画、没有 panic。
//!
//! **具名局限**：字节流不做屏幕重建（`transport::pty` 不解释 VT），
//! 所以"zone 集合不变"由布局判据保证，本测试只保证**进程不崩、仍在输出**。

use std::time::{Duration, Instant};

use cellrix_transport::pty::{spawn_isolated, Pane};

fn read_for(pane: &mut Pane, limit: Duration) -> Vec<u8> {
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
    acc
}

#[test]
fn the_process_survives_a_sequence_of_resizes() {
    let argv = vec![
        env!("CARGO_BIN_EXE_cellrix-cli").to_string(),
        "run".to_string(),
        "--mode".to_string(),
        "stdio".to_string(),
        "--exec".to_string(),
        std::env::var("CARGO_BIN_EXE_live-agent").unwrap_or_else(|_| {
            let exe = std::env::var("CARGO_BIN_EXE_cellrix-cli").expect("cli");
            std::path::Path::new(&exe).with_file_name("live-agent").to_string_lossy().to_string()
        }),
    ];
    let env = vec![
        ("TERM".to_string(), "xterm-256color".to_string()),
        // 上游钉死到死端口：本测试只关心 resize，不依赖网络
        ("ANAPHASE_ENDPOINT".to_string(), "http://127.0.0.1:9".to_string()),
    ];
    let mut pane = spawn_isolated(&argv, &env, 100, 30).expect("真 TTY");
    let first = read_for(&mut pane, Duration::from_secs(3));
    assert!(!first.is_empty(), "首帧必须有输出（否则无从判 仍在画 ）");

    for (w, h) in [(80u16, 24u16), (120, 34), (60, 20), (100, 30)] {
        pane.resize(w, h).expect("resize 必须成功（等于 SIGWINCH）");
        let chunk = read_for(&mut pane, Duration::from_millis(600));
        let text = String::from_utf8_lossy(&chunk);
        assert!(!text.contains("panicked"), "resize 到 {w}x{h} 后 panic");
        assert!(!chunk.is_empty(), "resize 到 {w}x{h} 后仍在重画（应有字节）");
    }
    let _ = pane.signal(15);
}
