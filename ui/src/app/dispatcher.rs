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
    ) {
        while let Some(event) = stream.next().await {
            match event {
                Ok(agent_event) => {
                    let _ = event_tx.send(agent_event).await;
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
