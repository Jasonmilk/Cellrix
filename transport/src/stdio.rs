use async_trait::async_trait;
use tokio::process::{Command, ChildStdin};
use tokio::io::{BufReader, BufWriter};
use tokio::sync::mpsc;
use tokio_stream::wrappers::UnboundedReceiverStream;
use crate::cap_transport::{CapTransport, TransportStream, TransportError};
use crate::protocol::{WireFormat, handshake_client, recv_message, send_message, DEFAULT_TIMEOUT_MS};
use cellrix_protocol::{CapabilityManifest, ActionRequest, ActionResponse, AgentEvent};
use serde::Deserialize;

pub struct StdioTransport {
    stdin: Option<BufWriter<ChildStdin>>,
    child: Option<tokio::process::Child>,
    format: WireFormat,
    /// ActionResponse channel: the background reader routes response frames
    /// here so they never race with the AgentEvent stream (one reader owns
    /// stdout; `send_action` writes a request, then awaits its response).
    response_rx: Option<mpsc::UnboundedReceiver<Result<ActionResponse, TransportError>>>,
}

/// Untagged dispatch frame: the stream carries AgentEvents (internally
/// tagged `{"event": ...}`) interleaved with ActionResponses (externally
/// tagged `{"Success": ...}`); serde tries Event first, then Response.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Incoming {
    Event(AgentEvent),
    Response(ActionResponse),
}

/// 子进程 stderr 的落点：系统临时目录下固定文件名（每次启动截断）。
/// 用固定路径而不是新 CLI 参数：**不新增面**，出问题时人也知道去哪看。
pub fn agent_stderr_path() -> std::path::PathBuf {
    std::env::temp_dir().join("cellrix-agent-stderr.log")
}

fn agent_stderr_sink() -> std::process::Stdio {
    match std::fs::File::create(agent_stderr_path()) {
        Ok(f) => std::process::Stdio::from(f),
        // 连文件都建不出来时，宁可不落盘也不能污染屏幕
        Err(_) => std::process::Stdio::null(),
    }
}

impl StdioTransport {
    pub async fn new(command: &str, args: &[String]) -> Result<Self, TransportError> {
        if std::env::var("CELLRIX_DEBUG").is_ok() { eprintln!("[DEBUG] Spawning child: {} {:?}", command, args); }
        let child = Command::new(command)
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            /* 子进程 stderr **不得**接到我们这块终端（2026-12-04）。
             * 实测：`mock-agent` 每收一条动作就打一行诊断，`inherit` 把它直接写进 TUI 的备用屏
             * ⇒ 画面错乱（人能看到的每一个字都该由渲染器画）。改成写文件：诊断不丢，屏幕不脏。 */
            .stderr(agent_stderr_sink())
            .kill_on_drop(true)
            .spawn()
            /* **起不来要说清是"哪个程序"起不来**（2026-12-12 实测）：原来只透出
             * `I/O error: No such file or directory (os error 2)` —— 用户刚敲的命令名
             * 在信息里一个字都没有，等于让他自己猜哪个参数写错了。
             * 现在：带上**命令原文**与"子进程 stderr 落在哪"，便于一眼对出笔误。 */
            .map_err(|e| {
                TransportError::Io(std::io::Error::new(
                    e.kind(),
                    format!(
                        "起不了子进程 `{command}`：{e}（检查 --exec 指的程序是否存在、是否可执行；\
                         子进程 stderr 落在 {}）",
                        agent_stderr_path().display()
                    ),
                ))
            })?;
        Ok(Self {
            stdin: None,
            child: Some(child),
            format: WireFormat::MessagePack,
            response_rx: None,
        })
    }
}

