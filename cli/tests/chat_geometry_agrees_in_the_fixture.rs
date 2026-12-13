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

mod common;

/* **2026-12-13 封后门后不可达（具名）**：App 不再从本地镜像 `chat_history` 画记录区
 * ⇒ 夹具链上"一帧 AGREE"永远不会出现（诊断恒为 `SKIP reason=no_messages_in_this_draw`）。
 * 这不是回归：几何规则本身仍在，由**部件级**判据覆盖
 * （`ui/tests/assembly_cost_reading.rs`、`ui/tests/history_text_is_drawn_once.rs` 直接喂 `ChatUiState`）。
 * 要恢复 App 级读数，前提是对话成为**协议事实**（进 `SemanticSnapshot`），届时此判据解除 ignore。 */
#[test]
#[ignore = "封后门后 App 级不可达：记录区不再由本地镜像绘制；几何由部件级判据覆盖"]
fn the_record_geometry_agrees_with_the_reference_on_the_fixture_chain() {
    let argv = vec![
        env!("CARGO_BIN_EXE_cellrix-cli").to_string(),
        "run".to_string(),
        "--mode".to_string(),
        "stdio".to_string(),
        "--exec".to_string(),
        common::fresh_binary("mock-agent").to_string_lossy().to_string(),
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
