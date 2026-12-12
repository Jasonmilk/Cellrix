//! **条件挡下的节点不得出现在真终端里，且必须报数**（2026-12-09）。
//!
//! 为什么必须是进程级：条件的求值与记名都有离屏判据，但"它真的没上屏"只有真 TTY 能证明。
//! 驱动用仓内 `live-agent`（`--exec`），它在快照里发一个 `when: degraded > 0` 的节点，
//! 而 `metrics.degraded = 0` ⇒ 该面板必须**不出现**，状态栏必须出现 `[nodes:hidden 1]`。
//!
//! 两向：标题出现 ⇒ 红（条件没生效）；标记不出现 ⇒ 红（隐藏没人知道）。

use std::time::{Duration, Instant};

use cellrix_transport::pty::{spawn_isolated, Pane};
use cellrix_transport::screen::screen_text;

mod common;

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
        common::fresh_binary("live-agent").to_string_lossy().to_string(),
    ];
    let env = vec![
        ("TERM".to_string(), "xterm-256color".to_string()),
        ("LANG".to_string(), "en_US.UTF-8".to_string()),
        ("CELLRIX_LIVE_TRACE".to_string(), trace.to_string_lossy().to_string()),
        // 夹具判据必须自断上游：live-agent 现在默认连真 anaphase。
        ("ANAPHASE_ENDPOINT".to_string(), "http://127.0.0.1:9".to_string()),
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
        out.contains("[src:fixture]"),
        "夹具版必须自报身份（否则'在跑哪条链'只能靠推断）"
    );
    assert!(
        out.contains("[nodes:hidden 1]"),
        "被挡下的节点必须报数（否则'条件生效'与'没声明'同读数）"
    );
}

/// **真链版本**（2026-12-09）：同一断言，驱动换成**真 anaphase**。
/// 若 anaphase 不可达，`live-agent` 会回落夹具（并具名）——那时这条测试**不成立**，
/// 所以先探活：不可达 ⇒ 直接跳过并说明（跳过必须被计数，不能静默通过）。
#[test]
fn the_real_chain_hides_the_ecosystem_panel_when_everything_is_up() {
    /* 探活**并探投影面**：`/v1/agent/snapshot` 实测只有 ecosystem/episode/ledger/mode/state，
     * **没有 `semantic_tree`** —— HTTP 侧根本没有 CI-144 投影快照。
     * 所以"真链端到端"当前不可测，这一点必须**具名跳过**，不能静默通过。 */
    let probe = std::process::Command::new("curl")
        .args(["-s", "-m", "3", "http://127.0.0.1:50061/v1/agent/snapshot"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();
    if probe.is_empty() {
        eprintln!("SKIP: anaphase 不可达（127.0.0.1:50061）⇒ 真链判据不成立，未执行");
        return;
    }
    if !probe.contains("semantic_tree") {
        eprintln!(
            "SKIP: HTTP 侧没有 CI-144 投影快照（/v1/agent/snapshot 无 semantic_tree）⇒ 真链判据不可测"
        );
        return;
    }

    let argv = vec![
        env!("CARGO_BIN_EXE_cellrix-cli").to_string(),
        "run".to_string(),
        "--mode".to_string(),
        "stdio".to_string(),
        "--exec".to_string(),
        common::fresh_binary("live-agent").to_string_lossy().to_string(),
    ];
    let env = vec![
        ("TERM".to_string(), "xterm-256color".to_string()),
        ("LANG".to_string(), "en_US.UTF-8".to_string()),
        ("ANAPHASE_ENDPOINT".to_string(), "http://127.0.0.1:50061".to_string()),
        ("RUST_LOG".to_string(), "warn".to_string()),
    ];
    let mut pane = spawn_isolated(&argv, &env, 110, 30).expect("真 TTY");
    let out = read_for(&mut pane, Duration::from_secs(6));
    let _ = pane.signal(15);

    assert!(!out.contains("panicked"), "不得 panic");
    assert!(
        out.contains("[src:live]"),
        "真链版必须自报身份（`[src:live]`）；不再靠'有没有某个节点'推断"
    );
    /* **先证明这一帧来自真链**：`branches` 只在 anaphase 的 `cognitive-loop` 节点里；
     * 夹具没有它 ⇒ 这条断言把"走的是夹具"这种假绿挡在外面。
     * 用内容而不是标题：实测状态树被画成裸 JSON（另一处待修），标题并不上屏。 */
    /* **状态树必须画成树**（2026-12-09）：屏上要有树形前缀，且**不得**出现裸 JSON 键名。 */
    assert!(
        out.contains("├─") || out.contains("└─"),
        "状态树必须画成树形（前缀 ├─ / └─）"
    );
    assert!(
        !out.contains("\"branches\""),
        "状态树不得以裸 JSON 上屏（修复前正是这样）"
    );
    /* **期望值来自真链自己的 metrics**（2026-12-10）：一开始我写死"全绿 ⇒ 必须隐藏"，
     * 结果本机有组件掉线（`ecosystem_down > 0`）⇒ 条件成立、面板出现，判据假红。
     * 现在先读真值再决定断言方向：条件成立 ⇔ 面板出现；条件不成立 ⇔ 面板消失且报数。 */
    let down: i64 = serde_json::from_str::<serde_json::Value>(&probe)
        .ok()
        .and_then(|v| v["projection"]["metrics"]["ecosystem_down"].as_i64())
        .expect("真链 projection.metrics.ecosystem_down 必须可读");
    if down > 0 {
        assert!(out.contains("Ecosystem"), "ecosystem_down={down} ⇒ 生态面板必须出现");
    } else {
        assert!(
            out.contains("[nodes:hidden"),
            "ecosystem_down=0 ⇒ 生态面板必须被 when 挡下并报数"
        );
    }
}

/// **反向（进程级）**：条件**成立**时那个面板必须真的上屏。
///
/// 2026-12-11 之前这条不可能存在：夹具声明了 `when degraded > 0`，却**不提供** `degraded`
/// （metrics 里只有 `fixture: true`）⇒ 条件永远是死的，面板永远不可能出现。
/// 新加的 `[when:N dead(f)]` 标记把这个不一致抓了出来（见 PLAN 附录 I.17），夹具补上 `degraded`，
/// 并给 `CELLRIX_FIXTURE_DEGRADED` 作为"让条件成立"的开关。
#[test]
fn a_condition_that_holds_puts_the_panel_on_screen() {
    let argv = vec![
        env!("CARGO_BIN_EXE_cellrix-cli").to_string(),
        "run".to_string(),
        "--mode".to_string(),
        "stdio".to_string(),
        "--exec".to_string(),
        common::fresh_binary("live-agent").to_string_lossy().to_string(),
    ];
    let env = vec![
        ("TERM".to_string(), "xterm-256color".to_string()),
        ("ANAPHASE_ENDPOINT".to_string(), "http://127.0.0.1:9".to_string()),
        ("CELLRIX_FIXTURE_DEGRADED".to_string(), "1".to_string()),
    ];
    let mut pane = spawn_isolated(&argv, &env, 100, 30).expect("真 TTY 里拉起 TUI");
    let out = read_for(&mut pane, Duration::from_secs(5));
    let _ = pane.signal(15);

    assert!(!out.contains("panicked"), "不得 panic");
    assert!(
        out.contains("GUARDED-PANEL-MARKER"),
        "条件成立 ⇒ 面板必须上屏（否则「条件生效」只在隐藏那一向被证过）"
    );
    assert!(
        !out.contains("[nodes:hidden 1]"),
        "条件成立 ⇒ 不得再报隐藏 1"
    );
}
