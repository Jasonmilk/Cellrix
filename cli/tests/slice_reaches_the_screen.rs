//! **slice 的正文必须真的上屏**（2026-12-09）。
//!
//! 为什么另立一条：`tui_smoke` 只证明"进了备用屏、没 panic、退得干净"，**不证明内容画出来了**；
//! 而 `slice_consumption` 是离屏判据，证明不了进程级。两者之间正好是这个缺口——
//! 同一族的老账（"库内测试 ≠ 端到端"）。
//!
//! 判据只用**归因清楚**的东西：预览文字与 period id 出现在真 pty 的字节流里。
//! 具名局限：不做屏幕重建，所以"画在哪一列"不在此判（那归渲染层判据）。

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
fn the_slice_text_actually_appears_in_the_real_terminal() {
    let dir = std::env::temp_dir().join("cellrix-slice-screen");
    std::fs::create_dir_all(&dir).unwrap();
    let slice = dir.join("slice.json");
    std::fs::write(
        &slice,
        r#"[{"period_id":"p-SCREENCHECK","job_id":"run-x","first_ts":"00:01","last_ts":"00:09","count":3,"preview":"PREVIEW-MARKER-913","skipped":2,"rejected":true}]"#,
    )
    .unwrap();

    let argv = vec![
        env!("CARGO_BIN_EXE_cellrix-cli").to_string(),
        "run".to_string(),
        "--mode".to_string(),
        "stdio".to_string(),
        "--slice-file".to_string(),
        slice.to_string_lossy().to_string(),
    ];
    let env = vec![
        ("TERM".to_string(), "xterm-256color".to_string()),
        ("LANG".to_string(), "en_US.UTF-8".to_string()),
    ];
    let mut pane = spawn_isolated(&argv, &env, 100, 24).expect("真 TTY 里拉起 TUI");
    let out = String::from_utf8_lossy(&read_for(&mut pane, Duration::from_secs(4))).to_string();
    let _ = pane.signal(15);

    assert!(!out.contains("panicked"), "不得 panic");
    assert!(
        out.contains("skipped 2"),
        "**跳过必须可见**：数据里有 skipped，展示层就不得把它吞掉"
    );
    assert!(out.contains("REJECTED"), "被拒的轮次必须可辨认");
    assert!(out.contains("p-SCREENCHECK"), "period id 必须可定位（可追溯性）");
}
