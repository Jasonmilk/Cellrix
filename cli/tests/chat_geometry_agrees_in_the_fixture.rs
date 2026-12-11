//! **夹具链端到端**：对话记录"每消息几何"与参照物必须对上（2026-12-11 · 附录 I.8）。
//!
//! 与 `chat_geometry_agrees_in_a_real_pty.rs` 的分工：
//! · 那个需要真链（上游模型、anaphase），`#[ignore]`，只在手动跑时作数；
//! · **这个只用在库夹具**（`mock-agent`），确定性、无外部依赖 ⇒ **CI 常跑**。
//!
//! 为什么需要它：在这一版之前，夹具链的 grid **没有** `conversation` 槽，
//! 记录面板根本不会被画 ⇒ 记录区的一切（折行、几何、对账）在 CI 上**零覆盖**，
//! 只能靠人手动跑真链去读。夹具补上记录面板后，本用例把"记录区装配 == 参照物"搬进了 CI。
//!
//! 判据三向（与真链版同构）：
//! 1. 至少一帧 `AGREE`（没有 ⇒ 本次**未执行**，panic，不静默通过）；
//! 2. 全程无 `MISMATCH`；
//! 3. `AGREE` 那一帧行数 > 1（否则"对上"可能只是空记录 ⇒ 空转）。
//!
//! 纪律：只搜 **ASCII** 标记（`[chat-geom]` / `verdict=`），不搜宽字符。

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

fn mock_agent() -> String {
    let exe = std::path::PathBuf::from(env!("CARGO_BIN_EXE_cellrix-cli"));
    let agent = exe.with_file_name("mock-agent");
    /* **失效也要重编**（2026-12-11 实测的假绿）：单目标 `cargo test` **不会**重建 `mock-agent`，
     * 于是改完夹具源码跑测试，跑的仍是**旧二进制** —— 一次真变异因此报绿。
     * 现在：不存在 **或** 源码比二进制新 ⇒ 编一次。 */
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../mock-agent/src/main.rs");
    let stale = match (std::fs::metadata(&agent), std::fs::metadata(&src)) {
        (Ok(bin), Ok(src_meta)) => match (src_meta.modified(), bin.modified()) {
            (Ok(s), Ok(b)) => s > b,
            _ => true,
        },
        _ => true,
    };
    if stale {
        let ok = std::process::Command::new(env!("CARGO"))
            .args(["build", "-q", "-p", "mock-agent"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        assert!(ok && agent.exists(), "无法构建 mock-agent ⇒ 本用例**未执行**");
    }
    agent.to_string_lossy().to_string()
}

#[test]
fn the_record_geometry_agrees_with_the_reference_on_the_fixture_chain() {
    let argv = vec![
        env!("CARGO_BIN_EXE_cellrix-cli").to_string(),
        "run".to_string(),
        "--mode".to_string(),
        "stdio".to_string(),
        "--exec".to_string(),
        mock_agent(),
    ];
    let env = vec![
        ("TERM".to_string(), "xterm-256color".to_string()),
        ("CELLRIX_DEBUG_CHAT".to_string(), "1".to_string()),
        /* 400 字的长回答 ⇒ 必然折行，判据 3（>1 行）才有意义。 */
        ("MOCK_LONG".to_string(), "1".to_string()),
    ];
    let mut pane = spawn_isolated(&argv, &env, 120, 34).expect("真 TTY");
    let _warm = read_for(&mut pane, Duration::from_secs(4));

    /* 夹具动作走事件流：发一句 ⇒ 事件流推回长回答（含两个工具块）。 */
    pane.write_all(b"hi\r").expect("发送");
    let out = read_for(&mut pane, Duration::from_secs(8));
    let _ = pane.signal(15);

    let lines: Vec<&str> = out
        .lines()
        .filter(|l| l.contains("[chat-geom]"))
        .map(|l| &l[l.find("[chat-geom]").unwrap()..])
        .collect();

    let agrees: Vec<&&str> = lines.iter().filter(|l| l.contains("verdict=AGREE")).collect();
    /* **先判 MISMATCH 再判"有没有 AGREE"**（2026-12-11 实测的次序错误）：
     * 反过来的话，一次真正的几何不一致会被读成"本次未执行"，把红说成没跑。 */
    assert!(
        !lines.iter().any(|l| l.contains("verdict=MISMATCH")),
        "装配侧几何与参照物对不上：{:?}",
        lines.iter().filter(|l| l.contains("MISMATCH")).collect::<Vec<_>>()
    );
    assert!(
        !agrees.is_empty(),
        "本次**未执行**：一帧 AGREE 都没有（记录面板没画、或消息没发出去）\n共 {} 行诊断：{:?}",
        lines.len(),
        lines.iter().take(4).collect::<Vec<_>>()
    );
    let rows: u16 = agrees
        .iter()
        .filter_map(|l| {
            l.split("rows=")
                .nth(1)
                .and_then(|r| r.split_whitespace().next())
                .and_then(|r| r.trim().parse().ok())
        })
        .max()
        .unwrap_or(0);
    assert!(rows > 1, "对上的那一帧只有 {rows} 行 ⇒ 折行没被覆盖（空转），本绿不算数");
}
