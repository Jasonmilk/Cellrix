//! **模式行的端到端**：真 pty 起 TUI → 按 Tab → 核对落盘行。
//!
//! 为什么必须端到端：本文件的两个缺陷**单测都抓不到**，它们都在 clap 参数层 ——
//! ① 字段插错位置 ⇒ `--intent-time` 从命令行消失（单测直接调 `set_mode_sink`，绕过 clap）；
//! ② 参数守卫不认识第二个流 ⇒ 只想写模式行也被迫开一个意图流。
//! 教训：**库内测试 ≠ 端到端**（本项目已具名的那条）。
//!
//! 判据（与 `docs/REVIEW-ownership-cut-2026-12-05.md` §9.5 第四档对应）：
//!   ① 注入 `--mode-stream` + `--intent-period` + `--intent-time` ⇒ 两次 Tab ⇒ **恰好 2 行**；
//!   ② 两行的 `period_id` 都是**注入值**（不是 `run-ui`），`seq == [0, 1]`（max+1）；
//!   ③ 模式值随切换变化（`pane` → `tab`）；
//!   ④ 缺 `--intent-period` 时**非零退出并具名报错**（不静默不写）。

use std::io::Read;
use std::path::PathBuf;
use std::process::Command;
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

fn fixture(name: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join("cellrix-mode-e2e");
    std::fs::create_dir_all(&dir).unwrap();
    let slice = dir.join(format!("{name}.slice.json"));
    std::fs::write(
        &slice,
        r#"[{"period_id":"p-e2e","job_id":"e2e","first_ts":"00:01","last_ts":"00:09","count":1}]"#,
    )
    .unwrap();
    let out = dir.join(format!("{name}.mode.jsonl"));
    let _ = std::fs::remove_file(&out);
    (slice, out)
}

#[test]
fn two_tab_presses_write_two_rows_with_the_injected_period() {
    let bin = env!("CARGO_BIN_EXE_cellrix-cli").to_string();
    let (slice, out) = fixture("with-sink");
    let argv = vec![
        bin,
        "run".to_string(),
        "--mode".to_string(),
        "stdio".to_string(),
        "--slice-file".to_string(),
        slice.to_string_lossy().to_string(),
        "--mode-stream".to_string(),
        out.to_string_lossy().to_string(),
        "--intent-period".to_string(),
        "p-e2e".to_string(),
        "--intent-time".to_string(),
        "2026-12-05T00:00:00Z".to_string(),
    ];
    let envv = vec![
        ("TERM".to_string(), "xterm-256color".to_string()),
        ("LANG".to_string(), "en_US.UTF-8".to_string()),
    ];
    let mut pane = spawn_isolated(&argv, &envv, 100, 24).expect("spawn TUI");
    let first = read_for(&mut pane, Duration::from_secs(3));
    assert!(
        String::from_utf8_lossy(&first).contains("\u{1b}[?1049h"),
        "应进入备用屏（说明 TUI 真起来了）"
    );
    pane.write_all(b"\t").expect("tab 1");
    let _ = read_for(&mut pane, Duration::from_millis(600));
    pane.write_all(b"\t").expect("tab 2");
    let _ = read_for(&mut pane, Duration::from_millis(600));
    pane.write_all(b"\x03").expect("ctrl-c");
    let _ = read_for(&mut pane, Duration::from_secs(2));
    match pane.wait_timeout(Duration::from_secs(5)) {
        Ok(WaitOutcome::Exited(_)) | Ok(_) => {}
        Err(e) => panic!("等待退出失败：{e}"),
    }

    let text = std::fs::read_to_string(&out).expect("应落盘");
    let rows: Vec<serde_json::Value> = text
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .collect();
    assert_eq!(rows.len(), 2, "两次 Tab ⇒ 恰好 2 行；实得 {text}");
    for r in &rows {
        assert_eq!(r["type"], "interaction/mode");
        assert_eq!(r["period_id"], "p-e2e", "period 必须是注入值：{r}");
    }
    let seqs: Vec<u64> = rows.iter().map(|r| r["seq"].as_u64().unwrap()).collect();
    assert_eq!(seqs, vec![0, 1], "seq 必须是 max+1（不重号）");
    let modes: Vec<&str> = rows.iter().map(|r| r["data"]["mode"].as_str().unwrap()).collect();
    assert_eq!(modes, vec!["pane", "tab"], "模式值必须随切换变化");
}

#[test]
fn without_a_period_the_run_refuses_by_name() {
    let bin = env!("CARGO_BIN_EXE_cellrix-cli");
    let (slice, out) = fixture("no-period");
    // `--mode-stream` 给了但没给 period ⇒ 必须非零 + 具名，而不是"悄悄不写"
    let out_cmd = Command::new(bin)
        .args([
            "run",
            "--mode",
            "stdio",
            "--slice-file",
            slice.to_string_lossy().as_ref(),
            "--mode-stream",
            out.to_string_lossy().as_ref(),
        ])
        .output()
        .expect("run cli");
    assert!(!out_cmd.status.success(), "缺 period 必须非零退出");
    let err = String::from_utf8_lossy(&out_cmd.stderr);
    assert!(
        err.contains("--intent-period"),
        "错误必须指认缺哪个参数：{err}"
    );
    assert!(!out.exists(), "拒绝时不得创建文件");
}