#[async_trait]
impl CapTransport for StdioTransport {
    async fn connect(&mut self) -> Result<(CapabilityManifest, TransportStream), TransportError> {
        let mut child = self.child.take()
            .ok_or(TransportError::Protocol("child already taken".to_string()))?;
        let stdin = child.stdin.take()
            .ok_or(TransportError::Protocol("stdin not available".to_string()))?;
        let stdout = child.stdout.take()
            .ok_or(TransportError::Protocol("stdout not available".to_string()))?;

        let mut writer = BufWriter::new(stdin);
        let mut reader = BufReader::new(stdout);

        if std::env::var("CELLRIX_DEBUG").is_ok() { eprintln!("[DEBUG] Starting CIB handshake..."); }
        let chosen = handshake_client(&mut writer, &mut reader, WireFormat::MessagePack)
            .await
            .map_err(|e| {
                if std::env::var("CELLRIX_DEBUG").is_ok() { eprintln!("[DEBUG] Handshake failed: {:?}", e); }
                TransportError::Io(e)
            })?;
        if std::env::var("CELLRIX_DEBUG").is_ok() { eprintln!("[DEBUG] Handshake succeeded, chosen format: {:?}", chosen); }
        self.format = chosen;

        if std::env::var("CELLRIX_DEBUG").is_ok() { eprintln!("[DEBUG] Waiting for first event (must be Manifest)..."); }
        let first_event: AgentEvent = recv_message(&mut reader, chosen, DEFAULT_TIMEOUT_MS)
            .await
            .map_err(|e| {
                if std::env::var("CELLRIX_DEBUG").is_ok() { eprintln!("[DEBUG] Failed to read first event: {:?}", e); }
                TransportError::Io(e)
            })?;
        if std::env::var("CELLRIX_DEBUG").is_ok() { eprintln!("[DEBUG] First event received: {:?}", &first_event); }
        let manifest = match first_event {
            AgentEvent::Manifest(m) => m,
            other => {
                if std::env::var("CELLRIX_DEBUG").is_ok() { eprintln!("[DEBUG] Unexpected first event: {:?}", other); }
                return Err(TransportError::Protocol("First event must be manifest/update".to_string()))
            }
        };

        // Single background reader owns stdout: routes AgentEvents to the
        // event stream and ActionResponses to the response channel. No two
        // tasks ever read the same pipe — deterministic, no frame stealing.
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        let (response_tx, response_rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            loop {
                match recv_message::<Incoming>(&mut reader, chosen, DEFAULT_TIMEOUT_MS).await {
                    Ok(Incoming::Event(event)) => {
                        if std::env::var("CELLRIX_READ_TRACE").is_ok() {
                            /* **打印变体名，不打印编号**（2026-12-10）：上一版只给 `Discriminant(6)`，
                             * 于是"56 个是 TextMessageContent"变成**推测**而不是读数——仪表自己也成了不可信源。 */
                            let name = format!("{event:?}");
                            let name = name.split(['(', ' ', '{']).next().unwrap_or("?");
                            eprintln!("[stdio-read] {name}");
                        }
                        if event_tx.send(Ok(event)).is_err() { break; }
                    }
                    Ok(Incoming::Response(response)) => {
                        if response_tx.send(Ok(response)).is_err() { break; }
                    }
                    Err(e) => {
                        /* **读循环结束必须具名**（2026-12-10）：用户看到的是"启动不到一分钟自己退出"，
                         * 而这条日志才能回答"是子进程死了，还是我们这边读出错"。 */
                        /* **读超时 ≠ 对端关闭**（2026-12-10 实测定因）。
                         * 帧读超时 = 15s，而心跳间隔 = 19s ⇒ **每 15 秒必然超时一次**，
                         * 旧代码把它当致命错误 ⇒ 流关闭 ⇒ TUI 自己退出（用户看到"启动没多久就闪退"）。
                         * 判据：超时只意味着"这一刻没有数据"，继续读；真正的 EOF/IO 错误才结束。 */
                        if e.kind() == std::io::ErrorKind::TimedOut {
                            continue;
                        }
                        eprintln!("[stdio] agent 读循环结束：{e}（子进程退出，或解码失败）");
                        if std::env::var("CELLRIX_DEBUG").is_ok() { eprintln!("[DEBUG] Background reader error: {:?}", e); }
                        let msg = format!("{e}");
                        let kind = e.kind();
                        let _ = event_tx.send(Err(TransportError::Io(std::io::Error::new(kind, msg.clone()))));
                        let _ = response_tx.send(Err(TransportError::Io(std::io::Error::new(kind, msg))));
                        break;
                    }
                }
            }
        });

        self.stdin = Some(writer);
        self.child = Some(child);
        self.response_rx = Some(response_rx);

        let stream: TransportStream = Box::pin(UnboundedReceiverStream::new(event_rx));
        Ok((manifest, stream))
    }

    async fn start_action(&mut self, request: ActionRequest) -> Result<(), TransportError> {
        let writer = self.stdin.as_mut()
            .ok_or(TransportError::Protocol("transport not connected".to_string()))?;
        send_message(writer, self.format, &request).await.map_err(TransportError::Io)?;
        Ok(())
    }
    fn try_take_action_response(&mut self) -> Option<Result<ActionResponse, TransportError>> {
        let rx = self.response_rx.as_mut()?;
        match rx.try_recv() {
            Ok(resp) => Some(resp),
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => None,
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => Some(Err(TransportError::Protocol("response channel closed".to_string()))),
        }
    }
    fn supports_pending_action(&self) -> bool { true }
    async fn send_action(&mut self, request: ActionRequest) -> Result<ActionResponse, TransportError> {
        self.start_action(request).await?;
        let rx = self.response_rx.as_mut()
            .ok_or(TransportError::Protocol("transport not connected".to_string()))?;
        match tokio::time::timeout(
            std::time::Duration::from_millis(crate::protocol::action_timeout_ms()),
            rx.recv(),
        )
        .await
        {
            Ok(Some(Ok(response))) => Ok(response),
            Ok(Some(Err(e))) => Err(e),
            Ok(None) => Err(TransportError::Protocol("stream ended before response".to_string())),
            Err(_) => Err(TransportError::Io(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "action response timeout",
            ))),
        }
    }
}
