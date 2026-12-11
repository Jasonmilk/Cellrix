//! **选中行在真终端里"整行同色 + 有 ▶"**（2026-12-11 · A4 端到端判据）。
//!
//! 量具 = 应用自己的 `CELLRIX_DUMP_STYLES`（打印会话面板每行的 `bg_kinds/uniform/arrow`）。
//! 判据：点击会话行之后，**存在一行** `uniform=true && arrow=true`；且**只有一行** arrow。
//!
//! **默认不跑**：`#[ignore]` —— 它需要真链（有会话节点的快照）。
//! 手动跑：`cargo test -p cellrix-cli --test selected_row_is_uniform_and_marked -- --ignored`。
//! 若跑了但本机没有会话节点 ⇒ **panic 说明"未执行"**（红），**不静默通过**。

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
#[ignore = "needs a live chain that has session nodes; run with --ignored"]
fn the_clicked_row_is_uniform_and_carries_the_marker() {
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
        ("CELLRIX_DUMP_STYLES".to_string(), "1".to_string()),
    ];
    let mut pane = spawn_isolated(&argv, &env, 120, 34).expect("真 TTY");
    let _warm = read_for(&mut pane, Duration::from_secs(4));

    // 会话面板第一行内容（矩形起点 ≈ 侧栏顶部下方）
    pane.write_all(b"\x1b[<0;8;10M").expect("点击会话行");
    let out = read_for(&mut pane, Duration::from_secs(2));
    let _ = pane.signal(15);

    let rows: Vec<&str> = out.lines().filter(|l| l.contains("[styles]")).collect();
    assert!(
        !rows.is_empty(),
        "本机没有会话节点（[styles] 无输出）：本次**未执行**，不得算通过"
    );
    let marked: Vec<&&str> = rows.iter().filter(|l| l.contains("arrow=true")).collect();
    assert_eq!(marked.len(), 1, "必须**恰好一行**带 ▶（实得 {}）", marked.len());
    assert!(
        marked[0].contains("uniform=true"),
        "选中行必须整行同色（uniform=true）：{}",
        marked[0]
    );
}
