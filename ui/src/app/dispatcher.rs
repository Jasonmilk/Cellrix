use std::sync::Arc;
use std::collections::HashMap;
use tokio::sync::{mpsc, oneshot, Mutex};
use tokio_stream::StreamExt;
use std::time::Duration;

/// 输入采集的两个时间常量（**命名 + 理由**，不再内联）：
/// `POLL` 是 crossterm 的"等多久看一次键盘"，`NAP` 是两次轮询之间的让出。
/// 它们属**输入设备采集**（第三类时间轴），不是业务节律 —— 但也必须是可定位的唯一源。
pub const INPUT_POLL_MS: u64 = 50;
pub const INPUT_NAP_MS: u64 = 10;
use cellrix_transport::{AgentEvent, TransportStream};
use cellrix_protocol::ActionResponse;

pub struct EventDispatcher;

impl EventDispatcher {
    /// Asynchronously dispatches events from raw transport stream to App receiver channel.
    pub async fn background_dispatch(
        mut stream: TransportStream,
        event_tx: mpsc::Sender<AgentEvent>,
        _req_map: Arc<Mutex<HashMap<String, oneshot::Sender<ActionResponse>>>>,
        activity_tx: tokio::sync::watch::Sender<String>,
    ) {
        let mut sent: u64 = 0;
        let mut think: u64 = 0;
        while let Some(event) = stream.next().await {
            match event {
                Ok(agent_event) => {
                    /* **读取点仪表**（2026-12-10）：回答"读了没"与"读了落哪"。
                     * 传输层与视图之间原本是黑箱，导致 51→1 只能猜。 */
                    if let crate::app::AgentEvent::TextMessageContent { message_id, .. } = &agent_event {
                        if message_id == cellrix_protocol::stream_ids::MSG_THINKING { think += 1; }
                    }
                    sent += 1;
                    if std::env::var("CELLRIX_DISPATCH_TRACE").is_ok() && sent % 10 == 0 {
                        eprintln!("[dispatch] sent={sent} thinking={think}");
                    }
                    if let AgentEvent::Snapshot(s) = &agent_event {
                        let a = s.metrics().get("activity").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let _ = activity_tx.send_replace(a);
                    }
                    if matches!(&agent_event, AgentEvent::Snapshot(_)) {
                        let _ = event_tx.try_send(agent_event);
                    } else {
                        let _ = event_tx.send(agent_event).await;
                    }
                }
                Err(e) => {
                    // Symmetrically forwards error as a StreamError instead of breaking,
                    // allowing the display server to show notifications and self-heal!
                    let _ = event_tx.send(AgentEvent::StreamError(e.to_string())).await;
                }
            }
        }
        let _ = event_tx.send(AgentEvent::StreamError("Transport stream closed".into())).await;
    }

    /// Background task to capture hardware input events.
    pub async fn capture_key_events(key_tx: mpsc::Sender<crossterm::event::Event>) {
        loop {
            if crossterm::event::poll(Duration::from_millis(INPUT_POLL_MS)).unwrap_or(false) {
                if let Ok(evt) = crossterm::event::read() {
                    let _ = key_tx.send(evt).await;
                }
            }
            tokio::time::sleep(Duration::from_millis(INPUT_NAP_MS)).await;
        }
    }
}
