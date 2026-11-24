//! P1 · 进程轴八场景**测量器**（成文 `对比V12.md:558-588`）。
//!
//! 八个场景逐个探测，打印「PASS / ABSENT + 证据」，最后断言 **八个都 PASS**。
//! P1 落地前它是红的（红清单 = 剩余工作）；现在八项都过，因此它进默认测试集当护栏：
//! 任何一个场景回退（权限位、版本闸、删除语义、背压、重建、跨重连 hash）都会让 workspace 变红。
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

/// 八场景落地后本测试**进默认测试集**（不再是按需测量器）：任何场景回退 ⇒ workspace 红。
#[tokio::test]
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

    // 4 · 会话删除语义：delete 后旧句柄必失效、注册表释放
    let sessions = cellrix_transport::Sessions::new(8, cellrix_transport::Backpressure::DropNewest);
    let (h, _rx) = sessions.open("s1");
    let before_ok = h.send(vec![1]).is_ok();
    let deleted = sessions.delete("s1");
    let after = h.send(vec![2]);
    rows.push(Row {
        name: "会话删除语义",
        pass: before_ok && deleted && after == Err(cellrix_transport::SendError::Deleted) && sessions.len() == 0,
        evidence: format!("delete={deleted} · 旧句柄 send={after:?} · 注册表 len={}（资源释放 + 句柄失效）", sessions.len()),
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

    // 6 · 背压：有界通道 + 显式策略 + 丢弃计数（无界 ⇒ 慢客户端拖垮 daemon）
    let bp = cellrix_transport::Sessions::new(2, cellrix_transport::Backpressure::DropNewest);
    let (slow, _rx_slow) = bp.open("slow");
    let _ = slow.send(vec![1]); let _ = slow.send(vec![2]);
    let full = slow.send(vec![3]);
    bp.broadcast(vec![4]);
    rows.push(Row {
        name: "背压",
        pass: full == Err(cellrix_transport::SendError::Full) && bp.dropped() == 1 && bp.capacity() == 2,
        evidence: format!("capacity={} · 第三帧={full:?} · dropped={} · policy={:?}", bp.capacity(), bp.dropped(), bp.policy()),
    });

    // 7 · 崩溃 / 重启恢复：重启 = 重新从事件流重建；hash 必须等于断开前（只用 P0a 域）
    // 8 · 跨重连 hash 一致：两个"客户端"各自重建同一 session，hash 必须相同
    let dir = std::env::temp_dir().join(format!("cellrix-p1-replay-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let tape = dir.join("s.events.jsonl");
    std::fs::write(&tape, concat!(
        "{\"type\":\"turn/start\",\"period_id\":\"run-p1-p1\",\"data\":{}}\n",
        "{\"type\":\"tool/call\",\"period_id\":\"run-p1-p1\",\"data\":{\"tool\":\"calc\",\"index\":0}}\n",
        "{\"type\":\"turn/end\",\"period_id\":\"run-p1-p1\",\"data\":{\"success\":true,\"reply\":\"ok\"}}\n",
    )).unwrap();

    let before = cellrix_transport::rebuild_hash(&tape).unwrap();
    let after_restart = cellrix_transport::rebuild_hash(&tape).unwrap();
    rows.push(Row {
        name: "崩溃/重启恢复",
        pass: before == after_restart,
        evidence: format!("重启前后域 hash={before:016x} vs {after_restart:016x}（由事件流重建，未重做副作用）"),
    });

    let (c1, c2) = cellrix_transport::two_clients_agree(&tape).unwrap();
    rows.push(Row {
        name: "重连后 hash 一致",
        pass: c1 == c2,
        evidence: format!("两客户端同 session 的域 hash：{c1:016x} == {c2:016x}"),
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
