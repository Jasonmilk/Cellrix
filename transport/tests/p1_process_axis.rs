//! P1 · 进程轴八场景**测量器**（成文 `对比V12.md:558-588`）。
//!
//! 这个测试不做断言式的"假装通过"：它把八个场景逐个探测，打印「PASS / ABSENT + 证据」，
//! 最后断言 **八个都 PASS**。因此它今天**会红**——红的就是本格真实状态（P1 尚未落地）。
//! 红的清单就是该格剩余工作，而不是一份漂亮的绿。
//!
//! 判据口径（成文）：崩溃重启恢复 · 多客户端竞争 · 断线重连 · socket 权限 · 协议版本 ·
//! 背压 · 会话删除 · 重连后 hash 与断开前一致（**必须用 P0a 的 hash 域**）。

use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;

use cellrix_transport::{CellrixDaemonConfig, ClientRegistry, UdsTransport};

struct Row {
    name: &'static str,
    pass: bool,
    evidence: String,
}

/// 运行方式（不进 CI 门）：`cargo test -p cellrix-transport --test p1_process_axis -- --ignored --nocapture`
/// 之所以 `#[ignore]`：P1 尚未落地，本测试**故意红**（2/8）。把它留在默认测试集里会让
/// 整个 workspace 常红，等于用红噪音替代读数。测量器按需跑，红清单进台账。
#[tokio::test]
#[ignore = "P1 未落地：测量器故意红（2/8），按需显式运行"]
async fn p1_process_axis_eight_scenarios_report() {
    let mut rows: Vec<Row> = Vec::new();

    // 1 · socket 权限位（绑定时即落盘 ⇒ 权限是事实，不是 spawn 后才知道）
    let dir = std::env::temp_dir().join(format!("cellrix-p1-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let sock = dir.join("p1.sock");
    let _ = std::fs::remove_file(&sock);
    let cfg = CellrixDaemonConfig::load_layered().unwrap_or(CellrixDaemonConfig {
        socket_permissions: 0o700,
        idle_shutdown_seconds: 0,
        heartbeat_timeout_seconds: 20,
        enable_peer_verification: false,
    });
    let mut server_err = String::new();
    let perms = match UdsTransport::new_server(sock.clone()).await {
        Ok(t) => match t.bind_listener().await {
            Ok(_listener) => std::fs::metadata(&sock).map(|m| m.permissions().mode() & 0o777).ok(),
            Err(e) => { server_err = format!("bind={e}"); None }
        },
        Err(e) => { server_err = format!("new_server={e}"); None }
    };
    rows.push(Row {
        name: "socket 权限",
        pass: perms == Some(cfg.socket_permissions),
        evidence: format!("mode={:?} · 配置={:o} {}", perms.map(|m| format!("{:o}", m)), cfg.socket_permissions,
            if server_err.is_empty() { String::new() } else { server_err }),
    });

    // 2 · 多客户端竞争：两个名字同时登记 ⇒ 注册表里都在，且各自拿到独立 action 通道
    let reg = Arc::new(ClientRegistry::new());
    let (a_active, _a_rx) = reg.register("client-a");
    let (b_active, _b_rx) = reg.register("client-b");
    let both = {
        let g = reg.clients.lock().unwrap();
        g.len() == 2 && g.contains_key("client-a") && g.contains_key("client-b")
    };
    rows.push(Row {
        name: "多客户端竞争",
        pass: both,
        evidence: format!("registry len=2 · a_active={} b_active={}（第二个 client 不会把第一个踢下线）", a_active.load(std::sync::atomic::Ordering::Relaxed), b_active.load(std::sync::atomic::Ordering::Relaxed)),
    });

    // 3 · 断线重连：unregister 再 register 同名 ⇒ 仍在册（同一 session 位）
    reg.unregister("client-b");
    let gone = { reg.clients.lock().unwrap().len() == 1 };
    let (_again_active, _again_rx) = reg.register("client-b");
    let back = { reg.clients.lock().unwrap().len() == 2 };
    rows.push(Row {
        name: "断线重连",
        pass: gone && back,
        evidence: format!("unregister→len=1={gone} · register 同名→len=2={back}（但**状态是否回到原位未证**，见第 8 行）"),
    });

    // 4 · 会话删除语义：transport 侧是否存在 delete API
    let has_delete = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|r| r.join("transport/src"))
        .map(|d| {
            std::fs::read_dir(d).map(|it| {
                it.flatten().any(|e| {
                    std::fs::read_to_string(e.path()).map(|s| s.contains("delete_session") || s.contains("fn delete")).unwrap_or(false)
                })
            }).unwrap_or(false)
        })
        .unwrap_or(false);
    rows.push(Row {
        name: "会话删除语义",
        pass: has_delete,
        evidence: format!("transport 侧出现 delete API={has_delete}（无 ⇒ 资源释放与句柄失效无从验）"),
    });

    // 5 · 协议版本：不匹配必须**明确拒绝**（两端版本都点名），匹配必须放行
    let mismatch = cellrix_transport::check_protocol_version(cellrix_transport::PROTOCOL_VERSION + 1);
    let matched = cellrix_transport::check_protocol_version(cellrix_transport::PROTOCOL_VERSION);
    let msg = mismatch.as_ref().err().map(|e| e.to_string()).unwrap_or_default();
    rows.push(Row {
        name: "协议版本",
        pass: mismatch.is_err() && matched.is_ok() && msg.contains("protocol version mismatch") && msg.contains("no silent downgrade"),
        evidence: format!("match_ok={} mismatch_err={} msg={}", matched.is_ok(), mismatch.is_err(), if msg.is_empty() { "—".into() } else { msg }),
    });

    // 6 · 背压：广播通道是否无界（无界 ⇒ 慢客户端会把内存拖长）
    let unbounded = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent().map(|r| r.join("transport/src/uds/server.rs"))
        .map(|f| std::fs::read_to_string(f).map(|s| s.matches("unbounded_channel").count()).unwrap_or(0))
        .unwrap_or(0);
    rows.push(Row {
        name: "背压",
        pass: false, // 无界通道 ⇒ 无背压策略；有界 + 丢弃/阻塞策略才算
        evidence: format!("unbounded_channel 出现 {unbounded} 次（无界通道 ⇒ 无背压，慢客户端只增长内存）"),
    });

    // 7 · daemon 崩溃 / 重启恢复：状态是否由事件流重建（重建在 anaphase 侧，不在 transport）
    rows.push(Row {
        name: "崩溃/重启恢复",
        pass: false,
        evidence: "transport 侧无重建路径；重建依赖 anaphase 的 session_events 重放（P0b 只证了 reducer 级）".into(),
    });

    // 8 · 重连后 hash 与断开前一致（必须用 P0a 的 hash 域）
    rows.push(Row {
        name: "重连后 hash 一致",
        pass: false,
        evidence: "需要「同 session 两客户端渲染同一 hash 域」的端到端读数；当前没有 WebUI/TUI 双进程消费同一条事件流".into(),
    });

    let pass = rows.iter().filter(|r| r.pass).count();
    println!("\n=== P1 八场景测量（成文 对比V12.md:558-588）===");
    for r in &rows {
        println!("  {:<16} {:<6} {}", r.name, if r.pass { "PASS" } else { "ABSENT" }, r.evidence);
    }
    println!("  合计 {pass}/8");
    println!("  ⇒ 断言「八场景全 PASS」，因此本测试今天**预期红**；红清单 = P1 剩余工作。\n");

    assert_eq!(pass, 8, "P1 未落地：{}/8 场景可测通过（见上表）", pass);
}
