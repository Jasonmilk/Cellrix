//! **条件挡下的节点不得出现在真终端里，且必须报数**（2026-12-09）。
//!
//! 为什么必须是进程级：条件的求值与记名都有离屏判据，但"它真的没上屏"只有真 TTY 能证明。
//! 驱动用仓内 `live-agent`（`--exec`），它在快照里发一个 `when: degraded > 0` 的节点，
//! 而 `metrics.degraded = 0` ⇒ 该面板必须**不出现**，状态栏必须出现 `[nodes:hidden 1]`。
//!
//! 两向：标题出现 ⇒ 红（条件没生效）；标记不出现 ⇒ 红（隐藏没人知道）。

use std::time::{Duration, Instant};

use cellrix_transport::pty::{spawn_isolated, Pane};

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
fn a_condition_hidden_panel_is_absent_and_counted_in_a_real_terminal() {
    let dir = std::env::temp_dir().join("cellrix-cond-screen");
    std::fs::create_dir_all(&dir).unwrap();
    let trace = dir.join("trace.jsonl");
    let _ = std::fs::remove_file(&trace);

    let argv = vec![
        env!("CARGO_BIN_EXE_cellrix-cli").to_string(),
        "run".to_string(),
        "--mode".to_string(),
        "stdio".to_string(),
        "--exec".to_string(),
        std::env::var("CARGO_BIN_EXE_live-agent").unwrap_or_else(|_| {
            // 该二进制属别的 crate：用 target 目录里的同级产物（cargo 已先构建）。
            let exe = std::env::var("CARGO_BIN_EXE_cellrix-cli").expect("cli 二进制路径");
            std::path::Path::new(&exe).with_file_name("live-agent").to_string_lossy().to_string()
        }),
    ];
    let env = vec![
        ("TERM".to_string(), "xterm-256color".to_string()),
        ("LANG".to_string(), "en_US.UTF-8".to_string()),
        ("CELLRIX_LIVE_TRACE".to_string(), trace.to_string_lossy().to_string()),
    ];
    let mut pane = spawn_isolated(&argv, &env, 100, 30).expect("真 TTY 里拉起 TUI");
    let out = read_for(&mut pane, Duration::from_secs(5));
    let _ = pane.signal(15);

    assert!(!out.contains("panicked"), "不得 panic");
    assert!(
        !out.contains("GUARDED-PANEL-MARKER"),
        "条件不成立 ⇒ 面板不得上屏（否则条件形同虚设）"
    );
    assert!(
        out.contains("[nodes:hidden 1]"),
        "被挡下的节点必须报数（否则'条件生效'与'没声明'同读数）"
    );
}
