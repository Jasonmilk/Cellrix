//! **未知事件类型必须让流终止，并且两条 channel 都收到 Err**（S1 判据 ②③）。
//!
//! 判据本体在 `docs/PLAN-interactive-surface.md` §3 S1。三条缺一即假绿：
//!   ① 具名错误（协议层：`protocol/tests/unknown_event_tag.rs` 已钉）；
//!   ② 之后**不再有新事件**（流终止，不是"跳过继续"）；
//!   ③ **`event_tx` 与 `response_tx` 都收到 Err** —— 只发一条会让 `send_action` 掉进 `timeout` 兜底，
//!      把时间轴重新拉进信号路径（`stdio.rs` 的 5 s 兜底）。
//!
//! 做法：真起一个 `/bin/sh` 子进程，用 `printf` 打出**手搓的 CIB 帧**（握手行 → manifest 帧 →
//! 合法 heartbeat 帧 → **未知 tag 帧**），然后由它与真实 `StdioTransport` 对撞。
//! 因此这不是"模拟 reader"，是真的走 `connect()` + 后台 reader 线程。

use tokio_stream::StreamExt;
use std::time::{Duration, Instant};

use cellrix_protocol::{Action, ActionRequest, AgentEvent, CapabilityManifest};
use cellrix_transport::{CapTransport, StdioTransport};

/// 把一段二进制写成 shell `printf` 的八进制转义（子进程只依赖 /bin/sh 的 printf）。
fn octal_escaped(bytes: &[u8]) -> String {
    let mut out = String::new();
    for b in bytes {
        out.push_str(&format!("\\{:03o}", b));
    }
    out
}

fn frame(payload: &[u8]) -> Vec<u8> {
    let mut v = (payload.len() as u32).to_le_bytes().to_vec();
    v.extend_from_slice(payload);
    v
}

fn manifest() -> CapabilityManifest {
    CapabilityManifest {
        agent_name: "unknown-tag-probe".into(),
        version: "0".into(),
        actions: vec![Action {
            id: "noop".into(),
            label: "noop".into(),
            security_class: cellrix_protocol::SecurityClass::Normal,
            lease_ms: None,
            parameters: serde_json::json!({}),
        }],
        layout_hints: None,
    }
}

