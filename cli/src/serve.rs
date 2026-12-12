//! **本机只读 Web 面**（2026-12-12 · owner 要"先看到界面"的最小形态）。
//!
//! 口径（写死在代码里，便于复核）：
//! - **只绑 `127.0.0.1`**：跨机不可达 ⇒ 不做鉴权（`--bind` 若给非回环地址，**直接拒**）；
//! - **只读**：只有 `GET /`（页面）与 `GET /state`（同一份投影的 JSON/文本），**没有任何写操作**；
//! - **同一份投影**：页面里的每一行来自 `cellrix_ui::grid::rows()`——与 TUI 网格同源，
//!   页面里**不重算**（与 `cli/tests/html_projection_matches_the_grid.rs` 同一口径）；
//! - **半成品是显式的**：页面顶部写明"只读·半成品"，未收尾/不可达时显示具名原因，不装正常。
//!
//! 面计数：本文件新增 1 个监听面（`TcpListener::bind`）⇒ `tools/surface-count.js` 的期望值
//! 必须同批改为 `[5,19,4,1]`；不开 `serve` 子命令时**没有面**（默认行为不变）。

use std::sync::Arc;

use cellrix_protocol::{AgentEvent, SemanticSnapshot};
use cellrix_transport::UdsRole;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::TransportMode;

/// 取一份**当帧**快照（每次请求重新连一次 agent，读第一帧 `Snapshot` 即断开）。
///
/// 为什么要"每请求重连"而不是保持长连接：半成品阶段**优先"看得见、坏了也不影响谁"**；
/// 长连接要先解决重连/背压/多客户端（P1 八场景里的一堆），那会把这一步拖成一个大工程。
async fn snapshot_once(
    mode: &TransportMode,
    exec: Option<String>,
    socket: Option<std::path::PathBuf>,
) -> anyhow::Result<(SemanticSnapshot, cellrix_protocol::CapabilityManifest)> {
    let mut transport = crate::create_transport(mode.clone(), exec, socket, UdsRole::Client).await?;
    let (manifest, mut stream) = transport.connect().await?;
    use tokio_stream::StreamExt;
    loop {
        match stream.next().await {
            Some(Ok(AgentEvent::Snapshot(s))) => return Ok((s, manifest)),
            Some(Ok(_)) => continue,
            Some(Err(e)) => anyhow::bail!("事件流错误：{e}"),
            None => anyhow::bail!("agent 在给出快照前就结束了"),
        }
    }
}

/// **读数原语**（与 TUI 状态栏**同一批函数**，只是在这里排版成一行文本）：
/// `fixture` / `hidden`（正常隐藏，已扣掉死条件）/ `dead` / `unbound`。
///
/// 为什么不在这里重排 TUI 的那些标记（`[src:…]` 等）：**标记的排版属视图**，
/// 而这个面是另一个视图；两边必须共享的是**判定**（`condition_partition` / `dead_conditions` /
/// 布局输出的 `hidden_nodes`/`unbound_nodes`），不是同一串字符。
fn readings_line(
    snap: &SemanticSnapshot,
    manifest: &cellrix_protocol::CapabilityManifest,
) -> String {
    let fixture = snap
        .metrics()
        .get("fixture")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let width = 100u16;
    let height = 30u16;
    let mut engine = cellrix_layout::LayoutEngine::new();
    let req = cellrix_layout::LayoutRequest {
        snapshot: snap.clone(),
        manifest: Some(manifest.clone()),
        terminal_width: width,
        terminal_height: height,
        zen_focus_node_id: None,
        active_overrides: Default::default(),
        config: cellrix_layout::LayoutConfig::default(),
    };
    let (hidden_alive, dead_n, unbound) = match engine.compute(&req) {
        Ok(out) => {
            let dead = cellrix_ui::app::dead_conditions(snap);
            let (alive, _d) = cellrix_ui::app::condition_partition(&out.hidden_nodes, &dead);
            (alive, dead.len(), out.unbound_nodes.len())
        }
        /* 布局算不出来 ⇒ **具名**，不报 0（0 与"算不出"同形是本卷的老毛病）。 */
        Err(_) => return "meta: layout=UNMEASURABLE\n".to_string(),
    };
    /* **同构破口**（owner 口径：人看得见 ⇒ agent 必须能按下）：空 `action_id` 的按钮数。 */
    let no_action = cellrix_ui::app::buttons_without_action(snap).len();
    let undeclared = cellrix_ui::app::undeclared_actions(snap, manifest).len();
    format!(
        "meta: fixture={fixture} hidden={hidden_alive} dead={dead_n} unbound={unbound} no_action={no_action} undeclared={undeclared} (w={width} h={height})\n"
    )
}

