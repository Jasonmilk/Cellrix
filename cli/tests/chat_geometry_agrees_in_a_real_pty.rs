//! **真链端到端**：对话记录的"每消息几何"与参照物必须**对上**（2026-12-11 · 附录 I.6 收口）。
//!
//! 量具 = 应用自己的 `CELLRIX_DEBUG_CHAT=1`：每一帧记录区都会打一行**纯 ASCII**
//! `[chat-geom] verdict=AGREE|SKIP|MISMATCH …`。判据三向：
//!
//! 1. 至少出现**一帧** `AGREE`（没有 ⇒ 本次**未执行**，panic 说明，不静默通过）；
//! 2. **全程不得出现** `MISMATCH`；
//! 3. `AGREE` 那一帧的行数必须 **> 1**，否则"对上"可能只是空记录/单行（空转）。
//!
//! **默认不跑**：`#[ignore]` —— 它需要真链（`live-agent` + anaphase）。
//! 手动：`cargo test -p cellrix-cli --test chat_geometry_agrees_in_a_real_pty -- --ignored`
//!
//! 为什么必须真链：夹具链（`mock-agent`）的 grid **没有** `conversation` 槽，
//! 历史面板根本不会被画 ⇒ 对账口只会说 `SKIP`。这一点是实测出来的（2026-12-11），
//! 所以本文件的绿**只在真链上作数**。
//!
//! 纪律：本文件只在字节流里搜 **ASCII** 标记（`[chat-geom]` / `verdict=`），不搜宽字符。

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

fn live_agent() -> String {
    std::env::var("CARGO_BIN_EXE_live-agent").unwrap_or_else(|_| {
        let exe = std::env::var("CARGO_BIN_EXE_cellrix-cli").expect("cli bin");
        std::path::Path::new(&exe)
            .with_file_name("live-agent")
            .to_string_lossy()
            .to_string()
    })
}

#[test]
#[ignore = "needs the live chain (anaphase + upstream); run with --ignored"]
fn the_record_geometry_agrees_with_the_reference_on_a_real_chain() {
    let argv = vec![
        env!("CARGO_BIN_EXE_cellrix-cli").to_string(),
        "run".to_string(),
        "--mode".to_string(),
        "stdio".to_string(),
        "--exec".to_string(),
        live_agent(),
    ];
    let env = vec![
        ("TERM".to_string(), "xterm-256color".to_string()),
        ("CELLRIX_DEBUG_CHAT".to_string(), "1".to_string()),
    ];
    let mut pane = spawn_isolated(&argv, &env, 90, 34).expect("真 TTY");
    let _warm = read_for(&mut pane, Duration::from_secs(5));

    /* **不点鼠标**（2026-12-11 实测）：TUI 启动即把输入开在对话框上
     * （`snapshot` 子命令读到的 `Focus: cognitive-loop` 是**另一条**路径的初态，
     * 把它当成 TUI 初态会让本用例多一步无意义的点击 —— 实测点了也没改变结果）。 */
    /* 一条**会折行**的长消息：可用宽 ≈ 90 − 前缀 ⇒ 这段必然多行，空转判据（>1 行）才有意义。 */
    let msg = "这条消息刻意写得很长，用来把可用宽度撑满并折行：一二三四五六七八九十，\
               再重复一遍一二三四五六七八九十，再重复一遍一二三四五六七八九十，\
               再重复一遍一二三四五六七八九十，最后请只回复两个字：收到。";
    pane.write_all(msg.as_bytes()).expect("输入");
    pane.write_all(b"\r").expect("发送");
    let out = read_for(&mut pane, Duration::from_secs(28));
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
        "本次**未执行**：一帧 AGREE 都没有（真链没起、焦点没进历史面板、或消息没发出去）\n\
         共 {} 行诊断：{:?}",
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
    assert!(
        rows > 1,
        "对上的那一帧只有 {rows} 行 ⇒ 折行没被覆盖（空转），本绿不算数"
    );
}