#[tokio::test]
async fn an_unknown_tag_ends_the_stream_and_wakes_a_pending_request() {
    // ① 子进程要写的字节：握手行 + manifest 帧 + heartbeat 帧 + 未知 tag 帧
    let handshake = b"CIB/1.0 MSGPACK\n".to_vec();
    let manifest_frame = frame(&rmp_serde::to_vec(&AgentEvent::Manifest(manifest())).unwrap());
    let heartbeat_frame = frame(&rmp_serde::to_vec(&AgentEvent::Heartbeat { epoch: 7 }).unwrap());
    // 未知 tag：手工拼一个 msgpack map {"event": "run_started"}（AgentEvent 里没有这个变体）
    // 未知 tag 取"明确不映射"的 `state_delta`（`run_started` 在 v2 已成为已知变体）
    let unknown_payload = rmp_serde::to_vec(&serde_json::json!({"event": "state_delta"})).unwrap();
    let unknown_frame = frame(&unknown_payload);

    let dir = std::env::temp_dir().join("cellrix-unknown-tag");
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("emit.sh");
    let mut sh = String::from("#!/bin/sh\n");
    sh.push_str(&format!("printf '{}'\n", octal_escaped(&handshake)));
    sh.push_str(&format!("printf '{}'\n", octal_escaped(&manifest_frame)));
    // 留出时间窗：让测试先发起 send_action，再由子进程送出坏帧
    sh.push_str("sleep 0.4\n");
    sh.push_str(&format!("printf '{}'\n", octal_escaped(&heartbeat_frame)));
    sh.push_str("sleep 0.2\n");
    sh.push_str(&format!("printf '{}'\n", octal_escaped(&unknown_frame)));
    sh.push_str("sleep 1\n");
    std::fs::write(&script, sh).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        let mut p = std::fs::metadata(&script).unwrap().permissions();
        p.set_mode(0o755);
        std::fs::set_permissions(&script, p).unwrap();
    }

    let mut t = StdioTransport::new("/bin/sh", &[script.to_string_lossy().to_string()])
        .await
        .expect("spawn child");
    let (_manifest, mut stream) = t.connect().await.expect("handshake + manifest");

    // ② 先发一个请求：子进程**不会**回答它 ⇒ 只有 Err 广播能把它救出 timeout
    let mut transport_boxed: Box<dyn CapTransport> = Box::new(t);
    let started = Instant::now();
    let req = ActionRequest {
        action_id: "noop".into(),
        parameters: serde_json::json!({}),
        view_hash: None,
    };
    let action_task = tokio::spawn(async move { transport_boxed.send_action(req).await });

    // ③ 事件流：合法 heartbeat 之后必须收到 Err，然后**流结束**（None）
    let mut seen: Vec<String> = Vec::new();
    loop {
        match tokio::time::timeout(Duration::from_secs(6), stream.next()).await {
            Ok(Some(Ok(ev))) => seen.push(format!("ok:{:?}", std::mem::discriminant(&ev))),
            Ok(Some(Err(e))) => {
                seen.push(format!("err:{e}"));
                break;
            }
            Ok(None) => {
                seen.push("end-without-error".into());
                break;
            }
            Err(_) => {
                seen.push("timeout-waiting".into());
                break;
            }
        }
    }
    assert!(
        seen.iter().any(|s| s.starts_with("err:")),
        "未知 tag 必须作为 Err 送达事件流（不是静默丢弃）：{seen:?}"
    );

    // 流在 Err 之后**不得再有事件**（拒绝是终止性的）
    let after = tokio::time::timeout(Duration::from_secs(3), stream.next()).await;
    match after {
        Ok(None) => {}
        Ok(Some(Ok(ev))) => panic!("Err 之后仍有事件 ⇒ 流没有终止：{ev:?}"),
        // 终止性要求：Err 之后**流必须结束**。若实现把 break 换成 continue，reader 会继续转，
        // 这里会拿到第二条 Err（或 EOF 前的空转）⇒ 判据必须能红，所以不接受"第二条 Err"。
        Ok(Some(Err(e))) => panic!("Err 之后流仍在（又收到 {e}）⇒ 拒绝不是终止性的"),
        Err(_) => panic!("Err 之后流既没有结束也没有新事件 ⇒ 卡住了"),
    }

    // ④ 请求侧：必须在远早于 5 s 兜底之前拿到 Err（证明 response_tx 也收到了）
    let outcome = tokio::time::timeout(Duration::from_secs(4), action_task)
        .await
        .expect("send_action 不应挂到 5 s 兜底之后")
        .expect("task 不应 panic");
    let elapsed = started.elapsed();
    let err = outcome.expect_err("坏帧之后挂起的请求必须拿到 Err");
    let msg = format!("{err:?}").to_lowercase();
    /* 判据要点：请求侧拿到的必须是**解码错误本身**，不是"流结束了"这种兜底。
     * 实测差异：Err 广播 + 关闭 sender，两者都会让 `send_action` 很快返回，
     * 唯一可分辨的是**消息内容** —— 前者带 `unknown variant` / 标签名，后者只是 `stream ended before response`。 */
    assert!(
        msg.contains("unknown") || msg.contains("state_delta") || msg.contains("invalid"),
        "请求侧应拿到解码错误本身（而不是「流结束了」这种兜底）：{msg}"
    );
    assert!(
        !msg.contains("stream ended before response"),
        "请求侧退化成「流结束了」⇒ 说明 Err 只通知了一条 channel：{msg}"
    );
    assert!(
        elapsed < Duration::from_secs(4),
        "请求侧走了 timeout 兜底（{elapsed:?}）⇒ 说明 Err 只发了一条 channel"
    );
}