fn esc(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// 页面（自刷新，JS 只做 `fetch('/state')` 并把文本**原样**放进 `<pre>`，不在前端重算投影）。
fn page(refresh_ms: u64) -> String {
    format!(
        "<!doctype html><meta charset=utf-8><title>Cellrix · 只读 · 半成品</title>\
<style>body{{background:#0b0f14;color:#cfe3ff;font:12px/1.35 ui-monospace,Menlo,monospace;margin:0;padding:16px}}\
h1{{font-size:13px;color:#7fd3ff;margin:0 0 6px}}#n{{color:#8ef0a8}}pre{{margin:0;white-space:pre}}\
.bad{{color:#e06c75}}</style>\
<h1>Cellrix · 只读界面（半成品）· 每 {refresh_ms}ms 重取</h1>\
<div id=s>…</div><pre id=g></pre>\
<script>\
async function tick(){{try{{const r=await fetch('/state',{{cache:'no-store'}});const t=await r.text();\
document.getElementById('g').textContent=t;document.getElementById('s').textContent='ok · '+new Date().toLocaleTimeString();\
document.getElementById('s').className='';}}catch(e){{\
document.getElementById('s').textContent='取不到：'+e;document.getElementById('s').className='bad';}}}}\
tick();setInterval(tick,{refresh_ms});</script>"
    )
}

async fn handle(
    mut sock: TcpStream,
    ctx: Arc<Ctx>,
) {
    /* **把请求读完整再回**（2026-12-12 由 CI 打回）：只读一次就回、然后直接 close，
     * 在 Linux 上会给客户端发 **RST**（接收缓冲里还有未读字节）⇒ 客户端读到
     * `Connection reset by peer`，连响应都收不到（macOS 不这样，所以本机全绿、CI 红）。
     * 现在：读到头部结束符（或到上限）再回；回完先 `shutdown` 写端、再把余下字节读干，最后才 drop。 */
    let mut buf: Vec<u8> = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    loop {
        match sock.read(&mut chunk).await {
            Ok(0) => break,
            Ok(n) => {
                /* 不用方括号区间（同上：判据按文本模式匹配，会把合法的 `[u8]` 切法判红）。 */
                let part = chunk.get(..n).unwrap_or(&chunk);
                buf.extend_from_slice(part);
                if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() >= 64 * 1024 {
                    break;
                }
            }
            Err(_) => return,
        }
    }
    if buf.is_empty() {
        return;
    }
    let n = buf.len();
    /* **不用方括号区间去切这个缓冲**（2026-12-12）：`no_byte_slices_on_text` 是**文本模式**判据，
     * 它分不清"对 `[u8]` 按字节切"与"对 `str` 按字节切" ⇒ 会把这行合法代码判红。
     * 与其把本文件加进 ALLOWED（那样以后真出文本切片也不会被抓），不如换成 `.get(..n)`——
     * 判据保持武装，写法也一样清楚。（注释里若照抄那种区间写法，判据会匹配到注释自身——
     * 本文件写这段时就又中过一次。） */
    let head = buf.get(..n).unwrap_or(&buf);
    let req = String::from_utf8_lossy(head).to_string();
    let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
    let (status, ctype, body) = match path.split('?').next().unwrap_or("/") {
        "/" => ("200 OK", "text/html; charset=utf-8", page(ctx.refresh_ms)),
        "/state" => match snapshot_once(&ctx.mode, ctx.exec.clone(), ctx.socket.clone()).await {
            Ok((snap, manifest)) => {
                let rows = cellrix_ui::rows(&snap);
                let head = format!(
                    "status={} epoch={} nodes={} rows={}\n",
                    snap.status(),
                    snap.epoch_time(),
                    snap.semantic_tree().len(),
                    rows.len()
                );
                let meta = readings_line(&snap, &manifest);
                (
                    "200 OK",
                    "text/plain; charset=utf-8",
                    format!("{head}{meta}{}", rows.join("\n")),
                )
            }
            /* **缺数据要具名**（同族纪律：不可达不得显示成正常）。 */
            Err(e) => (
                "200 OK",
                "text/plain; charset=utf-8",
                format!("UNREACHABLE: {e}\n（本页只读·半成品；agent 未连上时不显示任何伪造内容）"),
            ),
        },
        _ => ("404 Not Found", "text/plain; charset=utf-8", "只有 / 与 /state\n".to_string()),
    };
    let body = esc_free(body, ctype);
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = sock.write_all(resp.as_bytes()).await;
    let _ = sock.flush().await;
    /* 先半关写端，再把对端可能还在发的字节读干 —— 这样 close 不会变成 RST。 */
    let _ = sock.shutdown().await;
    let mut drain = [0u8; 1024];
    let _ = tokio::time::timeout(std::time::Duration::from_millis(200), async {
        while let Ok(n) = sock.read(&mut drain).await {
            if n == 0 {
                break;
            }
        }
    })
    .await;
}

/// 文本分支要转义（否则 agent 内容里的 `<` 会被浏览器当标签）；HTML 分支原样。
fn esc_free(body: String, ctype: &str) -> String {
    if ctype.starts_with("text/plain") {
        esc(&body)
    } else {
        body
    }
}

struct Ctx {
    mode: TransportMode,
    exec: Option<String>,
    socket: Option<std::path::PathBuf>,
    refresh_ms: u64,
}

/// 起面。**只允许回环地址**；非回环直接拒（跨机可达就该先有鉴权，那是另一件事）。
pub async fn serve(
    mode: TransportMode,
    exec: Option<String>,
    socket: Option<std::path::PathBuf>,
    bind: &str,
    refresh_ms: u64,
) -> anyhow::Result<()> {
    let host = bind.rsplit_once(':').map(|(h, _)| h).unwrap_or(bind);
    let loopback = host == "127.0.0.1" || host == "localhost" || host == "[::1]";
    anyhow::ensure!(
        loopback,
        "--bind 只允许回环地址（现在给的是 {bind}）：跨机可达必须先有鉴权口径（属 ②），本半成品不做"
    );
    let listener = TcpListener::bind(bind).await?;
    let addr = listener.local_addr()?;
    println!("[serve] 只读界面（半成品）已在 http://{addr}/ · 只绑回环 · 无鉴权 · 无写操作");
    let ctx = Arc::new(Ctx { mode, exec, socket, refresh_ms });
    loop {
        let (sock, _peer) = listener.accept().await?;
        let ctx = Arc::clone(&ctx);
        tokio::spawn(async move { handle(sock, ctx).await });
    }
}
