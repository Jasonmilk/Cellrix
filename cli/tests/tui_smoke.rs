//! **真 TUI 冒烟**（2026-12-04）：拉起真正的 `cellrix-cli run`，按键，看它活不活、画不画、退得干净不干净。
//!
//! 为什么必须有这条：本会话修掉的十处缺陷里，有一半是「库内测试全绿、真终端里不对」
//! （子进程 stderr 写进备用屏 · 选区高亮不消失 · slice 正文没上屏）。库内测试证明不了进程级行为。
//!
//! 判据只用**能稳定读到且归因清楚**的东西：
//!   · 进/出备用屏（全屏 TUI 的标志）；
//!   · 按键之后**整段还有新字节**（说明它没卡死）；**不归因到具体某个键** ——
//!     实测（2026-12-04）：把 `f3` 从 `keymap.json` 里摘掉后，这串字节照样出现
//!     （`dispatch` 里也有 F3 分支），所以「按下 F3 ⇒ 必定重画」不是这条测试能证明的事；
//!   · 全程不出现 `panicked`；
//!   · 进程自己以 0 退出。
//! 具名局限：**不做屏幕重建**（那要一个终端模拟器）。所以「某个字具体画在哪一列」不在此判，
//! 它由渲染层单测与真 pty 人工读数负责。

use std::io::Read;
use std::time::{Duration, Instant};

use cellrix_transport::pty::{spawn_isolated, Pane, WaitOutcome};

fn read_for(pane: &mut Pane, limit: Duration) -> Vec<u8> {
    let deadline = Instant::now() + limit;
    let mut acc = Vec::new();
    let mut buf = [0u8; 8192];
    while Instant::now() < deadline {
        match pane.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => acc.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(20))
            }
            Err(_) => break,
        }
    }
    acc
}

#[test]
fn the_real_tui_survives_the_keymap_and_exits_cleanly() {
    let bin = env!("CARGO_BIN_EXE_cellrix-cli").to_string();
    let dir = std::env::temp_dir().join("cellrix-tui-smoke");
    std::fs::create_dir_all(&dir).unwrap();
    let slice = dir.join("smoke.json");
    std::fs::write(
        &slice,
        r#"[{"period_id":"p-smoke","job_id":"smoke","first_ts":"00:01","last_ts":"00:09","count":3}]"#,
    )
    .unwrap();

    let argv = vec![
        bin,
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

    let first = read_for(&mut pane, Duration::from_secs(3));
    let first = String::from_utf8_lossy(&first).to_string();
    assert!(
        first.contains("\u{1b}[?1049h"),
        "全屏 TUI 必须进备用屏；前 200 字节：{:?}",
        &first.chars().take(200).collect::<String>()
    );
    assert!(!first.contains("panicked"), "启动阶段不得 panic");

    // F3 = 框选（xterm 编码）
    pane.write_all(b"\x1b[13~").expect("send F3");
    let mut repainted: usize = 0;
    let after_f3 = read_for(&mut pane, Duration::from_secs(2));
    repainted += after_f3.len();
    let after_f3 = String::from_utf8_lossy(&after_f3).to_string();
    assert!(!after_f3.contains("panicked"), "F3 不得 panic");
    assert!(
        !after_f3.contains("RUST_BACKTRACE"),
        "不得出现回溯输出（那是崩溃信号）"
    );

    // Tab 切焦点 + Enter（不应崩）
    pane.write_all(b"\t").expect("send Tab");
    repainted += read_for(&mut pane, Duration::from_millis(700)).len();
    pane.write_all(b"\r").expect("send Enter");
    let after_enter = read_for(&mut pane, Duration::from_millis(900));
    repainted += after_enter.len();
    assert!(
        repainted > 0,
        "三次按键之后一个字节都没有 ⇒ 界面卡死（不归因到具体键，见文件头具名局限）"
    );
    assert!(
        !String::from_utf8_lossy(&after_enter).contains("panicked"),
        "Enter 不得 panic"
    );

    // Ctrl+C 退出
    pane.write_all(b"\x03").expect("send Ctrl+C");
    let tail = read_for(&mut pane, Duration::from_secs(2));
    let tail = String::from_utf8_lossy(&tail).to_string();
    assert!(
        tail.contains("\u{1b}[?1049l"),
        "退出时必须离开备用屏（否则终端留在全屏态）"
    );
    match pane.wait_timeout(Duration::from_secs(5)) {
        Ok(WaitOutcome::Exited(code)) => assert_eq!(code, 0, "Ctrl+C 应干净退出"),
        Ok(other) => panic!("进程未正常结束：{other:?}"),
        Err(e) => panic!("等待退出失败：{e}"),
    }
}
