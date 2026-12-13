//! P3 · 「第 1 个外部 TUI 活在 pane 里且可交互」的真件验证（成文 `对比V12.md:612-641`）。
//!
//! 之前的 P3 只证到 `/bin/sh` 可交互 —— shell 不是 TUI。这里用本机真实全屏编辑器 `nano` 走完整闭环：
//! 进备用屏并画出文件内容 ⇒ 收到按键（Ctrl-X）⇒ 正常退出。
//!
//! 环境：`env -i` + `TERM=xterm-256color`（本机父 shell 的 `TERM=xterm-ghostty` 在 ncurses 下
//! 会让 nano 报 "Incomplete terminfo entry"，这是终端数据库选择问题，不是 pane 的问题）。
//!
//! 反样本：同样拉起 nano，**不发按键** ⇒ 必须仍在等输入（`TimedOut`）。

use std::time::{Duration, Instant};

use cellrix_transport::pty::{spawn_isolated, Pane, WaitOutcome};

fn read_for(pane: &mut Pane, limit: Duration) -> String {
    let deadline = Instant::now() + limit;
    let mut acc = String::new();
    let mut buf = [0u8; 2048];
    while Instant::now() < deadline {
        match pane.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let part = buf.get(..n).unwrap_or(&buf);
                acc.push_str(&String::from_utf8_lossy(part))
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(20))
            }
            Err(_) => break,
        }
    }
    acc
}

/// **等到看见某个标记**（2026-12-12）：固定 3 秒窗口在 CI 上会**假红**——
/// nano 在负载下超过 3 秒才画完，于是判据报"没画出来"，而其实只是慢。
/// 假红与恒红同族（仪器故障）：改成**条件驱动 + 上限**（出现即返回，真挂住仍会在上限处失败），
/// 失败时把"等了多少秒"打出来，便于区分"慢"与"没画"。
fn read_until(pane: &mut Pane, needle: &str, limit: Duration) -> (String, Duration) {
    let start = Instant::now();
    let deadline = start + limit;
    let mut acc = String::new();
    let mut buf = [0u8; 2048];
    while Instant::now() < deadline {
        match pane.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let part = buf.get(..n).unwrap_or(&buf);
                acc.push_str(&String::from_utf8_lossy(part));
                if acc.contains(needle) {
                    break;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(20))
            }
            Err(_) => break,
        }
    }
    (acc, start.elapsed())
}

fn fixture() -> (Vec<String>, Vec<(String, String)>) {
    let p = std::env::temp_dir().join("cellrix-p3-real-tui.txt");
    std::fs::write(&p, "P3_REAL_TUI_MARKER\nline2\nline3\n").unwrap();
    (
        vec!["/usr/bin/nano".to_string(), p.display().to_string()],
        vec![("TERM".to_string(), "xterm-256color".to_string())],
    )
}

#[test]
fn a_real_tui_renders_and_answers_keys() {
    let (argv, env) = fixture();
    let mut pane = spawn_isolated(&argv, &env, 80, 24).expect("spawn nano in pty");

    let (out, waited) = read_until(&mut pane, "P3_REAL_TUI_MARKER", Duration::from_secs(20));
    assert!(
        out.contains("P3_REAL_TUI_MARKER"),
        "真实 TUI 必须把文件内容画出来（等了 {waited:?}）；得到 {out:?}"
    );
    assert!(out.contains("\u{1b}[?1049h"), "真实全屏 TUI 应进入备用屏；得到 {out:?}");

    /* **内容出现 ≠ 可以按键**（2026-12-12 实测）：条件驱动让读取提前返回，
     * 而 nano 此时可能还在初始化、会把先到的按键冲掉。给它一个**静默窗口**再按。 */
    let _settle = read_for(&mut pane, Duration::from_millis(400));
    pane.write_all(&[0x18]).expect("send Ctrl-X");

    match pane.wait_timeout(Duration::from_secs(5)).unwrap() {
        WaitOutcome::Exited(_) => {}
        other => panic!("按下 Ctrl-X 后 nano 应当退出，得到 {other:?}"),
    }
}

#[test]
fn without_a_key_the_tui_keeps_running() {
    let (argv, env) = fixture();
    let mut pane = spawn_isolated(&argv, &env, 80, 24).expect("spawn nano in pty");
    let (out, waited) = read_until(&mut pane, "P3_REAL_TUI_MARKER", Duration::from_secs(20));
    assert!(
        out.contains("P3_REAL_TUI_MARKER"),
        "前提：内容确实画出来了（等了 {waited:?}）；得到 {out:?}"
    );
    assert_eq!(
        pane.wait_timeout(Duration::from_millis(400)).unwrap(),
        WaitOutcome::TimedOut,
        "不发按键 ⇒ 真实 TUI 仍在等输入（与「按 Ctrl-X 就退出」构成可分对）"
    );
}
