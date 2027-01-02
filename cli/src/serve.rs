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

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use cellrix_protocol::{AgentEvent, SemanticSnapshot};
use cellrix_transport::UdsRole;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::TransportMode;

/// 一个长期在线的 agent 会话：同一个子进程、同一条事件流。
/// 2026-12-18：每次 `/api/state` 都新起 anaphase 会丢失 `context.conversation`
/// （新进程初始为 None）⇒ 页面永远 `[chat:unprojected]`；还制造每请求一次的 early eof。
/// 这份连接只由 `Ctx.live` 持有，所有 HTTP 请求共享；断了才重连。
#[derive(Clone, Default)]
struct ApprovalUiState {
    pending: Option<cellrix_protocol::ApprovalPending>,
    last_result: Option<cellrix_protocol::ApprovalResumeOutcome>,
}

struct Live {
    transport: tokio::sync::Mutex<Box<dyn cellrix_transport::CapTransport>>,
    manifest: cellrix_protocol::CapabilityManifest,
    latest: Arc<tokio::sync::Mutex<Option<SemanticSnapshot>>>,
    approval: Arc<tokio::sync::Mutex<ApprovalUiState>>,
    dead: Arc<AtomicBool>,
    events: tokio::sync::broadcast::Sender<AgentEvent>,
}

async fn connect_live(
    mode: &TransportMode,
    exec: Option<String>,
    socket: Option<std::path::PathBuf>,
) -> anyhow::Result<Arc<Live>> {
    let mut transport = crate::create_transport(mode.clone(), exec, socket, UdsRole::Client).await?;
    let (manifest, mut stream) = transport.connect().await?;
    use tokio_stream::StreamExt;
    let first = loop {
        match stream.next().await {
            Some(Ok(AgentEvent::Snapshot(s))) => break s,
            Some(Ok(_)) => continue,
            Some(Err(e)) => anyhow::bail!("事件流错误：{e}"),
            None => anyhow::bail!("agent 在给出快照前就结束了"),
        }
    };
    let latest = Arc::new(tokio::sync::Mutex::new(Some(first)));
    let approval = Arc::new(tokio::sync::Mutex::new(ApprovalUiState::default()));
    let dead = Arc::new(AtomicBool::new(false));
    let (event_tx, _event_rx) = tokio::sync::broadcast::channel::<AgentEvent>(2048);
    let (latest2, dead2, event_tx2) = (Arc::clone(&latest), Arc::clone(&dead), event_tx.clone());
    tokio::spawn(async move {
        while let Some(item) = stream.next().await {
            match item {
                Ok(ev) => {
                    if let AgentEvent::Snapshot(s) = &ev { *latest2.lock().await = Some(s.clone()); }
                    /* SSE already discards Snapshot/Heartbeat/Manifest; queueing them only
                     * evicts tiny text deltas under a burst. Snapshot still updates `latest`. */
                    if !matches!(ev, AgentEvent::Snapshot(_) | AgentEvent::Heartbeat { .. } | AgentEvent::Manifest(_)) { let _ = event_tx2.send(ev); }
                }
                Err(_) => break,
            }
        }
        dead2.store(true, Ordering::Relaxed);
    });
    Ok(Arc::new(Live { transport: tokio::sync::Mutex::new(transport), manifest, latest, approval, dead, events: event_tx }))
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
    width: u16,
    height: u16,
) -> String {
    let fixture = snap
        .metrics()
        .get("fixture")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    /* **与 TUI 用同一份断点裁剪**（2026-12-13）：过去这里把**原始 manifest** 交给引擎
     * ⇒ `hidden/unbound` 与视口无关（实测：40×12 与 100×30 逐项相同）。现在先按本视口的断点
     * 把该档不出现的区去掉（`presentation::adapt_manifest`，与 TUI 绘制路径同一个函数）。 */
    let bp = cellrix_ui::presentation::breakpoint(width, height);
    let hidden = cellrix_ui::presentation::effective_hidden(bp, false);
    let adapted = cellrix_ui::presentation::adapt_manifest(manifest, hidden);
    let mut engine = cellrix_layout::LayoutEngine::new();
    let req = cellrix_layout::LayoutRequest {
        snapshot: snap.clone(),
        manifest: Some(adapted),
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

/* 页面模板里的字都是本文件写死的常量（没有 agent 内容），所以这里**不需要**转义函数；
 * 2026-12-12 复核时把唯一的调用点去掉了（文本分支本就不该转义），函数随之删除。 */

/// 页面（自刷新，JS 只做 `fetch('/state')` 并把文本**原样**放进 `<pre>`，不在前端重算投影）。
/// `/state` 的正文（**纯函数**，便于逐字判据）：头一行机器可读 + `meta:` + 投影行。
/// 投影行**原样**取自 `cellrix_ui::rows()`——不转义、不重排（页面用 `textContent` 赋值）。
fn state_body(
    snap: &SemanticSnapshot,
    manifest: &cellrix_protocol::CapabilityManifest,
    width: u16,
    height: u16,
) -> String {
    let bp = cellrix_ui::presentation::breakpoint(width, height);
    let when_hidden = cellrix_ui::presentation::effective_hidden(bp, false).len();
    let rows = cellrix_ui::rows(snap);
    let head = format!(
        "status={} epoch={} nodes={} rows={}\n",
        snap.status(),
        snap.epoch_time(),
        snap.semantic_tree().len(),
        rows.len()
    );
    format!(
        "{head}{}{}{}",
        readings_line(snap, manifest, width, height),
        projection_note(snap, when_hidden),
        rows.join("\n")
    )
}

/// **投影口径说明**（2026-12-13）：`/state` 的行来自 `cellrix_ui::rows()`——那是**核心投影**
/// （"状态到底说了什么"），**不按显示策略过滤**；而 TUI 会按策略跳过**空节点**与**被 `when` 挡下的节点**。
/// 两个面在这一点上本来就不同，所以这里把口径与**两个计数**写出来，免得读者以为"少了一个面板"。
fn projection_note(snap: &SemanticSnapshot, when_hidden: usize) -> String {
    let empty = snap
        .semantic_tree()
        .iter()
        .filter(|n| cellrix_ui::widgets::is_empty_node(n))
        .count();
    format!("projection_note: 未过滤(empty={empty} when_hidden={when_hidden})\n")
}

/// **取一帧花的毫秒数**（2026-12-13）：`/state` 每次都要重连一次 agent，
/// 慢的时候用户应当**看得见**——否则"页面卡"与"上游慢"无法区分（本卷反复的那族）。
fn took_ms_line(took: std::time::Duration) -> String {
    format!("took_ms={}\n", took.as_millis())
}

/// **一帧 → HTML 网格**（W2 · 2026-12-16）：逐格 `span`（字符 + 前景色），等宽字体，
/// 空格不动笔墨（用 `&nbsp;` 保持列宽）。`/` 页面嵌入它并按 `refresh_ms` 重取 `/frame`。
fn frame_html(frame: &[Vec<(char, (u8, u8, u8))>], refresh_ms: u64) -> String {
    let mut out = String::from("<!doctype html><meta charset=utf-8><title>Cellrix · 帧</title><style>body{background:#0b0f14;margin:0;padding:12px}pre{font:14px/1.2 ui-monospace,Menlo,monospace;margin:0}</style><pre id=g>");
    for row in frame {
        for (ch, (r, g, b)) in row {
            if *ch == ' ' {
                out.push(' ');
            } else {
                let esc = match ch { '<' => "&lt;".to_string(), '>' => "&gt;".to_string(), '&' => "&amp;".to_string(), c => c.to_string() };
                out.push_str(&format!("<span style=\"color:#{r:02x}{g:02x}{b:02x}\">{esc}</span>"));
            }
        }
        out.push('\n');
    }
    out.push_str(&format!("</pre><script>setTimeout(()=>location.reload(),{refresh_ms})</script>"));
    out
}

/// **数据面（薄层）**：从同源投影产出的结构化事实。
fn api_state(
    snap: &cellrix_protocol::SemanticSnapshot,
    manifest: &cellrix_protocol::CapabilityManifest,
    approval: Option<&ApprovalUiState>,
    w: u16,
    h: u16,
    took: std::time::Duration,
) -> String {
    use cellrix_protocol::NodeType;
    let nodes: Vec<serde_json::Value> = snap
        .semantic_tree()
        .iter()
        .map(|n| {
            serde_json::json!({
                "id": n.id(),
                "label": n.label(),
                "type": format!("{:?}", n.node_type()),
                "focused": n.focused(),
                "content": n.content(),
            })
        })
        .collect();
    let actions: Vec<serde_json::Value> = snap
        .semantic_tree()
        .iter()
        .filter(|n| matches!(n.node_type(), NodeType::ActionButton))
        .map(|n| {
            let id = n.content().get("action_id").and_then(|v| v.as_str()).unwrap_or("");
            serde_json::json!({
                "node_id": n.id(), "label": n.label(), "action_id": id,
                "declared": !id.is_empty() && manifest.actions.iter().any(|a| a.id == id),
                "needs_input": n.content().get("needs_input").and_then(|v| v.as_bool()).unwrap_or(false),
            })
        })
        .collect();
    let conv = cellrix_ui::presentation::conversation_from_projection(Some(snap));
    let messages: Vec<serde_json::Value> = conv.iter()
        .map(|e| {
            let role = format!("{:?}", e.who).to_lowercase();
            let phase = if role == "helix" { "final_answer" } else { "user" };
            serde_json::json!({ "anchor": e.ts, "role": role, "phase": phase, "text": e.text() })
        })
        .collect();
    let conversation = snap.conversation();
    let approval_json = approval
        .map(|a| {
            serde_json::json!({
                "pending": a.pending.as_ref(),
                "last_result": a.last_result.as_ref(),
            })
        })
        .unwrap_or(serde_json::Value::Null);
    serde_json::json!({
        "took_ms": took.as_millis() as u64,
        "status": snap.status(),
        "activity": snap.metrics().get("activity").and_then(|v| v.as_str()).unwrap_or(""),
        "messages": {
            "items": messages,
            "unprojected": conversation.is_none(),
            "as_of_seq": conversation.map(|c| c.as_of_seq()),
            "has_more": conversation.map(|c| c.has_more()).unwrap_or(false)
        },
        "nodes": nodes,
        "actions": actions,
        "approval": approval_json,
        "meta": { "w": w, "h": h, "nodes": snap.semantic_tree().len() },
    })
    .to_string()
}

fn page(refresh_ms: u64, send_key: &str) -> String {
    let html = r##"<!doctype html>
<html lang="zh-CN" data-theme="dark" data-theme-pref="auto">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Cellrix</title>
<style>
/* Wide / page semantics: consume Lumtact --wb-* workbench roles (candidate 2026-12-22).
   Widths 0.5px / 1px are retained as Cellrix feature-local pending D-003 adjudication;
   this stylesheet does not claim D-003 compliance for line width. */
:root{
 color-scheme:light;
 --wb-surface-canvas:#ffffff;
 --wb-surface-sidebar:#fafafa;
 --wb-surface-composer:#f2f2f2;
 --wb-surface-context:#fafafa;
 --wb-surface-overlay:#f2f2f2;
 --wb-surface-user-bubble:#edf4f8;
 --wb-ink-primary:#1a1a1a;
 --wb-ink-secondary:#5a5a5a;
 --wb-ink-tertiary:#666666;
 --wb-ink-caption:#5a5a5a;
 --wb-ink-placeholder:#6e6e6e;
 --wb-ink-disabled:#8a8a8a;
 --wb-border-hairline:#e2e2e2;
 --wb-border-structural:#cfcfcf;
 --wb-border-user-bubble:#c3dce9;
 --wb-focus-ring:#2b8cbe;
 --wb-row-hover:rgba(0,0,0,.073);
 --wb-row-active:rgba(0,0,0,.123);
 --wb-row-selected:rgba(0,0,0,.123);
 --wb-row-selected-indicator:#2b8cbe;
 --wb-selection-bg:#D9EAF4;
 --wb-selection-fg:#06131a;
 --wb-link:#1d6f98;
 --wb-link-hover:#155878;
 --wb-tag-bg:#f2f2f2;
 --wb-tag-border:#cfcfcf;
 --wb-tag-fg:#5a5a5a;
 --wb-hashtag-bg:#2b2b2b;
 --wb-hashtag-bg-hover:#1f1f1f;
 --wb-hashtag-border:#4a4a4a;
 --wb-hashtag-fg:#f5f5f5;
 --wb-code-bg:#f4f4f4;
 --wb-code-border:#d8d8d8;
 --wb-code-fg:#1a1a1a;
 --wb-highlight-bg:#d8edf6;
 --wb-highlight-fg:#1a1a1a;
 --wb-success-bg:#e8f3e9;
 --wb-success-border:#a8cfab;
 --wb-success-fg:#1b5e20;
 --wb-success-on-fill:#1a1a1a;
 --wb-warn-bg:#fbf1dc;
 --wb-warn-border:#dfc17f;
 --wb-warn-fg:#6b4700;
 --wb-warn-on-fill:#1a1a1a;
 --wb-danger-bg:#fbe9e7;
 --wb-danger-border:#dda8a2;
 --wb-danger-fg:#8c1d14;
 --wb-danger-on-fill:#ffffff;
 --wb-running-bg:#e6f2f8;
 --wb-running-border:#9cc7dd;
 --wb-running-fg:#1d6f98;
 --wb-running-on-fill:#06131a;
 --brand:#2b8cbe;
 --brand-fg:#06131a;
 --overlay:rgba(0,0,0,.25);
 --shadow:0 8px 24px rgba(20,30,40,.18);
 --space-1:4px; --space-2:8px; --space-3:12px; --space-4:16px; --space-5:24px;
 --radius-sm:4px; --radius-md:8px; --radius-lg:12px; --hit-min:44px;
 --read-measure:680px; --chat-col:760px; --composer-col:792px; --side-w:280px;
 --composer-input-max:344px; --proc-row:24px; --proc-head:33px; --ctx-max:141px;
 /* Stage 2 (accepted A1): Stage 0 role bridge over the existing --wb-* semantic layer. */
 --sys-canvas:var(--wb-surface-canvas);
 --sys-surface:var(--wb-surface-context);
 --sys-brand:var(--brand);
 --sys-text-1:var(--wb-ink-primary);
 --sys-overview-mark:#949494;
 --selection-container-surface:var(--wb-selection-bg);
 --selection-indicator-color:var(--wb-row-selected-indicator);
 --focus-ring-color:var(--wb-focus-ring);
 --focus-ring-width:2px;
 --focus-ring-offset:2px;
 --focus-ring-reach:4px;
 --motion-feedback-duration:120ms;
 --motion-state-duration:200ms;
 --motion-reveal-duration:260ms;
 --motion-reveal-offset:8px;
 --overview-hit-size:44px;
 --overview-inset:6px;
 --overview-ladder-pitch:32px;
 --overview-ladder-max-block:420px;
 --overview-ladder-fade:24px;
}
:root[data-theme="dark"]{
 color-scheme:dark;
 --wb-surface-canvas:#1a1a1a;
 --wb-surface-sidebar:#1f1f1f;
 --wb-surface-composer:#262626;
 --wb-surface-context:#1f1f1f;
 --wb-surface-overlay:#262626;
 --wb-surface-user-bubble:#222b32;
 --wb-border-user-bubble:#37505f;
 --wb-ink-primary:#ededed;
 --wb-ink-secondary:#a8a8a8;
 --wb-ink-tertiary:#949494;
 --wb-ink-caption:#a8a8a8;
 --wb-ink-placeholder:#8e8e8e;
 --wb-ink-disabled:#7a7a7a;
 --wb-border-hairline:#2e2e2e;
 --wb-border-structural:#3d3d3d;
 --wb-row-hover:rgba(255,255,255,.057);
 --wb-row-active:rgba(255,255,255,.099);
 --wb-row-selected:rgba(255,255,255,.099);
 --wb-selection-bg:#2a566b;
 --wb-selection-fg:#ffffff;
 --wb-link:#6db7d9;
 --wb-link-hover:#8ccbe6;
 --wb-tag-bg:#262626;
 --wb-tag-border:#3d3d3d;
 --wb-tag-fg:#a8a8a8;
 --wb-hashtag-bg:#101010;
 --wb-hashtag-bg-hover:#1f1f1f;
 --wb-hashtag-border:#3d3d3d;
 --wb-hashtag-fg:#ededed;
 --wb-code-bg:#151515;
 --wb-code-border:#333333;
 --wb-code-fg:#ededed;
 --wb-highlight-bg:#2c4a57;
 --wb-highlight-fg:#ededed;
 --wb-success-bg:#17261a;
 --wb-success-border:#2f5a36;
 --wb-success-fg:#6dca7a;
 --wb-success-on-fill:#ededed;
 --wb-warn-bg:#2a2110;
 --wb-warn-border:#6b4b18;
 --wb-warn-fg:#e0a83c;
 --wb-warn-on-fill:#ededed;
 --wb-danger-bg:#2c1715;
 --wb-danger-border:#6e2e28;
 --wb-danger-fg:#f08a80;
 --wb-danger-on-fill:#ffd6d1;
 --wb-running-bg:#13232c;
 --wb-running-border:#254a5c;
 --wb-running-fg:#6db7d9;
 --wb-running-on-fill:#06131a;
 --overlay:rgba(0,0,0,.55);
 --shadow:0 8px 24px rgba(0,0,0,.45);
 --sys-overview-mark:#666666;
 --wb-selection-bg:#223743;
}
*{box-sizing:border-box}
html,body{height:100%}
body{margin:0;background:var(--wb-surface-canvas);color:var(--wb-ink-primary);font:14px/1.55 -apple-system,BlinkMacSystemFont,"Segoe UI","PingFang SC","Hiragino Sans GB","Microsoft YaHei",sans-serif;overflow:hidden}
::selection{background:var(--wb-selection-bg);color:var(--wb-selection-fg)}
[hidden]{display:none!important}
a{color:var(--wb-link)}
button,summary,.turn,textarea,a,.claimref{-webkit-tap-highlight-color:transparent}
button{min-height:var(--hit-min);background:var(--wb-tag-bg);color:var(--wb-ink-primary);border:1px solid var(--wb-border-structural);border-radius:var(--radius-md);padding:8px 12px;cursor:pointer;font:inherit}
button[data-state='hover']{background:var(--wb-row-hover)}
button[data-state='active']{background:var(--wb-row-active)}
button:disabled{color:var(--wb-ink-disabled);opacity:.65;cursor:default}
summary{min-height:var(--hit-min);cursor:pointer}
:focus-visible,[data-state='focus']{outline:2px solid var(--wb-focus-ring);outline-offset:2px}
[data-focus-owner]:has([data-focus-input]:focus-visible){outline:var(--focus-ring-width) solid var(--focus-ring-color);outline-offset:var(--focus-ring-offset)}
[data-focus-input]:focus-visible{outline:none}
[data-focus-clip]:has(:focus-visible){overflow:clip;overflow-clip-margin:var(--focus-ring-reach)}
[data-focus-scroll]{padding:var(--focus-ring-reach);margin:calc(var(--focus-ring-reach) * -1);scroll-padding:var(--focus-ring-reach)}
.hint{font-size:12px;color:var(--wb-ink-secondary)}
.dim{color:var(--wb-ink-tertiary);font-size:12px}
.warn{color:var(--wb-warn-fg);font-size:12px}
#app{height:100vh;height:100dvh;width:100%;max-width:none;margin:0;display:grid;grid-template-columns:var(--side-w) minmax(0,1fr)}
#app.detail-open{grid-template-columns:var(--side-w) minmax(0,1fr) clamp(340px,28vw,420px)}
#side{display:flex;flex-direction:column;min-width:0;min-height:0;height:100vh;height:100dvh;border-right:1px solid var(--wb-border-hairline);background:var(--wb-surface-sidebar);overflow:hidden}
.sideBrand{flex:none;display:flex;align-items:center;gap:8px;padding:14px 16px 10px;border-bottom:1px solid var(--wb-border-hairline)}
#sideClose{display:none;margin-left:auto;min-width:var(--hit-min);min-height:var(--hit-min);padding:0;align-items:center;justify-content:center;font-size:15px;background:transparent;border-color:transparent}
.brand{font-size:17px;font-weight:650;letter-spacing:.2px;color:var(--wb-ink-primary)}
.sideBrand small{font-size:12px;color:var(--wb-ink-tertiary)}
#sess{flex:1;min-width:0;min-height:0;padding:12px;overflow:auto}
.sidehead{font-size:12px;color:var(--wb-ink-secondary);margin:0 0 8px 4px;font-weight:500}
.newchat{display:block;width:100%;min-height:var(--hit-min);text-align:left;margin:0 0 12px;padding:8px 12px;border-radius:var(--radius-md);border:1px solid var(--wb-tag-border);background:var(--wb-tag-bg);color:var(--wb-ink-primary);font-weight:500}
.newchat[data-state='hover']{background:var(--wb-row-hover)}
details.root{margin:0 0 2px;border-radius:var(--radius-sm)}
details.root>summary{display:flex;align-items:center;gap:5px;list-style:none;padding:5px 6px;border-radius:var(--radius-sm);font-size:12px;line-height:20px;color:var(--wb-ink-secondary);min-height:var(--hit-min);overflow-wrap:anywhere}
details.root>summary::-webkit-details-marker{display:none}
details.root>summary::before{content:'▸';font-size:10px;color:var(--wb-ink-tertiary);flex:none}
details.root[open]>summary::before{content:'▾'}
details.root>summary[data-state='hover']{background:var(--wb-row-hover);color:var(--wb-ink-primary)}
.turns{padding:2px 0 6px 8px}
.turn{display:flex;align-items:center;gap:6px;min-height:var(--hit-min);padding:4px 4px 4px 8px;border-radius:var(--radius-sm);cursor:pointer;font-size:12px;line-height:20px;color:var(--wb-ink-secondary)}
.turn[data-state='hover']{background:var(--wb-row-hover);color:var(--wb-ink-primary)}
.turn[data-state='active']{background:var(--wb-row-active)}
.turn.active{background:var(--wb-row-selected);color:var(--wb-ink-primary);box-shadow:inset 2px 0 0 var(--wb-row-selected-indicator)}
.turn .ttl{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.tracebtn{flex:none;min-width:44px;min-height:var(--hit-min);padding:5px 7px;font-size:11px;line-height:16px;background:transparent;border-color:var(--wb-tag-border);color:var(--wb-link);white-space:nowrap}
.tracebtn[data-state='hover']{background:var(--wb-row-hover);color:var(--wb-link-hover)}
#lode{flex:0 1 auto;max-height:38%;min-height:0;overflow:auto;border-top:1px solid var(--wb-border-hairline);padding:10px 12px}
.lodehead{display:flex;align-items:center;justify-content:space-between;gap:8px}
.lodehead .sidehead{margin-bottom:0}
.lodeRefresh{min-height:var(--hit-min);padding:6px 10px;font-size:12px}
details.loderoot{margin-top:6px}
details.loderoot>summary{display:flex;align-items:center;gap:6px;list-style:none;min-height:var(--hit-min);padding:4px 2px;font-size:13px;color:var(--wb-ink-primary)}
details.loderoot>summary::-webkit-details-marker{display:none}
details.loderoot>summary::before{content:'▸';font-size:10px;color:var(--wb-ink-tertiary)}
details.loderoot[open]>summary::before{content:'▾'}
.lodecardname{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;font-weight:500}
.lodecount{font-size:11px;color:var(--wb-ink-tertiary);flex:none}
details.lodelode{margin:2px 0 4px 8px;border-left:1px solid var(--wb-border-hairline);padding-left:8px}
details.lodelode>summary{display:flex;align-items:center;gap:6px;list-style:none;min-height:var(--hit-min);padding:3px 0;font-size:12px;color:var(--wb-ink-secondary)}
details.lodelode>summary::-webkit-details-marker{display:none}
.lodelname{flex:1;min-width:0;overflow-wrap:anywhere}
.lodebadge{flex:none;display:inline-block;padding:1px 5px;border:1px solid var(--wb-tag-border);border-radius:var(--radius-sm);background:var(--wb-tag-bg);color:var(--wb-tag-fg);font-size:10px;line-height:1.35}
.lodebadge.aligned{background:var(--wb-success-bg);border-color:var(--wb-success-border);color:var(--wb-success-fg)}
.lodebadge.converged{background:var(--wb-warn-bg);border-color:var(--wb-warn-border);color:var(--wb-warn-fg)}
.lodebody{margin:4px 0 8px;padding:8px;max-height:180px;overflow:auto;white-space:pre-wrap;background:var(--wb-code-bg);border:1px solid var(--wb-code-border);border-radius:var(--radius-sm);color:var(--wb-code-fg);font:12px/1.55 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace}
.sideDebug{flex:none;border-top:1px solid var(--wb-border-hairline);padding:0 12px;font-size:12px;color:var(--wb-ink-secondary)}
.sideDebug>summary{display:flex;align-items:center;gap:6px;list-style:none;min-height:44px;padding:3px 0;font-size:11px;color:var(--wb-ink-secondary)}
.sideDebug>summary::-webkit-details-marker{display:none}
.sideDebug>summary::before{content:'▸';font-size:10px;color:var(--wb-ink-tertiary)}
.sideDebug[open]>summary::before{content:'▾'}
#proc{max-height:200px;overflow:auto;padding-bottom:8px}
#proc details.node{margin:3px 0}
#proc details.node>summary{min-height:24px;font-size:11px;color:var(--wb-ink-secondary)}
#proc pre{margin:4px 0;padding:6px;white-space:pre-wrap;overflow-wrap:anywhere;background:var(--wb-code-bg);border:1px solid var(--wb-code-border);border-radius:var(--radius-sm);font:11px/1.45 ui-monospace,Menlo,monospace;color:var(--wb-code-fg)}
.sideFoot{flex:none;border-top:1px solid var(--wb-border-hairline);padding:8px 12px 10px;display:flex;flex-direction:column;gap:2px;font-size:11px;color:var(--wb-ink-tertiary)}
#note{min-height:16px;color:var(--wb-ink-secondary);overflow-wrap:anywhere}
main#chat{min-width:0;min-height:0;display:flex;flex-direction:column;background:var(--wb-surface-canvas);position:relative;overflow:hidden}
#turnOverview{position:absolute;top:66px;right:12px;z-index:8;display:block;width:var(--overview-hit-size);height:min(calc(var(--overview-inset) * 2 + var(--overview-count, 2) * var(--overview-ladder-pitch)), var(--overview-ladder-max-block))}
#turnOverviewTrack{display:flex;flex-direction:column;width:var(--overview-hit-size);height:100%;max-height:var(--overview-ladder-max-block);padding:var(--overview-inset) 0;overflow-y:auto;box-sizing:border-box;border-radius:var(--radius-md)}
.turn-overview-mark{flex:0 0 auto;display:block;width:var(--overview-hit-size);height:var(--overview-ladder-pitch);min-height:0;margin:0;padding:0;border:0;border-radius:0;background:var(--sys-overview-mark);color:var(--sys-canvas);font:inherit;font-size:11px;line-height:var(--overview-ladder-pitch);cursor:pointer}
.turn-overview-mark[aria-current="true"]{background:var(--sys-brand);color:var(--brand-fg)}
@media (max-width:1199px){#turnOverview{display:none}}
#topbar{height:54px;flex:none;display:flex;align-items:center;gap:12px;padding:0 16px;border-bottom:1px solid var(--wb-border-hairline);background:var(--wb-surface-canvas);min-width:0}
#sideToggle{display:none;flex:none;width:var(--hit-min);min-height:var(--hit-min);padding:0;align-items:center;justify-content:center;font-size:18px;background:transparent;border-color:transparent}
.convhead{display:flex;align-items:center;gap:8px;min-width:0;flex:0 1 auto;max-width:clamp(140px,32vw,360px)}
.convlabel{font-size:11px;color:var(--wb-ink-tertiary);flex:none;letter-spacing:.04em}
#convTitle{margin:0;font-size:14px;font-weight:600;line-height:24px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;min-width:0;color:var(--wb-ink-primary)}
.spacer{flex:1;min-width:4px}
.pill{display:inline-flex;align-items:center;gap:6px;flex:none;font-size:12px;line-height:18px;padding:4px 10px;border:1px solid var(--wb-tag-border);border-radius:999px;background:var(--wb-tag-bg);color:var(--wb-tag-fg);white-space:nowrap}
.pill::before{content:'●';font-size:9px;line-height:1}
.pill.busy{background:var(--wb-running-bg);border-color:var(--wb-running-border);color:var(--wb-running-fg)}
.pill.danger{background:var(--wb-danger-bg);border-color:var(--wb-danger-border);color:var(--wb-danger-fg)}
#ctx,#round{flex:none;font-size:11px;color:var(--wb-ink-secondary);white-space:nowrap}
#ctx.warn{color:var(--wb-danger-fg)}
.themetoggle{flex:none;min-height:var(--hit-min);padding:6px 10px;font-size:12px;white-space:nowrap}
#transcriptWrap{flex:1;min-height:0;position:relative;display:flex;min-width:0}
#transcript{flex:1;min-width:0;min-height:0;overflow:auto;padding:16px 24px 12px;scroll-padding-bottom:160px}
#transcript[data-focus-scroll]{padding:var(--focus-ring-reach) 24px 12px;margin:calc(var(--focus-ring-reach) * -1) 0 0;scroll-padding:var(--focus-ring-reach) 0 160px}
#chatView{width:100%;min-width:0}
#messages,#live{max-width:var(--chat-col);width:100%;margin:0 auto}
#live{min-height:0}
#jumpLatest{position:absolute;left:50%;bottom:12px;transform:translateX(-50%);z-index:12;min-height:var(--hit-min);padding:8px 14px;border-radius:999px;background:var(--wb-surface-overlay);color:var(--wb-ink-primary);border:1px solid var(--wb-border-structural);box-shadow:var(--shadow);font-size:12px;white-space:nowrap}
#jumpLatest[data-state='hover']{background:var(--wb-row-hover)}
.msg{max-width:100%;width:100%;margin:16px 0;padding:0;border:0;border-radius:0;background:transparent;white-space:pre-wrap;overflow-wrap:anywhere}
.msg.user{margin:16px 0 16px auto;width:fit-content;max-width:min(70%,620px);padding:12px 14px;border:1px solid var(--wb-border-user-bubble);border-radius:var(--radius-lg);background:var(--wb-surface-user-bubble);text-align:left;line-height:1.6}
.msg .who{display:none}
.msg.live .who{display:block;font-size:11px;color:var(--wb-ink-tertiary);margin:0 0 4px 2px}
.final-answer{white-space:normal;overflow-wrap:anywhere}
.md{white-space:normal;line-height:1.72;max-width:100%;overflow-wrap:anywhere}
.md>p,.md>ul,.md>ol,.md>blockquote,.md>h1,.md>h2,.md>h3,.md>h4,.md>h5,.md>h6{max-width:var(--read-measure)}
.md h1,.md h2,.md h3,.md h4{line-height:1.35;margin:.9em 0 .35em}
.md p{margin:.5em 0}
.md ul,.md ol{margin:.45em 0;padding-left:1.35em}
.md li{margin:.2em 0}
.md blockquote{margin:.6em 0;padding:.1em 0 .1em 12px;border-left:3px solid var(--wb-border-structural);color:var(--wb-ink-secondary)}
.md code{background:var(--wb-code-bg);border:1px solid var(--wb-code-border);color:var(--wb-code-fg);padding:1px 4px;border-radius:var(--radius-sm);font:12px/1.4 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace}
.md pre.mdcode{width:100%;max-width:100%;margin:8px 0;padding:12px;overflow:auto;white-space:pre;background:var(--wb-code-bg);border:1px solid var(--wb-code-border);border-radius:var(--radius-md);color:var(--wb-code-fg);font:12px/1.5 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace}
.md pre.mdcode code{background:transparent;border:0;padding:0;font:inherit;color:inherit}
.md a{color:var(--wb-link);text-decoration:underline;text-underline-offset:2px}
.md a[data-state='hover']{color:var(--wb-link-hover)}
.mdtablewrap{width:100%;max-width:100%;overflow:auto;margin:8px 0}
.md table{border-collapse:collapse;min-width:60%;font-size:13px}
.md th,.md td{border:1px solid var(--wb-border-hairline);padding:6px 9px;text-align:left;vertical-align:top}
.md th{background:var(--wb-tag-bg);color:var(--wb-ink-primary);font-weight:600}
.md hr{border:0;border-top:1px solid var(--wb-border-hairline);margin:14px 0}
.tag{display:inline-block;font-size:10px;line-height:1.35;padding:1px 5px;border:1px solid var(--wb-tag-border);border-radius:var(--radius-sm);background:var(--wb-tag-bg);color:var(--wb-tag-fg);font-weight:500;letter-spacing:0;vertical-align:middle;white-space:nowrap;cursor:default}
.tag-user{color:var(--wb-ink-primary)}
.hashtag{display:inline-flex;align-items:center;padding:1px 8px;border:1px solid var(--wb-hashtag-border);border-radius:999px;background:var(--wb-hashtag-bg);color:var(--wb-hashtag-fg);font-size:11px;line-height:1.45;white-space:nowrap;vertical-align:baseline;cursor:default}
button.hashtag,a.hashtag{cursor:pointer}
button.hashtag[data-state='hover'],a.hashtag[data-state='hover']{background:var(--wb-hashtag-bg-hover)}
.claimref{position:relative;display:inline-flex;align-items:center;gap:2px;min-height:24px;padding:2px 4px;border:0;border-radius:var(--radius-sm);background:transparent;color:var(--wb-link);font:inherit;font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;text-decoration:underline;text-underline-offset:2px;cursor:pointer;vertical-align:baseline}
.claimref::after{content:'';position:absolute;inset:-10px -4px}
.claimref[data-state='hover']{color:var(--wb-link-hover);background:var(--wb-row-hover)}
.hintline{font-size:12px;color:var(--wb-ink-secondary);margin:8px 0 4px;max-width:var(--read-measure)}
.empty{font-size:12px;color:var(--wb-ink-secondary);padding:12px 0}
.usage-summary,.usum{font-size:11px;color:var(--wb-ink-tertiary);margin:6px 0 0 2px}
details.turnproc{margin:0 0 10px;padding:0}
details.turnproc>summary{display:flex;align-items:center;gap:6px;list-style:none;min-height:var(--proc-head);padding:0 0 6px;border-bottom:.5px solid var(--wb-border-hairline);cursor:pointer;color:var(--wb-ink-secondary);font-size:14px;line-height:24px}
details.turnproc>summary::-webkit-details-marker{display:none}
.ptitle{min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.psep{flex:none;width:1px;height:12px;background:var(--wb-border-hairline)}
.psum{min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;flex:1;color:var(--wb-ink-secondary)}
.pcount{flex:none;font-size:11px;color:var(--wb-ink-tertiary)}
.chev{flex:none;display:inline-flex;align-items:center;justify-content:center;width:14px;height:14px;margin-left:auto}
.pico{width:14px;height:14px;flex:none;color:currentColor}
details.turnproc>summary .chev,.pline>summary .chev{transition:transform .12s ease}
details.turnproc[open]>summary .chev,.pline[open]>summary .chev{transform:rotate(180deg)}
.mprocs{padding:2px 0 4px}
details.pline{margin:0}
details.pline>summary{display:flex;align-items:center;gap:5px;list-style:none;min-height:var(--proc-row);padding:2px 0;font-size:11px;line-height:18px;color:var(--wb-ink-secondary);cursor:pointer}
details.pline>summary::-webkit-details-marker{display:none}
details.pline>summary .pico{width:13px;height:13px;color:var(--wb-ink-tertiary)}
.pbody,.ctxbody{padding:4px 0 8px 19px;max-width:var(--read-measure)}
.mthink{margin:4px 0;padding:8px 10px;white-space:pre-wrap;overflow-wrap:anywhere;max-height:calc(var(--ctx-max) * 2);overflow:auto;background:var(--wb-code-bg);border:1px solid var(--wb-code-border);border-radius:var(--radius-sm);color:var(--wb-code-fg);font:12px/1.55 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace}
.psay{margin:6px 0 8px 19px;color:var(--wb-ink-secondary)}
.precord{margin:3px 0 3px 19px;font-size:11px;line-height:18px;color:var(--wb-ink-tertiary);white-space:pre-wrap;overflow-wrap:anywhere}
.turnctx{margin:0 0 10px}
.trsub{font-size:11px;color:var(--wb-ink-tertiary);margin:4px 0}
.trsub code,.trmeta code,.detailBody code{background:var(--wb-code-bg);border:1px solid var(--wb-code-border);border-radius:var(--radius-sm);padding:0 3px;font:11px ui-monospace,Menlo,monospace;color:var(--wb-code-fg)}
details.memretrieval{margin-top:2px}
details.memretrieval>summary{color:var(--wb-ink-secondary)}
.membody{padding:4px 0 8px 19px;max-width:var(--read-measure)}
.memstats{font-size:11px;color:var(--wb-ink-secondary);margin:2px 0 6px}
.memstats b{color:var(--wb-ink-primary);font-weight:600}
details.memitem{border-top:1px solid var(--wb-border-hairline)}
details.memitem>summary{display:flex;align-items:flex-start;gap:6px;list-style:none;min-height:24px;padding:4px 0;font-size:11px;line-height:18px;color:var(--wb-ink-secondary);cursor:pointer}
details.memitem>summary::-webkit-details-marker{display:none}
details.memitem>summary::before{content:'▸';font-size:10px;color:var(--wb-ink-tertiary);margin-top:3px;flex:none}
details.memitem[open]>summary::before{content:'▾'}
.mmain{min-width:0;flex:1}
.mexcerpt{display:block;color:var(--wb-ink-primary);overflow-wrap:anywhere}
.mmeta{display:block;font-size:10px;color:var(--wb-ink-tertiary);margin-top:1px;white-space:normal;overflow-wrap:anywhere}
.memdetail{padding:2px 0 8px 16px}
.memmeta{font-size:10px;color:var(--wb-ink-tertiary);margin-bottom:3px;overflow-wrap:anywhere}
.memtext{margin:2px 0 0;padding:8px;white-space:pre-wrap;overflow-wrap:anywhere;max-height:calc(var(--ctx-max) * 1.5);overflow:auto;background:var(--wb-code-bg);border:1px solid var(--wb-code-border);border-radius:var(--radius-sm);color:var(--wb-code-fg);font:11px/1.5 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace}
details.memdropped{margin-top:6px;border-top:1px solid var(--wb-border-hairline);padding-top:4px}
details.memdropped>summary{min-height:44px;display:flex;align-items:center;font-size:11px;color:var(--wb-warn-fg);list-style:none}
details.memdropped>summary::-webkit-details-marker{display:none}
.msg.user .tag{vertical-align:middle}
.tnote.pending{margin:4px 0;padding:4px 0;font-size:12px;color:var(--wb-ink-secondary)}
details.uusage{margin-top:6px;font-size:11px;color:var(--wb-ink-tertiary)}
details.uusage>summary{display:flex;flex-wrap:wrap;gap:4px 12px;align-items:center;min-height:44px;padding:2px 0;list-style:none;color:var(--wb-ink-secondary)}
details.uusage>summary::-webkit-details-marker{display:none}
.umodel{color:var(--wb-ink-secondary);font-weight:500}
.urows{padding:4px 0 8px}
.urow{padding:3px 0;line-height:1.5}
.approvalSlot{max-width:var(--chat-col);width:100%;margin:12px auto}
.approvalCard{border:1px solid var(--wb-warn-border);border-radius:var(--radius-md);background:var(--wb-warn-bg);color:var(--wb-ink-primary);padding:12px 14px;font-size:13px;line-height:1.55;white-space:normal;overflow-wrap:anywhere}
.approvalCard.danger,.approvalCard.fail{border-color:var(--wb-danger-border);background:var(--wb-danger-bg)}
.approvalCard.ok{border-color:var(--wb-success-border);background:var(--wb-success-bg)}
.approvalHead{display:flex;align-items:baseline;gap:8px;flex-wrap:wrap;margin-bottom:6px}
.approvalBadge{font-weight:700;color:var(--wb-warn-fg)}
.approvalCard.danger .approvalBadge,.approvalCard.fail .approvalBadge{color:var(--wb-danger-fg)}
.approvalCard.ok .approvalBadge{color:var(--wb-success-fg)}
.approvalSub{font-size:11px;color:var(--wb-ink-secondary)}
.approvalHint,.approvalScopeNote,.approvalNote{font-size:12px;color:var(--wb-ink-secondary);margin:6px 0}
.approvalScopeNote{color:var(--wb-ink-primary);font-weight:600}
.approvalAlert{margin:8px 0;padding:10px 12px;border:1px solid var(--wb-danger-border);border-radius:var(--radius-sm);background:var(--wb-danger-bg);color:var(--wb-danger-fg);font-weight:700}
.approvalGrid{display:grid;grid-template-columns:max-content minmax(0,1fr);gap:4px 12px;margin:8px 0}
.approvalGrid dt{color:var(--wb-ink-secondary);font-size:12px}
.approvalGrid dd{margin:0;min-width:0;overflow-wrap:anywhere}
.approvalGrid code,.approvalCmd{font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace}
.approvalCmdLabel{font-size:11px;color:var(--wb-ink-secondary);margin:8px 0 4px}
.approvalCmd{margin:0;padding:10px;white-space:pre-wrap;overflow-wrap:anywhere;background:var(--wb-code-bg);border:1px solid var(--wb-code-border);border-radius:var(--radius-sm);color:var(--wb-code-fg);font-size:12px;line-height:1.5}
.approvalResultJson{margin:6px 0;padding:8px;max-height:220px;overflow:auto;white-space:pre-wrap;overflow-wrap:anywhere;background:var(--wb-code-bg);border:1px solid var(--wb-code-border);border-radius:var(--radius-sm);color:var(--wb-code-fg);font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;font-size:12px;line-height:1.5}
.approvalActions{display:flex;gap:8px;align-items:center;flex-wrap:wrap;margin-top:10px}
.approvalResumeBtn{min-height:var(--hit-min);padding:6px 12px;border:1px solid var(--brand);border-radius:var(--radius-md);background:var(--brand);color:var(--brand-fg);font:inherit;font-weight:600;cursor:pointer;white-space:nowrap}
.approvalResumeBtn[data-state='hover']{filter:brightness(1.08)}
.approvalResumeBtn:disabled{background:var(--wb-tag-bg);border-color:var(--wb-tag-border);color:var(--wb-ink-disabled);cursor:not-allowed;filter:none}
.retryRow{display:flex;justify-content:flex-start;margin:8px 0 2px}
.retryLast{min-height:var(--hit-min);padding:0 12px;font-size:12px;line-height:18px;background:transparent;border:1px solid var(--wb-tag-border);border-radius:var(--radius-md);color:var(--wb-link);white-space:nowrap}
.retryLast[data-state='hover']{background:var(--wb-row-hover);color:var(--wb-link-hover)}
.retryLast:disabled{color:var(--wb-ink-disabled);border-color:var(--wb-border-hairline);background:transparent;opacity:.65}
.senderror{max-width:var(--read-measure);margin:12px auto;padding:10px 12px;border:1px solid var(--wb-danger-border);border-radius:var(--radius-md);background:var(--wb-danger-bg);color:var(--wb-danger-fg);font-size:13px;line-height:1.55}
.senderrorMain{display:flex;gap:8px;align-items:flex-start}
.senderrorIcon{flex:none;display:inline-flex;align-items:center;justify-content:center;width:18px;height:18px;margin-top:2px;border:1px solid var(--wb-danger-border);border-radius:50%;color:var(--wb-danger-fg);font-size:11px;font-weight:700}
.senderror strong{font-weight:600;color:var(--wb-danger-fg)}
.senderrorHint{color:var(--wb-ink-primary);font-size:12px;margin-top:2px;display:flex;align-items:center;gap:4px;flex-wrap:wrap}
.inlineAction{min-height:var(--hit-min);padding:0 8px;border:0;background:transparent;color:var(--wb-link);text-decoration:underline;text-underline-offset:2px;font:inherit}
.inlineAction[data-state='hover']{color:var(--wb-link-hover);background:transparent}
.errdiag{margin-top:6px;border-top:1px solid var(--wb-danger-border);padding-top:4px}
.errdiag>summary{min-height:44px;display:flex;align-items:center;cursor:pointer;font-size:11px;color:var(--wb-ink-secondary);list-style:none}
.errdiag>summary::-webkit-details-marker{display:none}
.errraw{margin:4px 0 0;padding:8px;max-height:220px;overflow:auto;white-space:pre-wrap;overflow-wrap:anywhere;background:var(--wb-code-bg);border:1px solid var(--wb-code-border);border-radius:var(--radius-sm);color:var(--wb-code-fg);font:11px/1.45 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace}
.errdiagActions{display:flex;justify-content:flex-end;margin-top:2px}
#composerDock{flex:none;width:100%;max-width:calc(var(--composer-col) + 48px);margin:0 auto;padding:0 24px 12px;min-width:0}
#working{min-height:22px;padding:2px 2px 4px;display:flex;align-items:center;gap:6px;font-size:12px;line-height:18px;color:var(--wb-running-fg)}
#working:empty{display:none}
#composer{width:100%;background:var(--wb-surface-composer);border:1px solid var(--wb-border-structural);border-radius:var(--radius-lg);padding:8px 10px 8px 12px;display:flex;flex-direction:column;gap:8px;box-shadow:0 2px 8px rgba(0,0,0,.06)}
#inp{display:block;width:100%;min-height:36px;max-height:var(--composer-input-max);resize:none;overflow-y:hidden;background:transparent;color:var(--wb-ink-primary);border:0;border-radius:var(--radius-sm);outline:0;padding:4px 2px;margin:0;font:inherit;line-height:24px}
#inp::placeholder{color:var(--wb-ink-placeholder);opacity:1}
#inp:focus-visible{outline:none}
.composerTools{display:flex;align-items:center;gap:8px;min-width:0;flex-wrap:nowrap}
.composerTools .spacer{flex:1 1 auto;min-width:4px}
#modelNow{flex:1 1 auto;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;font-size:11px;color:var(--wb-ink-secondary)}
#queueBtn{flex:none;min-height:var(--hit-min);padding:6px 10px;font-size:12px;white-space:nowrap;background:var(--wb-tag-bg);border-color:var(--wb-border-structural);color:var(--wb-ink-primary)}
#queueBtn[data-state='hover']{background:var(--wb-row-hover)}
#send{flex:none;min-height:var(--hit-min);min-width:72px;padding:8px 16px;background:var(--brand);border-color:var(--brand);color:var(--brand-fg);font-weight:600;white-space:nowrap}
#send[data-state='hover']{filter:brightness(1.08)}
#send:disabled{background:var(--wb-tag-bg);border-color:var(--wb-tag-border);color:var(--wb-ink-disabled);opacity:1}
.composerHint{padding:0 2px;font-size:11px;line-height:16px;color:var(--wb-ink-secondary)}
.modeldd{position:relative;flex:none;min-width:0}
.modeldd>summary{display:inline-flex;align-items:center;gap:4px;list-style:none;padding:0 10px;min-height:var(--hit-min);border:1px solid var(--wb-tag-border);border-radius:999px;background:var(--wb-tag-bg);color:var(--wb-ink-primary);font-size:11px;white-space:nowrap;cursor:pointer}
.modeldd>summary::-webkit-details-marker{display:none}
.modeldd>summary::after{content:'▾';color:var(--wb-ink-tertiary);font-size:10px}
.modeldd>summary[data-state='hover']{background:var(--wb-row-hover)}
.modelmenu{position:absolute;left:0;top:calc(100% + 4px);z-index:60;width:min(320px,calc(100vw - 32px));max-height:420px;overflow:auto;background:var(--wb-surface-overlay);border:1px solid var(--wb-border-structural);border-radius:var(--radius-md);box-shadow:var(--shadow);padding:4px}
.modelmenu.up{top:auto;bottom:calc(100% + 4px)}
.modelsec{padding:6px 8px 3px;font-size:10px;line-height:1.35;color:var(--wb-ink-tertiary);text-transform:none}
.modelopt{display:block;width:100%;min-height:var(--hit-min);padding:5px 8px;border:1px solid transparent;border-radius:var(--radius-sm);background:transparent;color:var(--wb-ink-primary);font-size:12px;line-height:1.4;text-align:left}
.modelopt[data-state='hover']{background:var(--wb-row-hover)}
.modelopt.on{border-color:var(--wb-tag-border);background:var(--wb-tag-bg);box-shadow:inset 2px 0 0 var(--wb-row-selected-indicator)}
.modelopt.on::before{content:'✓ ';color:var(--wb-link)}
.modelopt small{display:block;font-size:10px;color:var(--wb-ink-tertiary);margin-top:1px}
.modelopt:disabled{color:var(--wb-ink-disabled);opacity:.65}
.modelmenuFoot{display:flex;justify-content:flex-end;padding:4px 2px 0;border-top:1px solid var(--wb-border-hairline);margin-top:4px}
.modelmenuFoot button{min-height:var(--hit-min);font-size:11px;padding:5px 10px}
#detailPanel{display:none;min-width:0;min-height:0;flex-direction:column;border-left:1px solid var(--wb-border-structural);background:var(--wb-surface-overlay);overflow:hidden;height:100vh;height:100dvh}
#app.detail-open #detailPanel{display:flex}
.detailHead{flex:none;display:flex;align-items:flex-start;justify-content:space-between;gap:12px;padding:12px 16px 8px;border-bottom:1px solid var(--wb-border-hairline)}
.detailEyebrow{font-size:11px;color:var(--wb-ink-tertiary)}
#detailTitle{margin:2px 0 0;font-size:14px;line-height:24px;font-weight:600;overflow-wrap:anywhere;color:var(--wb-ink-primary)}
.detailClose{flex:none;min-height:var(--hit-min);padding:6px 10px;font-size:12px}
#traceMeta{flex:none;padding:8px 16px;font-size:12px;color:var(--wb-ink-secondary);overflow-wrap:anywhere;border-bottom:1px solid var(--wb-border-hairline)}
.detailBody{flex:1;min-height:0;overflow:auto;padding:12px 16px 24px}
#detailScrim,#sideScrim{display:none}
#traceBody details.tsec{margin:8px 0;padding:0}
#traceBody details.tsec>summary{display:flex;align-items:center;gap:6px;min-height:var(--hit-min);list-style:none;cursor:pointer;font-size:12px;font-weight:600;color:var(--wb-ink-primary)}
#traceBody details.tsec>summary::-webkit-details-marker{display:none}
#traceBody details.tsec>summary::before{content:'▸';font-size:10px;color:var(--wb-ink-tertiary)}
#traceBody details.tsec[open]>summary::before{content:'▾'}
.tsum{font-weight:400;color:var(--wb-ink-tertiary);font-size:11px;margin-left:auto}
.traw{margin:6px 0;border-top:1px solid var(--wb-border-hairline);padding-top:4px}
.traw>summary,.tnode>summary,.ttool>summary,.mgroup>summary{min-height:var(--hit-min);display:flex;align-items:center;gap:6px;cursor:pointer;font-size:11px;color:var(--wb-ink-secondary);list-style:none}
.traw>summary::-webkit-details-marker,.tnode>summary::-webkit-details-marker,.ttool>summary::-webkit-details-marker,.mgroup>summary::-webkit-details-marker{display:none}
.tnode,.ttool,.mgroup{margin:4px 0;border-top:1px solid var(--wb-border-hairline);padding-top:4px}
.tnode{scroll-margin-top:16px;border-radius:var(--radius-sm)}
.tnode.focus{background:var(--wb-highlight-bg);color:var(--wb-highlight-fg);outline:1px solid var(--wb-link);padding-left:4px;padding-right:4px}
.tnode pre,.tpre{margin:4px 0;padding:8px;white-space:pre-wrap;overflow-wrap:anywhere;max-height:320px;overflow:auto;background:var(--wb-code-bg);border:1px solid var(--wb-code-border);border-radius:var(--radius-sm);color:var(--wb-code-fg);font:11px/1.5 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace}
.trsummary{border:1px solid var(--wb-border-hairline);border-radius:var(--radius-md);padding:8px 10px;background:var(--wb-surface-context);margin:8px 0}
.trqrow{display:flex;gap:8px;align-items:flex-start;margin:3px 0;font-size:12px;line-height:1.55}
.trlabel{flex:none;width:64px;color:var(--wb-ink-tertiary);font-size:11px;padding-top:1px}
.trquery{min-width:0;overflow-wrap:anywhere;color:var(--wb-ink-primary)}
.trtags{display:flex;flex-wrap:wrap;gap:4px;min-width:0}
.trtag{display:inline-block;font-size:10px;line-height:1.35;padding:1px 5px;border:1px solid var(--wb-tag-border);border-radius:var(--radius-sm);background:var(--wb-tag-bg);color:var(--wb-tag-fg)}
.trwarn{color:var(--wb-danger-fg);font-size:12px;margin:6px 0}
.ctxstats{font-size:11px;color:var(--wb-ink-secondary);margin:4px 0 6px;padding:6px 8px;border:1px solid var(--wb-border-hairline);border-radius:var(--radius-sm);background:var(--wb-surface-context);overflow-wrap:anywhere}
.ctxempty{padding:6px 0;font-size:11px;color:var(--wb-ink-tertiary)}
.mscope{margin:6px 0}
.mscopeHead{font-size:11px;color:var(--wb-ink-secondary);margin:4px 0}
.mscopeTag{display:inline-block;margin-right:4px;padding:1px 5px;border:1px solid var(--wb-tag-border);border-radius:var(--radius-sm);background:var(--wb-tag-bg);color:var(--wb-tag-fg);font-size:10px;line-height:1.35}
.mfgoverflow{font-size:11px;color:var(--wb-ink-tertiary);padding:4px 0 2px}
details.turnproc .memitem{margin:0}
@media (max-width:1100px) and (min-width:841px){#ctx{display:none}}
@media (max-width:1460px){#app.detail-open #round{display:none}}
@media (max-width:1199px){
 #app.detail-open{grid-template-columns:var(--side-w) minmax(0,1fr)}
 #detailPanel{display:none;position:fixed;inset:0 0 0 auto;width:min(520px,100vw);z-index:40;box-shadow:var(--shadow)}
 #app.detail-open #detailPanel{display:flex}
 #detailScrim{display:none;position:fixed;inset:0;background:var(--overlay);z-index:35}
 #app.detail-open #detailScrim{display:block}
}
@media (max-width:840px){
 #app,#app.detail-open{grid-template-columns:minmax(0,1fr)}
 #side{position:fixed;inset:0 auto 0 0;width:var(--side-w);max-width:85vw;z-index:50;transform:translateX(-100%);visibility:hidden;transition:transform .12s ease,visibility 0s linear .12s;box-shadow:var(--shadow)}
 #app.side-open #side{transform:none;visibility:visible;transition:transform .12s ease,visibility 0s linear 0s}
 #sideClose{display:inline-flex}
 .convhead{max-width:calc(100vw - 264px)}
 #sideScrim{display:none;position:fixed;inset:0;background:var(--overlay);z-index:45}
 #app.side-open #sideScrim{display:block}
 #sideToggle{display:inline-flex}
 #topbar{padding:0 10px;gap:8px}
 #ctx,#round,.convlabel,#topbar #ctx{display:none}
 #transcript{padding:12px 12px 10px}
 #transcript[data-focus-scroll]{padding:var(--focus-ring-reach) 12px 10px}
 .msg.user{max-width:92%}
 #composerDock{max-width:calc(var(--composer-col) + 20px);padding:0 10px 10px}
 #modelNow{display:none}
 .modelmenu{width:min(300px,calc(100vw - 20px))}
 #topbar .pill{max-width:44vw;overflow:hidden;text-overflow:ellipsis}
}
@media (max-width:720px){
 #messages,#live{max-width:100%}
 .md>p,.md>ul,.md>ol,.md>blockquote,.md>h1,.md>h2,.md>h3,.md>h4,.md>h5,.md>h6,.pbody,.ctxbody,.hintline,.senderror{max-width:100%}
}
@media (max-width:480px){
 #composerDock{padding:0 8px 8px}
 .composerTools{gap:6px}
 #queueBtn{padding:6px 8px}
 #send{min-width:64px;padding:8px 12px}
 .modeldd>summary{padding:0 8px}
}
@media (prefers-reduced-motion:reduce){
 *,*::before,*::after{scroll-behavior:auto!important;transition:none!important;animation:none!important}
}
</style>
</head>
<body>
<div id="app">
<aside id="side" aria-label="体验与主题卡">
  <div class="sideBrand"><span class="brand">Cellrix</span><small>Helix 工作台</small><button id="sideClose" type="button" aria-label="关闭经历侧栏">✕</button></div>
  <section id="sess" aria-label="经历与轮次"></section>
  <section id="lode" aria-label="主题卡"></section>
  <details id="process" class="sideDebug" style="display:none"><summary>调试 · 状态投影 · <span id="procN">0</span> 项</summary><div id="proc"></div></details>
  <div class="sideFoot"><div id="note" role="status" aria-live="polite"></div><div>只读观察 + 动作桥</div></div>
</aside>
<main id="chat" aria-label="对话">
  <header id="topbar" data-focus-clip>
    <button id="sideToggle" type="button" aria-label="打开经历侧栏" aria-controls="side" aria-expanded="false">☰</button>
    <div class="convhead"><span class="convlabel">会话</span><h1 id="convTitle">新对话</h1></div>
    <span id="pill" class="pill">连接中…</span>
    <span class="spacer"></span>
    <span id="ctx" class="hint"></span>
    <span id="round" class="hint"></span>
    <button id="themeBtn" type="button" class="themetoggle">◐ 自动</button>
  </header>
    <nav id="turnOverview" aria-label="回合索引" hidden>
      <div id="turnOverviewTrack"></div>
    </nav>
  <div id="transcriptWrap">
    <div id="transcript" data-focus-scroll>
      <div id="chatView">
        <div id="messages" class="msg-ai" role="log" aria-live="polite" aria-relevant="additions text"></div>
        <div id="live" aria-live="polite"></div>
        <div id="approvalSlot" class="approvalSlot" aria-live="polite"></div>
      </div>
    </div>
    <button id="jumpLatest" type="button" hidden>回到最新 ↓</button>
  </div>
  <div id="composerDock">
    <div id="working" aria-live="polite"></div>
    <div id="composer" class="composer-card" data-focus-owner>
      <textarea id="inp" rows="1" data-focus-input placeholder="给 Helix 发消息…（Enter 发送，Shift+Enter 换行）" aria-label="消息输入"></textarea>
      <div class="composerTools">
        <details id="modelDd" class="modeldd"><summary id="modelBtn" aria-label="模型选择"><span id="modelLabel">模型</span></summary><div id="modelMenu" class="modelmenu"></div></details>
        <span id="modelNow" class="hint"></span>
        <span class="spacer"></span>
        <button id="queueBtn" type="button" hidden>本轮结束后发送</button>
        <button id="send" type="button" disabled>发送</button>
      </div>
      <div id="queueHint" class="composerHint" hidden>生成中：Enter 或点「本轮结束后发送」都排在当前回答结束后发送，不会打断当前回答。</div>
    </div>
  </div>
</main>
<aside id="detailPanel" aria-label="本轮详情">
  <div class="detailHead">
    <div><div class="detailEyebrow">技术证据</div><h2 id="detailTitle">本轮详情</h2></div>
    <button id="detailClose" type="button" class="detailClose" aria-label="关闭本轮详情">关闭</button>
  </div>
  <div id="traceMeta" class="trmeta"></div>
  <div id="traceBody" class="detailBody"></div>
</aside>
<div id="sideScrim"></div>
<div id="detailScrim"></div>
</div>
<script>
const $=(id)=>document.getElementById(id);
const SEND_KEY='__SEND_KEY__';
const esc=(s)=>String(s).replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const reduceMotion=()=>{ try{ return window.matchMedia&&window.matchMedia('(prefers-reduced-motion: reduce)').matches; }catch(e){ return false; } };
const isSheet=()=>{ try{ return window.matchMedia&&window.matchMedia('(max-width:1199px)').matches; }catch(e){ return false; } };
let lastStable='', lastState=null, openRoots=new Set(), turnCache={}, loading={}, sending=false, sendQueue=[], localEcho=null, selectedTurn='', treeSig='';
let sendError=null, sendStartedAt=0, sendSeq=0, detailSeq=0, detailReturnFocus=null, detailReturnPeriod='', detailReturnKind='';
let lodestone=null, lodeLoading=false, lodeOpen=new Set(), lodeBodyCache={};
let llmOptions=null, llmLoading=false, modelPending=false, modelDraftChoice='', modelDraftUntil=0, modelSupplier='';
let live=null, liveRaf=0, processByAnchor={}, latestEnrichTried='', sessionIndex=null, sessionIndexP=null, currentRoot='';
let resumeInFlight=false, approvalCopyNote='', approvalActionError='', approvalShownId='';
try{ processByAnchor=JSON.parse(localStorage.getItem('cellrix.proc.v3')||'{}'); }catch(e){}
let processHydrateTried=new Set();
/* IX-03 single transient state: focus > active > hover > default (disabled/busy stay semantic attributes). */
const STATE_SEL='button,summary,.turn,textarea,a,.claimref';
function refreshState(el){ if(!el||!el.matches||!el.matches(STATE_SEL)) return; const s=(el.disabled||el.getAttribute('aria-busy')==='true')?'default':el._stActive?'active':el._stFocus?'focus':el._stHover?'hover':'default'; if(el.dataset.state!==s) el.dataset.state=s; }
function stateTarget(e){ const t=e.target; return t&&t.closest?t.closest(STATE_SEL):null; }
document.addEventListener('pointerover',e=>{ const el=stateTarget(e); if(!el||(e.relatedTarget&&el.contains(e.relatedTarget))) return; el._stHover=true; refreshState(el); });
document.addEventListener('pointerout',e=>{ const el=stateTarget(e); if(!el||(e.relatedTarget&&el.contains(e.relatedTarget))) return; el._stHover=false; refreshState(el); });
document.addEventListener('pointerdown',e=>{ const el=stateTarget(e); if(!el||el.disabled) return; el._stActive=true; refreshState(el); });
function clearActive(){ document.querySelectorAll('.turn,button,summary,textarea,a,.claimref').forEach(el=>{ if(el._stActive){ el._stActive=false; refreshState(el); } }); }
document.addEventListener('pointerup',clearActive); document.addEventListener('pointercancel',clearActive); window.addEventListener('blur',clearActive);
document.addEventListener('focusin',e=>{ const el=stateTarget(e); if(!el) return; let fv=true; try{ fv=el.matches(':focus-visible'); }catch(x){} if(fv){ el._stFocus=true; refreshState(el); } });
document.addEventListener('focusout',e=>{ const el=stateTarget(e); if(!el) return; el._stFocus=false; refreshState(el); });
document.addEventListener('keydown',e=>{ if(e.key!=='Enter'&&e.key!==' ') return; const el=stateTarget(e); if(!el||el.disabled||el.tagName==='TEXTAREA') return; el._stActive=true; refreshState(el); });
document.addEventListener('keyup',e=>{ if(e.key!=='Enter'&&e.key!==' ') return; clearActive(); });
const phaseCN={Perception:'感知',PreAssessment:'预评估',MemoryRetrieval:'检索记忆',Reasoning:'推理',ReflexCheck:'自检',Execution:'执行',Reflection:'反思',HITL:'等待确认'};
const modeCN={partner:'协作',driving:'直驱',survival:'自主'};
function activityCN(a){ if(!a) return ''; if(a.startsWith('tool:')) return '调用 '+a.slice(5).trim(); return phaseCN[a]||a; }
function nodeBody(c){
 if(c===null||c===undefined) return '';
 if(typeof c==='string') return c;
 if(typeof c.text==='string') return c.text;
 if(Array.isArray(c.tags)) return c.tags.map(t=>[t.label,t.state,t.meta,t.source].filter(Boolean).join(' · ')).join('\n');
 if(Array.isArray(c.branches)) return c.branches.join('\n');
 return JSON.stringify(c,null,2);
}
function mdInline(s){
 let codes=[]; let x=esc(s);
 x=x.replace(/`([^`\n]+)`/g,function(m,c){ codes.push('<code>'+esc(c)+'</code>'); return '\u0000'+(codes.length-1)+'\u0000'; });
 x=x.replace(/(?<!!)\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/g,function(m,label,url){ return '<a href="'+url+'" target="_blank" rel="noopener noreferrer">'+label+'</a>'; });
 x=x.replace(/(^|[\s(（；;，,。：:])(#[A-Za-z0-9_\u4e00-\u9fff-]{1,24})/g,'$1<span class="hashtag">$2</span>');
 x=x.replace(/\*\*([^*\n]+)\*\*/g,'<strong>$1</strong>').replace(/(^|[^*])\*([^*\n]+)\*/g,'$1<em>$2</em>').replace(/~~([^~\n]+)~~/g,'<del>$1</del>');
 return x.replace(/\u0000(\d+)\u0000/g,function(m,i){return codes[Number(i)]||'';}); }
function mdBlocks(src){
 const lines=String(src||'').replace(/\r\n?/g,'\n').split('\n'); const out=[]; let i=0;
 const tableAt=(j)=>lines[j].includes('|')&&j+1<lines.length&&/^\s*\|?\s*:?-{3,}:?\s*(\|\s*:?-{3,}:?\s*)+\|?\s*$/.test(lines[j+1]);
 while(i<lines.length){ const ln=lines[i];
  if(/^\s*$/.test(ln)){i++;continue;}
  if(/^\s*```/.test(ln)){ i++; const cb=[]; while(i<lines.length&&!/^\s*```/.test(lines[i])) cb.push(lines[i++]); if(i<lines.length)i++; out.push('<pre class="mdcode"><code>'+esc(cb.join('\n'))+'</code></pre>'); continue; }
  const h=/^(#{1,6})\s+(.*)$/.exec(ln); if(h){ out.push('<h'+h[1].length+'>'+mdInline(h[2])+'</h'+h[1].length+'>'); i++; continue; }
  if(/^\s*(?:-{3,}|\*{3,}|_{3,})\s*$/.test(ln)){ out.push('<hr>'); i++; continue; }
  if(/^\s*>/.test(ln)){ const q=[]; while(i<lines.length&&/^\s*>/.test(lines[i])) q.push(lines[i++].replace(/^\s*>\s?/,'')); out.push('<blockquote>'+mdBlocks(q.join('\n'))+'</blockquote>'); continue; }
  if(/^\s*(?:[-*+]|\d+\.)\s+/.test(ln)){ const ordered=/^\s*\d+\./.test(ln); const items=[]; while(i<lines.length&&/^\s*(?:[-*+]|\d+\.)\s+/.test(lines[i])) items.push(lines[i++].replace(/^\s*(?:[-*+]|\d+\.)\s+/,'')); out.push('<'+(ordered?'ol':'ul')+'>'+items.map(t=>'<li>'+mdInline(t)+'</li>').join('')+'</'+(ordered?'ol':'ul')+'>'); continue; }
  if(tableAt(i)){ const cells=(line)=>{ let t=line.trim(); if(t.startsWith('|'))t=t.slice(1); if(t.endsWith('|'))t=t.slice(0,-1); return t.split('|').map(x=>mdInline(x.trim())); }; const hd=cells(lines[i]); i+=2; const rows=[]; while(i<lines.length&&lines[i].trim()!==''&&lines[i].includes('|')) rows.push(cells(lines[i++])); out.push('<div class="mdtablewrap"><table><thead><tr>'+hd.map(c=>'<th>'+c+'</th>').join('')+'</tr></thead><tbody>'+rows.map(r=>'<tr>'+r.map(c=>'<td>'+c+'</td>').join('')+'</tr>').join('')+'</tbody></table></div>'); continue; }
  const pp=[]; while(i<lines.length && lines[i].trim()!=='' && !/^(#{1,6})\s|^\s*```|^\s*>|^\s*(?:[-*+]|\d+\.)\s+|^\s*(?:-{3,}|\*{3,}|_{3,})\s*$/.test(lines[i]) && !tableAt(i)) pp.push(lines[i++]); if(!pp.length){ i++; continue; } out.push('<p>'+pp.map(mdInline).join('<br>')+'</p>');
 }
 return out.join('\n');
}
const mdCache=new Map();
function md(src){ const key=String(src||''); if(mdCache.has(key)) return mdCache.get(key); let html=''; try{ html=mdBlocks(key); }catch(e){ html='<pre>'+esc(key)+'</pre>'; } if(mdCache.size>120) mdCache.delete(mdCache.keys().next().value); mdCache.set(key,html); return html; }
function statusContent(v){ const n=v&&v.nodes&&v.nodes.find(x=>x.id==='status'); return (n&&n.content)||{}; }
function prefValue(p){ if(!p||!p.mode) return 'default'; if(p.mode==='auto') return 'auto'; if(p.mode==='group') return 'group|'+(p.group_id||''); if(p.mode==='manual') return 'manual|'+(p.supplier_id||'')+'|'+(p.model_id||''); return 'default'; }
function modelOptionLabel(m){ const win=m.capabilities&&m.capabilities.context_window; const name=(m.display_name&&m.display_name!==m.model_id)?(m.display_name+' ('+m.model_id+')'):m.model_id; return name+' · '+(win?Math.round(win/1024)+'K':'窗口未知'); }
function modelGroupName(id){ const g=((llmOptions&&llmOptions.routing_groups)||[]).find(x=>x.id===id); return g?(g.display_name||g.id):id; }
function supplierStateSuffix(id){ const s=((llmOptions&&llmOptions.suppliers)||[]).find(x=>x.supplier_id===id); if(!s||!s.connection_state) return ''; const m={not_connected:'未连接',waiting_for_human:'等待人类授权',authorized:'已认证（仅授权）',canceled:'已取消',expired:'已过期',revoked:'已吊销',failed:'失败',superseded:'已被新授权取代'}; return ' · '+(m[s.connection_state]||s.connection_state); }
function modelChoiceLabel(val){ if(val==='default') return '默认'; if(val==='auto') return '自动'; if(val.startsWith('group|')) return '组 · '+modelGroupName(val.slice(6)); if(val.startsWith('manual|')){ const ps=val.split('|'); const mid=ps.slice(2).join('|'); const m=((llmOptions&&llmOptions.models)||[]).find(x=>(x.supplier_id||'')===ps[1]&&x.model_id===mid); return (m&&m.display_name)||mid; } return val; }
function renderModelOptions(){ const menu=$('modelMenu'); if(!menu) return; const cur=(lastState&&statusContent(lastState).model_preference)?prefValue(statusContent(lastState).model_preference):'default'; const val=(modelDraftChoice&&Date.now()<modelDraftUntil)?modelDraftChoice:cur; const supAvail=modelSupplier||((lastState&&statusContent(lastState).active_model)||{}).supplier_id||''; menu.innerHTML=''; const mk=(v,label,sub,disabled)=>{ const b=document.createElement('button'); b.type='button'; b.className='modelopt'+(v===val?' on':''); b.dataset.choice=v; b.disabled=!!disabled; b.setAttribute('role','menuitemradio'); b.setAttribute('aria-checked',v===val?'true':'false'); const l=document.createElement('span'); l.textContent=label; b.appendChild(l); if(sub){ const sm=document.createElement('small'); sm.textContent=sub; b.appendChild(sm); } menu.appendChild(b); return b; }; const sec=t=>{ const d=document.createElement('div'); d.className='modelsec'; d.textContent=t; menu.appendChild(d); };
 mk('default','默认','当前配置的模型');
 if(llmOptions&&llmOptions.ok){ mk('auto','自动','按真实问题选文本模型'); const gs=(llmOptions.routing_groups||[]); if(gs.length){ sec('偏好组'); for(const g of gs) mk('group|'+g.id,(g.display_name||g.id),(g.description||'')); } const by=new Map(); for(const m of (llmOptions.models||[])){ const k=m.supplier_id||'?'; if(!by.has(k)) by.set(k,[]); by.get(k).push(m); } for(const [sup,ms] of by){ sec('指定模型 · '+sup+supplierStateSuffix(sup)); const blocked=!!(supAvail&&sup!==supAvail); for(const m of ms) mk('manual|'+sup+'|'+m.model_id,modelOptionLabel(m),(blocked?'当前实例无凭据':(m.verified?'已验证':'未验证')+(m.tier?' · '+m.tier:'')),blocked); } }
 else if(llmOptions&&llmOptions.ok===false){ const d=document.createElement('div'); d.className='modelsec'; d.textContent='FlowModus 不可用：'+(llmOptions.error||'未连接'); menu.appendChild(d); }
 const foot=document.createElement('div'); foot.className='modelmenuFoot'; const rb=document.createElement('button'); rb.type='button'; rb.textContent='刷新列表'; rb.onclick=e=>{ e.preventDefault(); loadLlmOptions(); }; foot.appendChild(rb); menu.appendChild(foot);
 if($('modelDd')&&$('modelDd').open) placeModelMenu();
}
function renderModelBar(c){ const now=$('modelNow'); if(!now) return; const pref=(c&&c.model_preference)||null; const saved=prefValue(pref); let val=saved; if(modelDraftChoice&&Date.now()<modelDraftUntil){ if(saved===modelDraftChoice) modelDraftChoice=''; else val=modelDraftChoice; }
 $('modelLabel').textContent=modelChoiceLabel(val); $('modelBtn').setAttribute('aria-label','模型选择：'+modelChoiceLabel(val));
 const menu=$('modelMenu'); if(menu) for(const b of menu.querySelectorAll('.modelopt')) b.classList.toggle('on', b.dataset.choice===val);
 const act=(c&&c.active_model)||null; if(act&&act.supplier_id) modelSupplier=act.supplier_id; const cb=(c&&c.context_budget)||null; const bits=[];
 if(act) bits.push('实际 '+act.model); if(cb&&cb.model_window_tokens) bits.push('窗余 '+fmtN(Math.max(0,cb.model_remaining_tokens))); else bits.push('窗口未知');
 now.textContent=bits.join(' · ');
 const detail=(pref?('偏好 '+saved.replace(/\|/g,' / ')+' · 下一个 Turn 生效'):'默认（当前配置的模型）')+(act?' · 实际 '+(act.supplier_id?act.supplier_id+' / ':'')+act.model+(act.policy?' · '+act.policy:''):'')+(cb&&cb.model_window_tokens?' · 窗口 '+fmtN(cb.model_window_tokens)+(cb.model_output_reserve_tokens?'（预留输出 '+fmtN(cb.model_output_reserve_tokens)+'）':'')+' · 剩≈'+fmtN(Math.max(0,cb.model_remaining_tokens)):' · 窗口未知')+(act&&act.contract_digest?' · '+act.contract_digest:'');
 now.title=detail; $('modelBtn').title=detail;
}
function placeModelMenu(){ const dd=$('modelDd'), menu=$('modelMenu'); if(!dd||!menu) return; if(!dd.open){ menu.classList.remove('up'); menu.style.maxHeight=''; return; } const r=dd.getBoundingClientRect(); const below=Math.max(0,window.innerHeight-r.bottom-8); const above=Math.max(0,r.top-8); const wanted=Math.max(160,Math.min(menu.scrollHeight||0,420)); const up=below<wanted&&above>below; menu.classList.toggle('up',up); menu.style.maxHeight=Math.min(420,Math.max(96,up?above:below))+'px'; }
async function loadLlmOptions(){ if(llmLoading) return; llmLoading=true; try{ const r=await fetch('/api/llm-options',{cache:'no-store'}); llmOptions=await r.json(); }catch(e){ llmOptions={ok:false,error:String(e),models:[],routing_groups:[]}; } llmLoading=false; renderModelOptions(); if(lastState) renderModelBar(statusContent(lastState)); }
async function onModelSelect(val){ if(modelPending||!val) return; const p={};
 if(val==='default') p.mode='default';
 else if(val==='auto') p.mode='auto';
 else if(val.startsWith('group|')){ p.mode='group'; p.group_id=val.slice(6); }
 else if(val.startsWith('manual|')){ const ps=val.split('|'); p.mode='manual'; p.supplier_id=ps[1]||''; p.model_id=ps.slice(2).join('|'); }
 else return;
 const root=(lastState&&statusContent(lastState).conversation_root)||currentRoot||''; if(root) p.conversation_id=root;
 modelPending=true; const dd=$('modelDd'); if(dd) dd.open=false; $('note').textContent='正在保存模型选择…';
 try{ const r=await fetch('/api/action',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({action_id:'set_model_preference',parameters:p})}); const j=await r.json();
  if(j.ok){ modelDraftChoice=val; modelDraftUntil=Date.now()+6000; $('note').textContent='模型选择已保存；下一个 Turn 生效（当前 Turn 不受影响）'; lastStable=''; }
  else { $('note').textContent='模型选择失败：'+(j.error||j.detail||'?'); }
 }catch(e){ $('note').textContent='模型选择失败：'+String(e); }
 modelPending=false; if(lastState) renderModelBar(statusContent(lastState)); renderModelOptions();
}
function updateConvTitle(v){
 let title='';
 const c=v?statusContent(v):{}; const root=c.conversation_root||currentRoot||'';
 if(root&&sessionIndex&&sessionIndex.roots&&sessionIndex.roots[root]) title=sessionIndex.roots[root];
 if(!title&&root&&Array.isArray(turnCache[root])&&turnCache[root][0]){ const p=turnCache[root][0]; title=(p.name||p.preview||'').trim(); }
 if(!title&&v&&v.messages&&Array.isArray(v.messages.items)){ const first=v.messages.items.find(x=>x.role==='driver'); if(first&&first.text) title=String(first.text); }
 title=String(title||'').replace(/\s+/g,' ').trim();
 if(title.length>72) title=title.slice(0,72)+'…';
 if(!title) title='新对话';
 const el=$('convTitle'); if(el){ el.textContent=title; el.title=title; }
 document.title='Cellrix · '+title;
}
function refreshWorking(){
 const el=$('working'); if(!el) return;
 const act=activityCN((lastState&&lastState.activity)||'');
 if(sending){ const sec=sendStartedAt?Math.max(0,Math.floor((Date.now()-sendStartedAt)/1000)):0; el.textContent='Helix 正在工作'+(act?' · '+act:'')+(sec>=10?' · 已 '+sec+'s':(sec>0?' · 已 '+sec+'s':' …')); }
 else if(act){ el.textContent='Helix 正在工作 · '+act; }
 else { el.textContent=''; }
}
function renderStatus(v){
 const node=v.nodes.find(n=>n.id==='status'); const c=(node&&node.content)||{};
 const st=c.state||''; const mode=c.mode||v.status||'';
 const pill=$('pill');
 pill.textContent=(st?phaseCN[st]||st:'空闲')+(mode?' · '+(modeCN[mode]||mode):'');
 pill.className='pill'+(st&&st!=='Perception'?' busy':'');
 $('round').textContent='第 '+(c.episode_step??'—')+' 步 · 账本 '+(c.ledger_entries??'—')+' 条';
 const cb=c.context_budget; const ctx=$('ctx'); if(ctx){ if(cb){const left=Math.max(0,Math.round(cb.remaining_tokens/100)/10); let ct='预算 '+cb.used_percent+'% · 余 '+left+'k tok'; if(cb.model_window_tokens) ct+=' · 窗余 '+Math.max(0,Math.round(cb.model_remaining_tokens/1000))+'k tok'; else ct+=' · 窗口未知'; ctx.textContent=ct; ctx.classList.toggle('warn',!!cb.warning); ctx.title='输入预算估算：'+(cb.used_tokens_est)+' / '+cb.budget_tokens+' tokens，'+cb.used_chars+' 字；模型窗：'+(cb.model_window_tokens?cb.model_window_tokens+' tokens':'未知/未声明')+(cb.model_window_tokens?'，输出预留 '+(cb.model_output_reserve_tokens||0)+' tokens，窗口剩余≈'+cb.model_remaining_tokens:'')+'（按总窗口-估算输入-输出预留；不是供应商账单）'+(cb.over?' · 已超预算':''); } else { ctx.textContent=''; ctx.classList.remove('warn'); ctx.title=''; } }
 renderModelBar(c);
 refreshWorking();
 renderComposer();
 updateConvTitle(v);
 updateJumpLatest();
}
function mkey(it){ return (it.anchor||'')+'|'+String(it.text||'').slice(0,80); }
function fmtWhen(s){ if(!s) return '时间未知'; const d=new Date(s); if(isNaN(d)) return String(s); const z=n=>String(n).padStart(2,'0'); return d.getFullYear()+'-'+z(d.getMonth()+1)+'-'+z(d.getDate())+' '+z(d.getHours())+':'+z(d.getMinutes()); }
function sessionOf(n){ const m=/Session:\s*(run-[A-Za-z0-9_-]+)/.exec(String(n&&n.content||'')); if(m) return m[1]; const p=/^craft#(run-[A-Za-z0-9_-]+)/.exec(String(n&&n.abstract_provenance||'')); return p?p[1]:''; }
function buildSessionIndex(rows){ const by={}; for(const p of rows) if(p.period_id) by[p.period_id]=p; const idx={periods:{},roots:{},jobs:{}}; for(const p of rows){ let root=p.conversation_id||''; if(!root||!by[root]){ let q=p,guard=0; while(q&&q.parent&&by[q.parent]&&guard++<1000) q=by[q.parent]; root=q&&q.period_id||p.period_id; } const rr=by[root]||p; const label=(rr&&(rr.name||rr.preview))||'未命名经历'; idx.periods[p.period_id]=root; if(p.job_id) idx.jobs[p.job_id]=root; if(!idx.roots[root]) idx.roots[root]=String(label).replace(/\s+/g,' ').slice(0,80); } return idx; }
async function ensureSessionIndex(){ if(sessionIndex) return sessionIndex; if(sessionIndexP) return sessionIndexP; sessionIndexP=(async()=>{ try{ const r=await fetch('/api/session-index?limit=1000',{cache:'no-store'}); const j=await r.json(); sessionIndex=buildSessionIndex(j.periods||[]); }catch(e){ sessionIndex={periods:{},roots:{}}; } sessionIndexP=null; return sessionIndex; })(); return sessionIndexP; }
function memoryGroups(mem){ const groups=new Map(); for(const n of (mem&&mem.nodes)||[]){ const sid=sessionOf(n); const root=sessionIndex&&(sessionIndex.periods[sid]||sessionIndex.jobs[sid])||''; const key=root||sid||'__unknown'; const label=(root&&sessionIndex.roots[root])||(sid?'旧经历已归档（'+sid.slice(0,16)+'…）':'来源未标注'); let g=groups.get(key); if(!g){ g={key,label,root,items:[]}; groups.set(key,g); } g.items.push({n,sid,when:n.when||''}); } const ts=x=>Date.parse(x.when||'')||0; for(const g of groups.values()){ g.items.sort((a,b)=>ts(b)-ts(a)); g.latest=g.items[0]&&g.items[0].when||''; } return [...groups.values()].sort((a,b)=>ts({when:b.latest})-ts({when:a.latest})); }
function scopeOf(g){ if(!currentRoot) return 'all'; if(g.root&&g.root===currentRoot) return 'local'; if(!g.root) return 'unknown'; return 'external'; }
function scopeLabel(sc,g){ if(sc==='unknown') return (g&&g.items&&g.items[0]&&g.items[0].sid)?'旧经历已归档':'来源未标注'; return sc==='local'?'本经历':sc==='external'?'本经历外':''; }
function scopeHeading(sc){ return sc==='unknown'?'旧经历 / 来源未标注':scopeLabel(sc,null); }
function scopeOrder(){ return currentRoot?['local','external','unknown']:['all']; }
const ICO_CHEV='<svg class="pico" viewBox="1 1 14 14" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M4 6L7.29289 9.29289C7.68342 9.68342 8.31658 9.68342 8.70711 9.29289L12 6"></path></svg>';
const ICO_THINK='<svg class="pico" viewBox=".75 .75 14.5 14.5" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M10.2854 5.71481C12.9673 8.39663 14.1182 11.5938 12.8562 12.8559C11.5942 14.1179 8.39706 12.9669 5.71518 10.2851C3.03333 7.60323 1.88236 4.40608 3.14441 3.14403C4.40644 1.882 7.6036 3.03297 10.2854 5.71481Z"></path><path vector-effect="non-scaling-stroke" d="M10.2854 10.2851C7.6036 12.9669 4.40644 14.1179 3.14441 12.8559C1.88236 11.5938 3.03333 8.39663 5.71518 5.71481C8.39706 3.03297 11.5942 1.882 12.8562 3.14403C14.1182 4.40608 12.9673 7.60323 10.2854 10.2851Z"></path><path d="M8.86291 8.0002C8.86291 8.47549 8.47762 8.86087 8.00224 8.86087C7.52694 8.86087 7.1416 8.47549 7.1416 8.0002C7.1416 7.52485 7.52694 7.13953 8.00224 7.13953C8.47762 7.13953 8.86291 7.52485 8.86291 8.0002Z" fill="currentColor"></path></svg>';
const ICO_CTX='<svg class="pico" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M5 2.5H3.5C3.23478 2.5 2.98043 2.60536 2.79289 2.79289C2.60536 2.98043 2.5 3.23478 2.5 3.5V13.5C2.5 13.7652 2.60536 14.0196 2.79289 14.2071C2.98043 14.3946 3.23478 14.5 3.5 14.5H12.5C12.7652 14.5 13.0196 14.3946 13.2071 14.2071C13.3946 14.0196 13.5 13.7652 13.5 13.5V3.5C13.5 3.23478 13.3946 2.98043 13.2071 2.79289C13.0196 2.60536 12.7652 2.5 12.5 2.5H11"></path><path vector-effect="non-scaling-stroke" d="M8 0.5V7.5"></path><path vector-effect="non-scaling-stroke" d="M5.5 5L8 7.5L10.5 5"></path><path vector-effect="non-scaling-stroke" d="M5.5 11H10.5"></path></svg>';
const ICO_TOOL='<svg class="pico" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect vector-effect="non-scaling-stroke" x="1.5" y="2.5" width="13" height="11" rx="2"></rect><path vector-effect="non-scaling-stroke" d="M4.5 6L6.75 8L4.5 10"></path><path vector-effect="non-scaling-stroke" d="M8 10H11.25"></path></svg>';
function memRowHtml(n,x){ n=n||{}; x=x||{}; const raw=String(n.content||''); const one=raw.replace(/\s+/g,' ').trim(); const sn=one.length>96?one.slice(0,96)+'…':(one||String(x.node_id||n.id||'（无摘要）')); let meta=[]; if(x.tier)meta.push(esc(x.tier)); if(x.when)meta.push(esc(x.when)); if(x.speaker)meta.push(esc(x.speaker)); if(x.source_session)meta.push('source '+esc(x.source_session)); if(x.chars)meta.push(esc(String(x.chars))+' chars'); return '<details class="memitem"><summary><span class="mexcerpt">'+esc(sn)+'</span>'+(meta.length?'<span class="mmeta">'+meta.join(' · ')+'</span>':'')+'</summary><div class="memdetail"><pre class="memtext">'+esc(raw)+'</pre></div></details>'; }
function ctxMemoryHtml(manifest,ns){ const eps=manifest&&manifest.episodes&&manifest.episodes.items||[]; let h=''; if(eps.length){ for(const x of eps){ if(!x.included) continue; const n=(ns||[]).find(z=>String(z.id)===String(x.node_id))||{}; h+=memRowHtml(n,x); } } else { for(const n of (ns||[]).slice(0,20)) h+=memRowHtml(n,null); } return h; }
function ctxBodyHtml(manifest,ns){ const mi=manifest&&manifest.instructions||{}, ci=manifest&&manifest.claims||{}, ei=manifest&&manifest.episodes||{}, eps=ei.items||[], cis=ci.items||[]; const inc=eps.filter(x=>x.included).length; let h='<div class="ctxbody">'; if(manifest) h+='<div class="ctxstats">Instruction '+esc(mi.chars??0)+' chars · Claim '+cis.length+'/'+esc(ci.retrieved??cis.length)+' · Episode '+inc+'/'+esc(ei.retrieved??eps.length)+(eps.length? ' · dropped '+(eps.length-inc):'')+'</div>'; h+=ctxMemoryHtml(manifest,ns); if(!h.replace(/<div class="ctxbody">|<div class="ctxstats">[^<]*<\/div>/g,'').length) h+='<div class="ctxempty">无注入记忆</div>'; h+='</div>'; return h; }
function normalizeMemory(p){
 const mf=p&&p.manifest; const ei=(mf&&mf.episodes)||{}; let eps=Array.isArray(ei.items)?ei.items.slice():[];
 let nodes=[]; for(const s of (p&&p.timeline||[])) if(s.kind==='memory'&&s.mem&&Array.isArray(s.mem.nodes)) nodes=nodes.concat(s.mem.nodes);
 const byId=new Map(); for(const n of nodes) if(n&&n.id) byId.set(String(n.id),n);
 if(!eps.length&&nodes.length) eps=nodes.map(n=>({node_id:n.id,included:true,kind:'episode',tier:n.tier,when:n.when,speaker:n.speaker,source_session:'',chars:null,dropped_reason:null}));
 const included=eps.filter(x=>x.included); const dropped=eps.filter(x=>!x.included);
 const reported=(ei.retrieved!==undefined&&ei.retrieved!==null&&Number.isFinite(Number(ei.retrieved)))?Number(ei.retrieved):null;
 const total=Math.max(eps.length,reported||0,included.length+dropped.length);
 return {manifest:mf,mem:nodes,byId,items:eps,included,dropped,total,reported,nodesCount:nodes.length};
}
function memoryItemHtml(it,byId,dropped){ const n=(byId&&byId.get(String(it.node_id)))||{}; const raw=String(n.content||''); const one=raw.replace(/\s+/g,' ').trim(); const excerpt=one.length>100?one.slice(0,100)+'…':(one||String(it.node_id||n.id||'（无原文）')); const meta=[]; if(it.tier)meta.push(it.tier); if(it.when)meta.push(fmtWhen(it.when)); if(it.speaker)meta.push(it.speaker); if(it.source_session)meta.push('来源 '+it.source_session); if(it.chars)meta.push(it.chars+' chars'); if(dropped&&it.dropped_reason)meta.push('dropped: '+it.dropped_reason); return '<details class="memitem'+(dropped?' dropped':'')+'"><summary><span class="mmain"><span class="mexcerpt">'+esc(excerpt)+'</span><span class="mmeta">'+esc(meta.join(' · ')||'元数据未记录')+'</span></span></summary><div class="memdetail"><pre class="memtext">'+esc(raw||('node '+String(it.node_id||'')))+'</pre></div></details>'; }
function memoryRetrievalHtml(p,mem){ const k=mem.included.length, total=mem.total, drop=mem.dropped.length; let h='<details class="pline memretrieval"><summary>'+ICO_CTX+'<span class="ptitle">记忆检索</span><span class="psep"></span><span class="psum">实际注入 '+k+' / 检索 '+total+' 条'+(drop?' · 未注入 '+drop+' 条':'')+'</span><span class="chev">'+ICO_CHEV+'</span></summary><div class="pbody membody">'; h+='<div class="memstats">实际注入 <b>'+k+'</b> 条'+(drop?' · budget-dropped 未注入 <b>'+drop+'</b> 条':' · 无 budget-dropped')+'</div>'; if(k) h+=mem.included.map(it=>memoryItemHtml(it,mem.byId,false)).join(''); else h+='<div class="ctxempty">没有实际注入的记忆</div>'; if(drop) h+='<details class="memdropped"><summary>预算裁剪未注入 · '+drop+' 条</summary><div class="memdropitems">'+mem.dropped.map(it=>memoryItemHtml(it,mem.byId,true)).join('')+'</div></details>'; h+='</div></details>'; return h; }
function procLineHtml(s){
 if(!s) return '';
 if(s.kind==='think'){ const t=String(s.text||'').replace(/\s+/g,' ').trim(); const pre=t.length>72?t.slice(0,72)+'…':t; return '<details class="pline"><summary>'+ICO_THINK+'<span class="ptitle">思考</span><span class="psep"></span><span class="psum">'+esc(pre||'无文本')+'</span><span class="chev">'+ICO_CHEV+'</span></summary><pre class="mthink">'+esc(s.text||'')+'</pre></details>'; }
 if(s.kind==='say') return '<div class="psay md" data-phase="commentary">'+md(s.text||'')+'</div>';
 if(s.kind==='framework') return '<div class="precord">'+esc(s.text||'')+'</div>';
 if(s.kind==='steer') return '<div class="precord">'+esc(s.text||'')+'</div>';
 if(s.kind==='tool'){
  const ok=s.ok===true?'✓':s.ok===false?'✗':'…'; let b='';
  if(s.args!==undefined&&s.args!==null) b+='<div class="trsub">参数</div><pre class="tpre">'+esc(JSON.stringify(s.args,null,2))+'</pre>'; else b+='<div class="trsub">参数:（旧事件未记录）</div>';
  if(s.expect!==undefined&&s.expect!==null) b+='<div class="trsub">expect: '+esc(String(s.expect))+'</div>';
  if(s.outcome!==null&&s.outcome!==undefined) b+='<div class="trsub">结果</div><pre class="tpre">'+escH(String(s.outcome).slice(0,4000))+'</pre>';
  if(s.duration_ms!==null&&s.duration_ms!==undefined) b+='<div class="trsub">duration: '+esc(String(s.duration_ms))+'ms</div>';
  return '<details class="pline"><summary>'+ICO_TOOL+'<span class="ptitle">工具</span><span class="psep"></span><span class="psum">'+esc(s.tool||'?')+'</span><span class="pcount">'+ok+'</span><span class="chev">'+ICO_CHEV+'</span></summary><div class="pbody">'+b+'</div></details>';
 }
 return '';
}
function processHtml(p,liveMode){ if(!p||!p.timeline) return ''; return p.timeline.filter(s=>s.kind!=='memory').map(procLineHtml).join(''); }
function turnProcessHtml(p){
 if(!p||!p.timeline) return '';
 const rows=p.timeline.filter(s=>s.kind!=='memory'); let thinks=0,tools=0,says=0,fw=0,steer=0;
 for(const s of rows){ if(s.kind==='think') thinks++; else if(s.kind==='tool') tools++; else if(s.kind==='say') says++; else if(s.kind==='framework') fw++; else if(s.kind==='steer') steer++; }
 const mem=normalizeMemory(p); const parts=[];
 if(thinks)parts.push('执行 '+thinks+' 次思考');
 if(says)parts.push('输出 '+says+' 段文字');
 if(tools)parts.push('调用 '+tools+' 次工具');
 if(mem.items.length) parts.push('检索记忆 '+mem.included.length+'/'+mem.total+' 条');
 if(fw)parts.push('系统备注 '+fw+' 条');
 if(steer)parts.push('用户插话 '+steer+' 条');
 if(!parts.length) return '';
 let body=rows.map(procLineHtml).join('');
 if(mem.items.length) body+=memoryRetrievalHtml(p,mem);
 return '<details class="turnproc"><summary><span class="ptitle">'+esc(parts.join('，'))+'</span><span class="chev">'+ICO_CHEV+'</span></summary><div class="mprocs">'+body+'</div></details>';
}
function sendErrorReason(err){ const code=String((err&&err.code)||''); const detail=String((err&&err.detail)||''); const re=(err&&err.raw&&err.raw.error)||''; if(code==='timeout'||/timeout|timed out|abort/i.test(detail)) return '网络请求超时，消息没有确认送达'; if(code==='network_error'||/failed to fetch|networkerror|load failed/i.test(detail)) return '连接不上 Cellrix 服务（网络请求失败）'; if(code==='unreachable') return '连接不上 Anaphase，消息没有送达'; if(code==='send_failed') return '消息没送达 Helix（发送失败）'; if(code==='undeclared_action') return '后端未声明 send_message 动作，无法发送'; if(re&&/[\u4e00-\u9fff]/.test(String(re))) return String(re); if(detail) return detail; return String(re||'后端拒绝了发送请求'); }
function sendDiagPayload(err){ if(!err) return ''; const base=(err.raw&&typeof err.raw==='object')?err.raw:{ok:false,error:err.code||'send_failed',detail:err.detail||'',recoverable:!!err.recoverable}; return JSON.stringify(base,null,2); }
function renderSendErrorHtml(){ if(!sendError) return ''; const reason=sendErrorReason(sendError); const raw=sendDiagPayload(sendError); return '<div class="senderror" role="alert"><div class="senderrorMain"><span class="senderrorIcon" aria-hidden="true">!</span><div><strong>发送失败：'+esc(reason)+'</strong><div class="senderrorHint">草稿已保留 · <button type="button" class="inlineAction" data-retry-send>重试发送</button></div></div></div><details class="errdiag"><summary>诊断信息（code / detail / recoverable / raw）</summary><pre class="errraw">'+esc('code: '+sendError.code+'\ndetail: '+(sendError.detail||'')+'\nrecoverable: '+String(!!sendError.recoverable)+'\n\n'+raw)+'</pre><div class="errdiagActions"><button type="button" class="inlineAction" data-copy-diag>复制诊断</button></div></details></div>'; }
function bindSendErrorUi(){ const rb=document.querySelector('[data-retry-send]'); if(rb) rb.onclick=e=>{ e.preventDefault(); retryFailedSend(); }; const cb=document.querySelector('[data-copy-diag]'); if(cb) cb.onclick=e=>{ e.preventDefault(); copySendDiag(); }; }
function bindRetryLastUi(){ const rb=document.querySelector('[data-retry-last]'); if(rb) rb.onclick=e=>{ e.preventDefault(); retryLastTurn(); }; }
function copySendDiag(){ if(!sendError) return; const txt='code: '+sendError.code+'\ndetail: '+(sendError.detail||'')+'\nrecoverable: '+String(!!sendError.recoverable)+'\nraw: '+sendDiagPayload(sendError); const done=()=>{ const cb=document.querySelector('[data-copy-diag]'); if(cb) cb.textContent='已复制'; if($('note')) $('note').textContent='诊断信息已复制'; }; const fallback=()=>{ try{ const ta=document.createElement('textarea'); ta.value=txt; document.body.appendChild(ta); ta.select(); document.execCommand('copy'); ta.remove(); done(); }catch(e){ if($('note')) $('note').textContent='复制失败，请展开诊断信息手动复制'; } }; if(navigator.clipboard&&navigator.clipboard.writeText) navigator.clipboard.writeText(txt).then(done).catch(fallback); else fallback(); }
function nearBottom(t){ return t.scrollHeight - t.scrollTop - t.clientHeight < 140; }
function updateJumpLatest(){
 const t=$('transcript'), b=$('jumpLatest'); if(!t||!b) return;
 const away=t.scrollHeight - t.scrollTop - t.clientHeight > 140; b.hidden=!away;
 if(away) b.textContent=(sending||live)?'正在生成 · 回到底部 ↓':'回到最新 ↓';
}
function lastSettledPair(v){
 const items=(v&&v.messages&&v.messages.items)||[]; if(items.length<2) return null;
 const answer=items[items.length-1], prev=items[items.length-2];
 if(!answer||answer.role!=='helix'||!prev||prev.role!=='driver') return null;
 const prompt=String(prev.text||'').trim(); if(!prompt) return null;
 return {prompt:prompt, answer:answer};
}
function retryLastHtml(v){
 const pair=lastSettledPair(v); if(!pair) return '';
 const blocked=sending||sendQueue.length>0; const why=blocked?(sending?'当前正在发送，请等本轮结束后再用':'还有排队消息，请等队列发送完再用'):'';
 const label='重试上一条：把上一条提问作为新一轮重新发送，旧回答保留'+(why?'（'+why+'）':'');
 return '<div class="retryRow"><button type="button" class="retryLast" data-retry-last'+(blocked?' disabled':'')+' aria-label="'+esc(label)+'" title="'+esc(label)+'">重试上一条</button></div>';
}
function retryLastTurn(){ if(sending||sendQueue.length>0) return; const pair=lastSettledPair(lastState); if(!pair) return; runSend(pair.prompt); }
function renderTurnOverview(v){
 const rail=$('turnOverview'), track=$('turnOverviewTrack'); if(!rail||!track) return;
 const items=((v&&v.messages&&v.messages.items)||[]).filter(i=>i.role==='driver');
 const n=items.length;
 if(n<2){ track.innerHTML=''; rail.hidden=true; return; }
 let h=''; for(let i=0;i<n;i++) h+='<button type="button" class="turn-overview-mark" aria-label="第 '+(i+1)+' 回合" data-turn-index="'+i+'"'+(i===n-1?' aria-current="true"':'')+'>'+(i+1)+'</button>';
 track.innerHTML=h; rail.style.setProperty('--overview-count',String(n)); rail.hidden=false;
 track.querySelectorAll('.turn-overview-mark').forEach(el=>el.onclick=()=>{ const ms=[...document.querySelectorAll('#messages .msg.user')]; const m=ms[Number(el.dataset.turnIndex)]; if(m) m.scrollIntoView({block:'center'}); });
}
function renderMessages(v){
 const items=(v.messages&&v.messages.items)||[]; let h='';
 for(let i=0;i<items.length;i++){
  const it=items[i]; const cls=it.role==='driver'?' user':''; const who=it.role==='driver'?'你':it.role==='helix'?'Helix':(it.role||'消息'); const p=processByAnchor[mkey(it)];
  const lastHelix=(i===items.length-1&&it.role==='helix');
  h+='<div class="msg'+cls+'"><div class="who">'+esc(who)+'</div>'+(it.role==='helix'?turnProcessHtml(p)+'<div class="md final-answer" data-phase="final_answer">'+md(it.text||'')+'</div>'+usageHtml(p)+(lastHelix?retryLastHtml(v):'') : esc(it.text||''))+'</div>';
 }
 if(localEcho){ h+='<div class="msg user"><div class="who">你 · 发送中…</div>'+esc(localEcho)+'</div>'; }
 if(sendError) h+=renderSendErrorHtml();
 if(!items.length && !localEcho && !sendError) h='<div class="empty">还没有对话。在下方写下你的问题，'+(SEND_KEY==='enter'?'Enter':'Ctrl+Enter')+' 发送。</div>';
 if(v.messages&&v.messages.unprojected) h+='<div class="hintline">对话记录尚未投影到快照；以上可能不完整。</div>';
 const t=$('transcript'); const first=!t.dataset.rendered; const keep=first||nearBottom(t); const prevTop=t.scrollTop;
 $('messages').innerHTML=h;
 renderTurnOverview(v);
 bindSendErrorUi(); bindRetryLastUi();
 if(keep){ t.scrollTop=t.scrollHeight; } else { t.scrollTop=prevTop; }
 t.dataset.rendered='1'; updateJumpLatest();
}
function helixCount(v){ return ((v&&v.messages&&v.messages.items)||[]).filter(i=>i.role==='helix').length; }
function renderLive(){ const el=$('live'); if(!el) return; if(!live){ el.innerHTML=''; updateJumpLatest(); return; } const t=$('transcript'); const keep=nearBottom(t); const prevTop=t.scrollTop; let h='<div class="msg live"><div class="who">Helix · '+(live.answered?'等待定稿…':'生成中…')+'</div>'; for(const q of sendQueue) h+='<div class="tnote pending"><span class="tag tag-user">用户</span> <span class="tag">排队 · 本轮结束后发送</span> '+esc(q)+'</div>'; h+=turnProcessHtml({timeline:(live.steps||[]).filter(s=>s.kind==='think'&&(s.text||'').length||s.kind==='tool')}); h+='<div class="ltxt md final-answer" data-phase="final_answer">'+(live.text?md(live.text):'<span class="hint">等待模型输出…</span>')+(live.text?'<span class="lcur">▍</span>':'')+'</div></div>'; el.innerHTML=h; if(keep){ t.scrollTop=t.scrollHeight; } else { t.scrollTop=prevTop; } updateJumpLatest(); }
function scheduleLive(){ if(liveRaf) return; liveRaf=requestAnimationFrame(()=>{ liveRaf=0; renderLive(); }); }
function onLiveEvent(m){ let ev; try{ev=JSON.parse(m.data)}catch(e){return;} const d=ev.data||{}; if(!live) return; if(ev.event==='text_message_start'){ if(d.message_id==='stream'){ live.text=''; } else if(d.message_id==='thinking'){ live.call=(live.call||0)+1; live.steps.push({kind:'think',step:live.call,text:''}); } scheduleLive(); return; } if(ev.event==='tool_call_start'){ live.steps.push({kind:'tool',step:live.call||0,call_id:d.call_id||'',tool:d.tool||'?',ok:null}); scheduleLive(); return; } if(ev.event==='tool_call_end'){ for(let i=live.steps.length-1;i>=0;i--){ const t=live.steps[i]; if(t.kind==='tool'&&t.call_id===d.call_id){ t.ok=d.ok; break; } } scheduleLive(); return; } if(ev.event!=='text_message_content') return; const id=d.message_id||''; if(id!=='stream'&&id!=='thinking') return; if(id==='thinking'){ let last=live.steps[live.steps.length-1]; if(!last||last.kind!=='think'){ last={kind:'think',step:live.call||0,text:''}; live.steps.push(last); } last.text+=d.delta||''; } else { live.text+=d.delta||''; } scheduleLive(); }
function renderProcess(v){
 const nodes=(v.nodes||[]).filter(n=>n.type!=='ActionButton'&&n.id!=='sessions'&&n.id!=='history'&&n.id!=='status');
 $('procN').textContent=nodes.length;
 $('proc').innerHTML=nodes.map(n=>'<details class="node"><summary>'+esc(n.label||n.id)+'</summary><pre>'+esc(nodeBody(n.content))+'</pre></details>').join('')||'<div class="hintline">还没有过程投影。</div>';
 $('process').style.display=nodes.length?'':'none';
}
function loadTurns(root){
 if(turnCache[root]){ paintTurns(root); return; } if(loading[root]) return; loading[root]=1;
 fetch('/api/sessions?root='+encodeURIComponent(root),{cache:'no-store'}).then(r=>r.json()).then(j=>{
  loading[root]=0; turnCache[root]=(j&&j.ok!==false&&!j.error)?(j.periods||[]):{error:(j&&j.error)||'load failed'}; paintTurns(root);
 }).catch(e=>{loading[root]=0; turnCache[root]={error:String(e)}; paintTurns(root);});
}
function paintTurns(root){
 const d=[...document.querySelectorAll('details.root')].find(x=>x.dataset.root===root); if(!d) return;
 const box=d.querySelector('.turns'); const data=turnCache[root];
 if(!Array.isArray(data)){ box.innerHTML='<div class="warn">取不到：'+esc((data&&data.error)||'?')+'</div>'; return; }
 const arr=data.slice().sort((a,b)=>String(a.first_ts||'').localeCompare(String(b.first_ts||'')));
 box.innerHTML=arr.length?arr.map((p,i)=>{ const full=String(p.preview||'未命名轮').replace(/\s+/g,' ').trim(); return '<div class="turn'+(p.period_id===selectedTurn?' active':'')+'" data-period="'+esc(p.period_id||'')+'" title="'+esc(full)+'" role="button" tabindex="0"'+(p.period_id===selectedTurn?' aria-current="true"':'')+'><span class="ttl">'+(i+1)+'. '+esc(full.slice(0,48))+'</span><button type="button" class="tracebtn" data-period="'+esc(p.period_id||'')+'" title="查看本轮详情" aria-label="查看本轮详情">本轮详情</button></div>'; }).join(''):'<div class="dim">这一根还没有轮次。</div>';
 box.querySelectorAll('.turn').forEach(el=>el.onclick=e=>{ if(e.target&&e.target.closest&&e.target.closest('.tracebtn')) return; selectTurn(root,el.dataset.period,e.shiftKey); });
 box.querySelectorAll('.turn').forEach(el=>el.onkeydown=e=>{ if(e.target!==el) return; if(e.key==='Enter'||e.key===' '){ e.preventDefault(); selectTurn(root,el.dataset.period,e.shiftKey); } });
 box.querySelectorAll('.tracebtn').forEach(el=>el.onclick=e=>{e.stopPropagation(); showTrace(el.dataset.period);});
}
function setDetailMode(){ const p=$('detailPanel'); if(!p) return; const sheet=isSheet(); p.setAttribute('role',sheet?'dialog':'complementary'); if(sheet) p.setAttribute('aria-modal','true'); else p.removeAttribute('aria-modal'); }
function showTrace(period,focus,opts){
 opts=opts||{}; const app=$('app'); if(!app) return;
 if(!opts.keepFocus){ const ae=document.activeElement; detailReturnFocus=ae; detailReturnPeriod=period||''; detailReturnKind=(ae&&ae.classList)?(ae.classList.contains('tracebtn')?'tracebtn':ae.classList.contains('turn')?'turn':''):''; }
 app.classList.add('detail-open'); setDetailMode();
 if(period){ selectedTurn=period; if(currentRoot) paintTurns(currentRoot); }
 const title='本轮详情'+(period?' · Turn '+period:''); const dt=$('detailTitle'); if(dt){ dt.textContent=title; dt.title=title; }
 $('detailPanel').setAttribute('aria-label',title);
 const seq=++detailSeq; $('traceMeta').textContent=period?('Turn '+period+' · 加载中…'):''; $('traceBody').innerHTML='';
 if(!opts.keepFocus){ const cb=$('detailClose'); if(cb) cb.focus(); }
 if(!period) return;
 fetch('/api/trace?period='+encodeURIComponent(period),{cache:'no-store'}).then(r=>r.json()).then(j=>{ if(seq!==detailSeq) return; renderTrace(j,period,focus); }).catch(e=>{ if(seq!==detailSeq) return; $('traceBody').innerHTML='<div class="trwarn">取不到本轮详情：'+esc(String(e))+'</div>'; });
}
function closeTrace(){ const app=$('app'); if(app) app.classList.remove('detail-open'); detailSeq++; let target=detailReturnFocus; if((!target||!target.isConnected)&&detailReturnPeriod){ const q=detailReturnPeriod; if(detailReturnKind==='tracebtn') target=document.querySelector('.tracebtn[data-period="'+q+'"]'); else if(detailReturnKind==='turn') target=document.querySelector('.turn[data-period="'+q+'"]'); if(!target) target=document.querySelector('.tracebtn[data-period="'+q+'"]'); } if(target&&target.isConnected) try{ target.focus(); }catch(e){} detailReturnFocus=null; detailReturnPeriod=''; detailReturnKind=''; }
let sideReturnFocus=null;
function openSide(){ const app=$('app'); if(!app) return; sideReturnFocus=document.activeElement; app.classList.add('side-open'); $('sideToggle').setAttribute('aria-expanded','true'); const c=$('sideClose'); if(c){ try{ c.focus(); }catch(e){} } }
function closeSide(){ const app=$('app'); if(app) app.classList.remove('side-open'); $('sideToggle').setAttribute('aria-expanded','false'); const t=(sideReturnFocus&&sideReturnFocus!==document.body&&sideReturnFocus.isConnected)?sideReturnFocus:$('sideToggle'); if(t){ try{ t.focus(); }catch(e){} } sideReturnFocus=null; }
function extractMemory(evs){ let mem=null; for(const e of evs){ const d=e.data||{}; const m=d.memory_retrieval||(d.choice&&d.choice.memory_retrieval); if(e.type==='context/inject'&&m) mem=m; } return mem; }
function extractL2(evs){ let out=[]; for(const e of evs){ if(e.type==='context/inject'){ const c=(e.data||{}).choice; if(c&&Array.isArray(c.l2_claims)) out=c.l2_claims; } } return out; }
function extractManifest(evs){ let out=null; for(const e of evs){ if(e.type==='context/inject'){ const c=(e.data||{}).choice; if(c&&c.context_manifest) out=c.context_manifest; } } return out; }
function extractUsage(evs){ const out=[]; let cur=null; let n=0; for(const e of (evs||[])){ if(e.type==='assistant/usage'){ const d=e.data||{}; const num=v=>typeof v==='number'&&isFinite(v)?v:null; cur={call:++n,model:d.model||'',prompt:num(d.prompt_tokens)||0,completion:num(d.completion_tokens)||0,cached:num(d.cached_tokens),reasoning:num(d.reasoning_tokens),time:e.time||'',think:''}; out.push(cur); } else if(e.type==='assistant/think'){ const t=(e.data||{}).text||''; if(!t) continue; if(!cur){ cur={call:++n,model:'',prompt:0,completion:0,cached:null,reasoning:null,time:e.time||'',think:''}; out.push(cur); } cur.think += (cur.think?'\n\n':'')+t; } } return out; }
function fmtN(n){ return n===null||n===undefined?'—':Number(n).toLocaleString('en-US'); }
function usageHtml(p){ const us=(p&&p.usage)||[]; if(!us.length) return ''; const sum=k=>us.reduce((a,u)=>a+(u[k]||0),0); const models=[...new Set(us.map(u=>u.model||'未知模型'))]; const total=sum('prompt')+sum('completion'); let d='<div class="urows">'; us.forEach((u,i)=>{ const tot=(u.prompt||0)+(u.completion||0); const c=u.cached===null||u.cached===undefined?'':'（缓存 '+fmtN(u.cached)+'）'; const r=u.reasoning===null||u.reasoning===undefined?'':'（思考 '+fmtN(u.reasoning)+'）'; d+='<div class="urow"><b>调用 '+(u.call||i+1)+'</b> · '+esc(u.model||'未知模型')+' · 合计 '+fmtN(tot)+' tokens'+(u.time?' · '+esc(fmtWhen(u.time)):'')+'<br><span class="hint">输入 '+fmtN(u.prompt)+c+' · 输出 '+fmtN(u.completion)+r+'</span></div>'; }); d+='</div>'; return '<details class="uusage"><summary><span class="umodel">'+esc(models.join(' / '))+'</span><span>'+us.length+' 次调用</span><span>合计 '+fmtN(total)+' tokens</span><span class="hint">输入 '+fmtN(sum('prompt'))+' · 输出 '+fmtN(sum('completion'))+'</span></summary>'+d+'</details>'; }
function escH(s){ return esc(String(s)).replace(/@r[0-9]+/g, m=>'<button type="button" class="claimref" data-h="'+m+'" title="引用别名 '+m+' · 查看本轮详情">'+m+' ↗</button>'); }
function lodeOpName(s){ if(!s||s.tool!=='lodestone') return '<span class="tag">工具</span> '+esc((s&&s.tool)||'?'); const a=s.args||{}; const op=String(a.op||'').toLowerCase(); const nm={list:'目录',create_card:'建卡',add_lode:'追加',read:'读取',recall:'按需回忆',absorb:'吸收',converge:'归并',self_sign:'自签',compress:'压缩',move_pointer:'移动指针'}; let x=(nm[op]||op||'操作'); if(a.card) x+=' · '+a.card; if(op==='recall'){ let qs=Array.isArray(a.queries)?a.queries.join(' / '):a.query; if(qs) x+=' · '+String(qs).slice(0,120); } else if(a.slug) x+=' · '+a.slug; return '<span class="tag">主题卡</span> · '+esc(x); }
function buildTimeline(evs){ const out=[]; let call=0; let tix=0; for(const e of (evs||[])){ const d=e.data||{}; if(e.type==='assistant/usage'){ call++; continue; } if(e.type==='assistant/attempt'){ const t=(e.data||{}).say||''; if(t) out.push({kind:'say',step:call||0,text:t}); continue; } if(e.type==='framework/note'){ const t=d.text||''; if(t) out.push({kind:'framework',step:call||0,text:t}); continue; } if(e.type==='user/message'&&d.steer===true){ out.push({kind:'steer',step:call||0,text:d.text||''}); continue; } if(e.type==='context/inject'){ const mem=extractMemory([e]); if(mem) out.push({kind:'memory',mem,step:0}); continue; } if(e.type==='assistant/think'){ const text=d.text||''; if(!text) continue; const last=out[out.length-1]; if(last&&last.kind==='think'&&last.call===call) last.text+=(last.text?'\n\n':'')+text; else out.push({kind:'think',call:call||null,step:call||0,text}); continue; } if(e.type==='tool/call'){ const idx=(d.index!==undefined&&d.index!==null)?d.index:tix; tix++; out.push({kind:'tool',call_id:'tool#'+idx,index:idx,step:call||0,tool:d.tool||'?',args:d.args,expect:d.expect,ok:null,outcome:null,duration_ms:null}); continue; } if(e.type==='tool/result'){ const idx=d.index; for(let i=out.length-1;i>=0;i--){ const v=out[i]; if(v.kind==='tool'&&v.index===idx){ v.ok=d.ok===true?true:d.ok===false?false:null; v.outcome=d.outcome===undefined?null:d.outcome; v.duration_ms=d.duration_ms===undefined?null:d.duration_ms; break; } } } } return out; }
function thinkItems(p){ const calls=(p&&p.usage)||[]; const cs=calls.filter(c=>c.think||(c.reasoning||0)>0); if(cs.length) return cs; return p&&p.think?[{call:1,model:'',time:'',reasoning:null,think:p.think}]:[]; }
function thinkHtml(calls){ let h=''; calls.forEach((c,i)=>{ const num=c.call||i+1; const when=c.time?fmtWhen(c.time):''; h+='<div class="thinkseg"><div class="thinkmeta">调用 '+num+(c.model?' · '+esc(c.model):'')+(when?' · '+esc(when):'')+(c.reasoning!==null&&c.reasoning!==undefined?' · 思考 '+fmtN(c.reasoning)+' tokens':'')+'</div>'; if(c.think) h+='<pre class="mthink">'+esc(c.think)+'</pre>'; else h+='<div class="thinkmissing">本次调用没有记录到可展示的思考文本'+(c.reasoning!==null&&c.reasoning!==undefined?'（仅 usage.reasoning_tokens = '+fmtN(c.reasoning)+'）':'')+'。</div>'; h+='</div>'; }); return h; }
function traceTools(evs){ const calls=evs.filter(e=>e.type==='tool/call'); const rs=evs.filter(e=>e.type==='tool/result'); return calls.map((c,i)=>{ const d=c.data||{}; const idx=d.index!==undefined&&d.index!==null?d.index:i; const r=rs.find(x=>(x.data||{}).index===idx); const rd=(r&&r.data)||{}; return {call_id:'tool#'+idx,tool:d.tool||'?',index:idx,args:d.args,expect:d.expect,ok:rd.ok===true?true:rd.ok===false?false:null,outcome:rd.outcome===undefined?null:rd.outcome,duration_ms:rd.duration_ms===undefined?null:rd.duration_ms,outcome_sha:rd.outcome_sha===undefined?null:rd.outcome_sha}; }); }
function traceProcessHtml(evs){
 const thinks=evs.filter(e=>e.type==='assistant/think').map(e=>(e.data||{}).text||'').filter(Boolean);
 const tools=traceTools(evs); let h='';
 if(thinks.length) h+='<h3>思考过程</h3><pre class="tpre">'+esc(thinks.join('\n\n---\n\n'))+'</pre>';
 if(tools.length){ h+='<h3>工具调用</h3>'; for(const t of tools){ const ok=t.ok===true?'✓':t.ok===false?'✗':'?'; let b=''; if(t.args!==undefined&&t.args!==null) b+='<div class="trsub">参数</div><pre class="tpre">'+esc(JSON.stringify(t.args,null,2))+'</pre>'; else b+='<div class="trsub">args: absent（旧事件未记录）</div>'; if(t.expect!==undefined&&t.expect!==null) b+='<div class="trsub">expect: '+esc(String(t.expect))+'</div>'; if(t.outcome!==null&&t.outcome!==undefined) b+='<div class="trsub">结果</div><pre class="tpre">'+escH(String(t.outcome).slice(0,4000))+'</pre>'; if(t.duration_ms!==null&&t.duration_ms!==undefined) b+='<div class="trsub">duration: '+esc(String(t.duration_ms))+'ms</div>'; if(t.outcome_sha) b+='<div class="trsub">outcome_sha: <code>'+esc(t.outcome_sha)+'</code></div>'; h+='<details class="ttool tnode" data-tool="'+esc(t.call_id)+'"><summary>'+lodeOpName(t)+' '+ok+' · '+(t.duration_ms!==null&&t.duration_ms!==undefined?esc(String(t.duration_ms))+'ms':'—')+'</summary>'+b+'</details>'; } }
 return h;
}
const MD_STOPWORDS=["的","了","吗","呢","吧","啊","哦","嗯","是","在","有","和","与","或","及","我们","你们","他们","她们","它们","什么","怎么","为什么","如何","记得","知道","之前","现在","这个","那个","这样","那样","the","a","an","is","are","do","does","what","how","why","you","me","i","we","they","it","of","and","or","to","in","on","for"];
function splitHanRun(run,out){ let rest=run; while(rest){ let cp=-1,cs=''; for(const sw of MD_STOPWORDS){ if(/^[\x00-\x7F]+$/.test(sw)) continue; const p=rest.indexOf(sw); if(p>=0&&(cp<0||p<cp||(p===cp&&sw.length>cs.length))){cp=p;cs=sw;} } if(cp<0){ if([...rest].length>=2&&!MD_STOPWORDS.includes(rest)) out.push(rest); return; } const l=rest.slice(0,cp),r=rest.slice(cp+cs.length); if([...l].length>=2) out.push(l); rest=r; } }
function queryTokens(q){ let clean=''; for(const ch of String(q||'')){ if(/[A-Za-z0-9_]/.test(ch)||ch.trim()===''||/[^\x00-\x7F]/.test(ch)) clean+=ch; } const out=[]; let ab='',hb=''; const flushA=()=>{ if(ab){ const t=ab.toLowerCase(); if(!MD_STOPWORDS.some(x=>x.toLowerCase()===t)) out.push(t); ab=''; } }; const flushH=()=>{ if(hb){ splitHanRun(hb,out); hb=''; } }; for(const ch of clean){ if(/[A-Za-z0-9_]/.test(ch)){ flushH(); ab+=ch; } else if(/[^\x00-\x7F]/.test(ch)){ flushA(); hb+=ch; } else { flushA(); flushH(); } } flushA(); flushH(); return out; }
function renderTrace(j,period,focus){
 const evs=(j&&j.events)||[]; const mem=extractMemory(evs); const l2=extractL2(evs); const manifest=extractManifest(evs);
 $('traceMeta').innerHTML='<code>'+esc(period)+'</code> · '+evs.length+' 个事件';
 if(j&&j.error){ $('traceBody').innerHTML='<div class="trwarn">'+esc(j.error)+'</div>'; return; }
 const um=evs.find(e=>e.type==='user/message'); const query=(mem&&mem.query)||(um&&um.data&&um.data.text)||''; const kmind=!!(mem&&Array.isArray(mem.keywords)); const toks=kmind?mem.keywords:queryTokens(query);
 let h='<div class="trsummary"><div class="trqrow"><span class="trlabel">原始问题</span><span class="trquery">'+esc(query||'—')+'</span></div><div class="trqrow"><span class="trlabel" title="'+(kmind?'Mind 分词器回传的 FTS 关键词':'旧事件 / 未回传；按默认 stopwords 复算')+'">检索关键词</span><span class="trtags" data-keywords-source="'+(kmind?'mind':'fallback')+'">'+(toks.length?toks.map(t=>'<span class="trtag">'+esc(t)+'</span>').join(''):'<span class="hint">—</span>')+'</span></div>';
 if(mem) h+='<div class="trsub">trace_id <code>'+esc(mem.trace_id||'absent')+'</code> · latency '+esc(mem.latency_ms??'absent')+'ms · partial '+esc(mem.is_partial??'absent')+' · returned '+esc(mem.nodes_returned??(mem.nodes||[]).length)+'</div>'; else h+='<div class="trsub">这一轮没有 memory_retrieval；关键词按查询文本计算</div>';
 h+='</div>';
 if(manifest){ const mi=manifest.instructions||{}, ci=manifest.claims||{}, ei=manifest.episodes||{}, eps=ei.items||[], cis=ci.items||[]; const inc=eps.filter(x=>x.included).length; const ns=(mem&&mem.nodes)||[]; h+='<details class="tsec"><summary>上下文三泳道 <span class="tsum">Instruction '+esc(mi.chars??0)+' · Claim '+cis.length+'/'+esc(ci.retrieved??cis.length)+' · 记忆 '+inc+'/'+esc(ei.retrieved??eps.length)+'</span></summary>'; h+=ctxBodyHtml(manifest,ns); h+='<details class="traw"><summary>原始 context_manifest JSON</summary><pre class="tpre">'+esc(JSON.stringify(manifest,null,2))+'</pre></details></details>'; }
 const claimItems=(manifest&&manifest.claims&&Array.isArray(manifest.claims.items)&&manifest.claims.items.length)?manifest.claims.items:l2;
 if(claimItems.length){ h+='<details class="tsec"><summary>'+(manifest?'Claim 卡片':'L2 注入')+' <span class="tsum">'+claimItems.length+' 条 · Citable</span></summary>'; for(const c of claimItems){ h+='<details class="tnode"><summary><b>'+esc(c.name||c.claim_id||'?')+'</b> · '+esc(c.use_class||'?')+' · '+esc(c.phase||'?')+' · '+esc((c.supported??'?')+'/'+(c.total??'?'))+'</summary>'; h+='<div class="trsub"><code>'+esc(c.claim_id||'')+'</code>'+(c.originators&&c.originators.length?' · originator: '+esc(c.originators.join(', ')):'')+'</div>'; h+='<div class="trsub">scope: '+esc((c.scope||[]).join(' · ')||'—')+'</div>'; h+='<pre class="tpre">'+esc(c.formal_json||'—')+'</pre>'; h+='<details><summary>原始 L2 claim JSON</summary><pre class="tpre">'+esc(JSON.stringify(c,null,2))+'</pre></details></details>'; } h+='</details>'; }
 const trFlow=buildTimeline(evs); if(trFlow.length) h+='<h3>事件流</h3>'+processHtml({timeline:trFlow,period:period});
 const trCalls=extractUsage(evs);
 const trUs=trCalls; if(trUs.length) h+='<details class="tsec"><summary>模型用量 <span class="tsum">'+trUs.length+' 次调用</span></summary>'+usageHtml({usage:trUs})+'</details>';
 if(mem){
  const nodes=mem.nodes||[]; const gs=memoryGroups(mem);
  h+='<details class="tsec"><summary>记忆检索 <span class="tsum">'+nodes.length+' 个节点</span></summary>';
  for(const sc of scopeOrder()){ const arr=gs.filter(g=>scopeOf(g)===sc); if(!arr.length) continue; h+='<div class="mscope '+sc+'">'+(scopeHeading(sc)?'<div class="mscopeHead">'+scopeHeading(sc)+'</div>':''); for(const g of arr){ h+='<details class="mgroup"><summary>来源经历 · '+esc(g.label)+' · '+g.items.length+' 片</summary>'; for(const gi of g.items){ const n=gi.n; h+='<details class="tnode" data-node="'+esc(n.id||'')+'"><summary><b>'+esc(String(n.id||'').slice(0,8))+'…</b> · '+esc(n.tier||'')+' · act '+esc(String(n.activation??'—'))+' · '+esc(n.phase||'')+(n.recessive?' · recessive':'')+'<br><span class="hint">'+esc(fmtWhen(gi.when))+'</span></summary><pre>'+esc(n.content||'')+'</pre></details>'; } h+='</details>'; } h+='</div>'; }
  h+='</details>';
  const edges=mem.edges||[]; const ehtml=mem.edges_absent?'<div class="trwarn">edges: absent — Mind 没有返回边信息（不是 0 条边）。</div>':(!edges.length?'<div class="trsub">Mind 返回了 edges 字段，本轮连接 0 条。</div>':edges.map(e=>{ const nm=(id)=>{ const n=nodes.find(x=>x.id===id); return n?'<span title="'+esc(id)+'">'+esc(String(n.content||'').replace(/\s+/g,' ').trim().slice(0,48)||id)+'</span>':'<code>'+esc(id)+'</code>'; }; return '<div class="edge">'+nm(e.source_id)+' <span class="hint">—'+esc(e.relation_type||'')+' '+esc(String(e.weight??''))+(e.is_soft?' · soft':'')+'→</span> '+nm(e.target_id)+'</div>'; }).join(''));
  h+='<details class="tsec"><summary>记忆连接 <span class="tsum">'+(mem.edges_absent?'absent':edges.length+' 条')+'</span></summary>'+ehtml+'</details>';
  let asm='<div class="trsub">assembly: absent</div>'; if(mem.assembly) asm='<div class="trsub">kept '+esc(mem.assembly.nodes_kept??'absent')+' / total '+esc(mem.assembly.nodes_total??'absent')+' · dropped '+esc(mem.assembly.nodes_dropped??'absent')+' · budget '+esc(mem.assembly.used_chars??'absent')+'/'+esc(mem.assembly.budget_chars??'absent')+'</div>';
  h+='<details class="tsec"><summary>组装读数</summary>'+asm+'</details>';
  h+='<details class="tsec"><summary>原始 memory_retrieval JSON</summary><pre class="tpre">'+esc(JSON.stringify(mem,null,2))+'</pre></details>';
 } else if(!trFlow.length) h+='<div class="empty">这一轮没有可展示的证据事件。</div>';
 h+='<details class="tsec"><summary>完整 trace JSON <span class="tsum">'+evs.length+' 个事件</span></summary><pre class="tpre">'+esc(JSON.stringify(j,null,2))+'</pre></details>';
 $('traceBody').innerHTML=h;
 if(focus){ let el; if(focus.startsWith('tool#')) el=[...document.querySelectorAll('#traceBody details.ttool, #traceBody details.mproc[data-tool]')].find(x=>x.dataset.tool===focus); else el=[...document.querySelectorAll('#traceBody details.tnode[data-node]')].find(x=>x.dataset.node===focus); if(el){ let a=el; while(a){ if(a.tagName==='DETAILS') a.open=true; a=a.parentElement; } el.scrollIntoView({block:'center'}); el.classList.add('focus'); setTimeout(()=>el.classList.remove('focus'),1500); } }
}
function trapFocus(panel,e){ if(!panel) return; const f=[...panel.querySelectorAll('button:not([disabled]),summary,a[href],[tabindex]:not([tabindex="-1"])')].filter(el=>el.offsetParent!==null); if(!f.length) return; const first=f[0],last=f[f.length-1],ae=document.activeElement; if(e.shiftKey&&(ae===first||!panel.contains(ae))){e.preventDefault();last.focus();} else if(!e.shiftKey&&(ae===last||!panel.contains(ae))){e.preventDefault();first.focus();} }
function onGlobalKey(e){
 if(e.key==='Escape'){ if($('app').classList.contains('detail-open')){ closeTrace(); return; } if($('app').classList.contains('side-open')){ closeSide(); return; } return; }
 if(e.key!=='Tab') return;
 const app=$('app');
 const narrow=window.matchMedia&&window.matchMedia('(max-width:840px)').matches;
 if(narrow&&app.classList.contains('side-open')){ trapFocus($('side'),e); return; }
 if(app.classList.contains('detail-open')&&isSheet()) trapFocus($('detailPanel'),e);
}
function selectTurn(root, period, branch){
 let anchor=period; if(!branch){ const arr=turnCache[root]; if(Array.isArray(arr)&&arr.length){ const parents=new Set(arr.map(x=>x.parent).filter(Boolean)); const leaves=arr.filter(x=>!parents.has(x.period_id)); const pick=(leaves.length?leaves:arr).slice().sort((a,b)=>String(a.first_ts||'').localeCompare(String(b.first_ts||''))).pop(); if(pick) anchor=pick.period_id; } }
 fetch('/api/action',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({action_id:'resume_session',parameters:{conversation_id:root,period_id:anchor}})}).then(r=>r.json()).then(j=>{
  const n=$('note'); if(n) n.textContent=j.ok?(branch?'已选这一轮：发送将从这里分支':'已选这一轮：发送会接最新一轮（Shift+点击=从此轮分支）'):('切换失败：'+(j.error||'?'));
  if(j.ok){ selectedTurn=period; currentRoot=root; latestEnrichTried=''; paintTurns(root); updateConvTitle(lastState); if($('app').classList.contains('detail-open')&&period){ detailReturnFocus=null; detailReturnPeriod=period; detailReturnKind='tracebtn'; showTrace(period,null,{keepFocus:true}); } lastStable=''; tick(); }
 }).catch(e=>{const n=$('note'); if(n) n.textContent='切换失败：'+String(e);});
}
function newChat(){
 fetch('/api/action',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({action_id:'resume_session',parameters:{conversation_id:'',period_id:''}})}).then(r=>r.json()).then(j=>{ if(j.ok){selectedTurn=''; currentRoot=''; latestEnrichTried=''; lastStable=''; tick();} });
}
function renderSessions(sn){
 const box=$('sess'); if(!box) return;
 const ids=(sn&&sn.content&&sn.content.conversation_ids)||[]; const labels=(sn&&sn.content&&sn.content.branches)||[];
 const sig=JSON.stringify([ids,labels]); if(sig===treeSig) return; treeSig=sig;
 let h='<div class="sidehead">经历</div><button type="button" class="newchat" onclick="newChat()">＋ 新会话</button>';
 for(let i=1;i<labels.length;i++){ const root=ids[i]||''; const open=openRoots.has(root); h+='<details class="root" data-root="'+esc(root)+'"'+(open?' open':'')+'><summary class="turn-outline-row">'+esc(labels[i])+'</summary><div class="turns"></div></details>'; }
 box.innerHTML=h;
 box.querySelectorAll('details.root').forEach(d=>{ d.addEventListener('toggle',()=>{ const root=d.dataset.root; if(d.open){openRoots.add(root); loadTurns(root);} else openRoots.delete(root); }); if(d.open) loadTurns(d.dataset.root); });
}
function lodeKey(card,slug){ return card+'|'+slug; }
function lodeParse(card,read){ const text=(read&&read.text)||''; const slugs=(read&&read.slugs)||[]; const handles=(read&&read.handles)||[]; const lodes=[]; for(const line of text.split('\n')){ const m=/^# (.+?)  \[(draft|converged|aligned)\]\s*$/.exec(line); if(m){ lodes.push({title:m[1],status:m[2],slug:slugs[lodes.length]||'',handle:handles[lodes.length]||''}); } } return lodes; }
async function loadLodestone(){ if(lodeLoading) return; lodeLoading=true; if(!lodestone){ const b=$('lode'); if(b) b.innerHTML='<div class="sidehead">主题卡</div><div class="dim">加载中…</div>'; } try{ const r=await fetch('/api/lodestone',{cache:'no-store'}); lodestone=await r.json(); }catch(e){ lodestone={ok:false,error:String(e),cards:[]}; } lodeLoading=false; renderLodestone(); }
function renderLodestone(){ const box=$('lode'); if(!box) return; const j=lodestone; let h='<div class="lodehead"><span class="sidehead">主题卡</span><button type="button" class="lodeRefresh" onclick="loadLodestone()">刷新</button></div>'; if(!j){ box.innerHTML=h+'<div class="dim">…</div>'; return; } if(!j.ok){ box.innerHTML=h+'<div class="warn">取不到主题卡：'+esc(j.error||'?')+'</div>'; return; } const cards=j.cards||[]; if(!cards.length){ box.innerHTML=h+'<div class="dim">还没有主题卡。让 Helix 建一张，或告诉它「建一张主题卡」。</div>'; return; } for(const c of cards){ const card=c.card||''; const lodes=lodeParse(card,c.read||{}); h+='<details class="loderoot" data-card="'+esc(card)+'"'+(lodeOpen.has(card)?' open':'')+'><summary><span class="lodecardname">'+esc(card)+'</span><span class="lodecount">'+lodes.length+' 片</span></summary>'; if(c.error) h+='<div class="warn">'+esc(c.error)+'</div>'; for(const l of lodes){ const key=lodeKey(card,l.slug); const pre=lodeBodyCache[key]; h+='<details class="lodelode" data-card="'+esc(card)+'" data-slug="'+esc(l.slug)+'" data-key="'+esc(key)+'"'+(lodeOpen.has(key)?' open':'')+'><summary><span class="lodelname">'+esc(l.title)+'</span><span class="lodebadge '+esc(l.status)+'">'+esc(l.status)+'</span></summary><pre class="lodebody">'+(pre!=null?esc(pre):(lodeOpen.has(key)?'加载中…':'点击查看正文'))+'</pre></details>'; } h+='</details>'; } box.innerHTML=h; box.querySelectorAll('details.loderoot').forEach(d=>d.addEventListener('toggle',()=>{ if(d.open) lodeOpen.add(d.dataset.card); else lodeOpen.delete(d.dataset.card); })); box.querySelectorAll('details.lodelode').forEach(d=>d.addEventListener('toggle',()=>{ const key=d.dataset.key; if(d.open){ lodeOpen.add(key); if(lodeBodyCache[key]==null) loadLodeBody(d.dataset.card,d.dataset.slug,key); } else lodeOpen.delete(key); })); }
async function loadLodeBody(card,slug,key){ try{ const r=await fetch('/api/lodestone?card='+encodeURIComponent(card)+'&depth=body&slug='+encodeURIComponent(slug),{cache:'no-store'}); const j=await r.json(); lodeBodyCache[key]=(j.ok&&j.read)?j.read.text:('读取失败：'+(j.error||'?')); }catch(e){ lodeBodyCache[key]='读取失败：'+String(e); } renderLodestone(); }
function autoGrow(){ const el=$('inp'); if(!el) return; el.style.height='auto'; const max=parseFloat(getComputedStyle(el).maxHeight)||344; const h=Math.min(el.scrollHeight,max); el.style.height=Math.max(36,h)+'px'; el.style.overflowY=el.scrollHeight>max?'auto':'hidden'; syncComposerClearance(); }
function syncComposerClearance(){ const dock=$('composerDock'), t=$('transcript'); if(!dock||!t) return; const h=Math.ceil(dock.getBoundingClientRect().height); t.style.scrollPaddingBottom=(h+24)+'px'; }
function renderComposer(){ const btn=$('send'), qb=$('queueBtn'), hint=$('queueHint'), inp=$('inp'); if(!btn) return; const text=inp?inp.value.trim():''; const has=!!text;
 btn.disabled=sending||!has;
 if(sending){ btn.textContent='发送中…'; btn.setAttribute('aria-label','发送中，当前消息尚未完成'); btn.title='发送中… 当前消息尚未完成'; }
 else if(sendError&&text===sendError.text){ btn.textContent='重试发送'; btn.setAttribute('aria-label','重试发送上一条失败消息'); btn.title='重试发送上一条失败消息'; }
 else { btn.textContent='发送'; btn.setAttribute('aria-label',has?'发送消息':'发送消息（先输入内容）'); btn.title=SEND_KEY==='enter'?'Enter 发送 · Shift+Enter 换行':'Ctrl/Cmd+Enter 发送 · Shift+Enter 换行'; }
 if(qb){ qb.hidden=!sending||!has; qb.disabled=!sending||!has; }
 if(hint){ hint.hidden=!sending; hint.textContent='生成中：Enter 或点「本轮结束后发送」都排在当前回答结束后发送，不会打断当前回答。'; }
}
function syncPlaceholder(){ const inp=$('inp'); if(inp) inp.placeholder=SEND_KEY==='enter'?'给 Helix 发消息…（Enter 发送，Shift+Enter 换行）':'给 Helix 发消息…（Ctrl/Cmd+Enter 发送，Shift+Enter 换行）'; }
function sendAction(){ const el=$('inp'); const text=el?el.value.trim():''; if(!text) return; if(sending){ queueDraft(); return; } if(sendError&&text===sendError.text){ retryFailedSend(); return; } el.value=''; autoGrow(); renderComposer(); runSend(text); }
function retryFailedSend(){ if(sending||!sendError) return; const text=sendError.text; const el=$('inp'); if(el&&el.value.trim()===text){ el.value=''; autoGrow(); } if(lastState) renderMessages(lastState); runSend(text); }
function queueDraft(){ const el=$('inp'); const text=el?el.value.trim():''; if(!text) return; if(!sending){ el.value=''; autoGrow(); renderComposer(); runSend(text); return; } if(sendQueue.length>=20){ $('note').textContent='队列已满（最多 20 条）'; return; } sendQueue.push(text); el.value=''; autoGrow(); $('note').textContent='已排队：本轮结束后发送（'+sendQueue.length+' 条）'; renderComposer(); scheduleLive(); }
async function fetchWithTimeout(url,opts,ms){ const ctl=(typeof AbortController!=='undefined')?new AbortController():null; const timer=ctl?setTimeout(()=>ctl.abort(),ms):0; try{ return await fetch(url,Object.assign({},opts,ctl?{signal:ctl.signal}:{})); } finally { clearTimeout(timer); } }
async function runSend(text){
 const seq=++sendSeq; sending=true; sendStartedAt=Date.now(); localEcho=text; live={text:'',steps:[],call:0,baseHelix:helixCount(lastState)}; renderComposer(); refreshWorking(); $('note').textContent='发送中…'; if(lastState) renderMessages(lastState); renderLive();
 let failed=false, failInfo=null, pendingOutcome=false;
 try { const r=await fetchWithTimeout('/api/action',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({action_id:'send_message',parameters:{message:text}})},20000); let j; try{ j=await r.json(); }catch(pe){ j={ok:false,error:'bad_response',detail:'HTTP '+r.status+' 非 JSON 响应'}; }
  if(j&&j.status==='approval_pending'&&j.pending===true&&j.approval){ pendingOutcome=true; sendError=null; live=null; localEcho=null; $('note').textContent='等待 Critical 人工审批：请在真实 TTY 完成后点击「续接此工具」'; lastStable=''; }
  else if(j&&j.ok){ sendError=null; turnCache={}; selectedTurn=''; $('note').textContent='已发送，等待回复…'; lastStable=''; const base=(live&&live.baseHelix)||helixCount(lastState); if(live){ live.answered=true; scheduleLive(); } for(let wait=0; wait<240; wait++){ if(!sending || seq!==sendSeq || helixCount(lastState)>base) break; await new Promise(r=>setTimeout(r,500)); } }
  else { failed=true; live=null; localEcho=null; failInfo={text,code:String((j&&j.error)||'send_failed'),detail:String((j&&j.detail)||(j&&j.message)||''),recoverable:!!(j&&j.recoverable),raw:(j&&typeof j==='object')?j:{ok:false,error:String((j&&j.error)||'send_failed')}}; $('note').textContent='发送失败：'+sendErrorReason(failInfo); }
 } catch(e){ failed=true; live=null; localEcho=null; const aborted=(e&&(e.name==='AbortError'||/abort/i.test(String(e)))); failInfo={text,code:aborted?'timeout':'network_error',detail:String(e),recoverable:true,raw:{ok:false,error:aborted?'timeout':'network_error',detail:String(e)}}; $('note').textContent='发送失败：'+sendErrorReason(failInfo); }
 finally {
  localEcho=null; if(failed) sendError=failInfo;
  try{ await tick(); }catch(e){}
  if(lastState) renderMessages(lastState);
  loadLodestone(); if(lastState) renderStatus(lastState);
  if($('note').textContent==='已发送，等待回复…') $('note').textContent='已发送';
  sending=false; sendStartedAt=0; refreshWorking();
  if(failed){ if($('inp') && !$('inp').value.trim()){ $('inp').value=text; autoGrow(); } renderComposer(); if(lastState) renderMessages(lastState); renderLive(); if(sendQueue.length) $('note').textContent='发送失败；已排队 '+sendQueue.length+' 条尚未发送'; return; }
  if(pendingOutcome){ renderComposer(); if(lastState) renderStatus(lastState); if(lastState) renderMessages(lastState); updateJumpLatest(); return; }
  const next=sendQueue.shift(); if(next){ await runSend(next); return; }
  renderComposer(); if(lastState) renderStatus(lastState); if(lastState) renderMessages(lastState); updateJumpLatest();
  if(live){ const pending=live; setTimeout(()=>{ if(live===pending){ live=null; renderLive(); } },6000); }
 }
}
async function enrichLatestProcess(key,replyText){ const cur=processByAnchor[key]; try{ await ensureSessionIndex(); const r=await fetch('/api/latest-trace',{cache:'no-store'}); const j=await r.json(); if(!j.period_id||!j.events) return; const last=[...j.events].reverse().find(e=>e.type==='assistant/reply'); const rt=last&&last.data&&last.data.text||''; if(rt.trim()!==String(replyText||'').trim()) return; if(!sessionIndex||!sessionIndex.periods[j.period_id]){ sessionIndex=null; sessionIndexP=null; await ensureSessionIndex(); } currentRoot=(sessionIndex&&sessionIndex.periods[j.period_id])||currentRoot; const us=extractUsage(j.events); const tl=buildTimeline(j.events); const mf=extractManifest(j.events); if(!tl.length&&!us.length&&!mf) return; const p=processByAnchor[key]||{}; p.timeline=tl; if(us.length) p.usage=us; if(mf) p.manifest=mf; else delete p.manifest; p.period=j.period_id; p.enriched=true; processByAnchor[key]=p; try{ localStorage.setItem('cellrix.proc.v3',JSON.stringify(processByAnchor)); }catch(e){} if(lastState) renderMessages(lastState); }catch(e){} }
function normMatch(s){ return String(s||'').replace(/\s+/g,' ').trim(); }
function turnMatchesMessage(turn, userMsg, assistantMsg){ const pv=normMatch(turn&&turn.preview), rp=normMatch(turn&&turn.reply), ut=normMatch(userMsg&&userMsg.text), ht=normMatch(assistantMsg&&assistantMsg.text); return (!pv||ut.startsWith(pv))&&(!rp||ht.startsWith(rp)); }
async function hydrateCurrentProcesses(v){
 const root=(statusContent(v).conversation_root)||currentRoot||''; if(!root) return;
 let rows=turnCache[root];
 if(!Array.isArray(rows)){ try{ const r=await fetch('/api/sessions?root='+encodeURIComponent(root),{cache:'no-store'}); const j=await r.json(); rows=(j&&j.ok!==false&&!j.error)?(j.periods||[]):[]; if(rows.length) turnCache[root]=rows; }catch(e){ return; } }
 rows=rows.slice().sort((a,b)=>String(a.first_ts||'').localeCompare(String(b.first_ts||'')));
 const items=(v.messages&&v.messages.items)||[]; const pending=[]; let last=-1;
 for(let i=0;i+1<items.length;i++){
  if(items[i].role!=='driver'||items[i+1].role!=='helix') continue;
  const key=mkey(items[i+1]); if(processByAnchor[key]&&processByAnchor[key].timeline) continue;
  const tk=root+'|'+key; if(processHydrateTried.has(tk)) continue;
  let found=-1; for(let j=last+1;j<rows.length;j++){ if(turnMatchesMessage(rows[j],items[i],items[i+1])){ found=j; break; } }
  if(found<0) found=rows.findIndex(t=>turnMatchesMessage(t,items[i],items[i+1]));
  if(found>=0){ last=found; pending.push([tk,key,rows[found].period_id]); }
 }
 if(!pending.length) return;
 for(const [tk] of pending) processHydrateTried.add(tk);
 for(const [tk,key,pid] of pending){
  try{ const r=await fetch('/api/trace?period='+encodeURIComponent(pid),{cache:'no-store'}); const j=await r.json(); if(!j||j.error||!j.events) continue; const tl=buildTimeline(j.events); const us=extractUsage(j.events); const mf=extractManifest(j.events); if(!tl.length&&!us.length&&!mf) continue; const p=processByAnchor[key]||{}; p.timeline=tl; if(us.length) p.usage=us; if(mf) p.manifest=mf; else delete p.manifest; p.period=pid; p.enriched=true; processByAnchor[key]=p; }catch(e){}
 }
 try{ localStorage.setItem('cellrix.proc.v3',JSON.stringify(processByAnchor)); }catch(e){}
 if(lastState) renderMessages(lastState);
}
function approvalStatusText(status){
 const s=String(status||'');
 const map={tool_completed:'已执行并完成',tool_failed:'工具执行失败',approval_pending:'仍在待批',approval_resume_in_progress:'已有续接请求正在处理中',approval_continuation_consumed:'续接已消费或已终止',approval_continuation_unknown:'找不到待批续接',tentacle_approval_denied:'Tentacle 拒绝审批',tentacle_execution_frozen:'执行已冻结',tentacle_approval_unavailable:'审批通道不可用',tentacle_security_state_unavailable:'安全状态不可用',tentacle_approval_protocol_error:'审批协议错误',approval_resume_journal_failed:'记录落盘失败',bad_request:'请求参数错误'};
 return map[s]?map[s]+'（'+s+'）':s;
}
function approvalExpiry(ms){
 const n=Number(ms); if(!isFinite(n)) return String(ms);
 const d=new Date(n); const human=isNaN(d)?'':fmtWhen(d.toISOString());
 return (human?human+' · ':'')+'expires_at_ms='+String(ms);
}
function approvalCurrentPending(){
 return (lastState&&lastState.approval&&lastState.approval.pending)||null;
}
function approvalPendingHtml(p,lastResult){
 const busy=resumeInFlight===true;
 let rows='';
 rows+='<dt>工具</dt><dd>'+esc(p.tool)+'</dd>';
 rows+='<dt>request_id</dt><dd><code>'+esc(p.request_id)+'</code></dd>';
 rows+='<dt>失效时间</dt><dd>'+esc(approvalExpiry(p.expires_at_ms))+'</dd>';
 rows+='<dt>critical reason</dt><dd>'+esc(p.critical_reason)+'</dd>';
 rows+='<dt>action fingerprint</dt><dd><code>'+esc(p.action_fingerprint)+'</code></dd>';
 let h='<div class="approvalCard" data-approval-pending="1" role="region" aria-label="Critical 审批待批">';
 h+='<div class="approvalHead"><span class="approvalBadge">Critical 审批待批</span><span class="approvalSub">HTTP 428 · approval_pending · 等待真实 TTY 人工批准</span></div>';
 h+='<div class="approvalHint">操作者需在真实 TTY 手动运行 <code>tentacle-operator</code>；本页不会执行命令，也不会自动批准、拒绝、freeze 或续接。</div>';
 h+='<dl class="approvalGrid">'+rows+'</dl>';
 h+='<div class="approvalCmdLabel">operator_hint（完整命令，仅在真实 TTY 手动执行）</div>';
 h+='<pre class="approvalCmd" data-operator-hint="1">'+esc(p.operator_hint)+'</pre>';
 h+='<div class="approvalActions"><button type="button" id="approvalCopyBtn" class="inlineAction">复制命令</button>';
 h+='<button type="button" id="approvalResumeBtn" class="approvalResumeBtn"'+(busy?' disabled aria-busy="true"':'')+'>'+(busy?'续接中…':'续接此工具')+'</button></div>';
 h+='<div class="approvalNote" id="approvalCopyNote">'+(approvalCopyNote?esc(approvalCopyNote):'复制命令只复制文本；续接仅在点击按钮后发送一次显式请求。')+'</div>';
 if(approvalActionError) h+='<div class="approvalAlert" role="note">'+esc(approvalActionError)+'</div>';
 h+='</div>';
 if(lastResult) h+=approvalResultHtml(lastResult);
 return h;
}
function approvalResultHtml(r){
 const st=String((r&&r.status)||'');
 const http=Number(r&&r.http_status);
 const executed=(r&&r.executed)===true;
 const journalAlert=http===500 && executed===true && st==='approval_resume_journal_failed';
 const ok=(r&&r.success)===true && st==='tool_completed' && executed===true;
 const stillPending=st==='approval_pending'||st==='approval_resume_in_progress';
 const cls=journalAlert?'danger':(ok?'ok':(stillPending?'':'fail'));
 let rows='';
 if(r&&r.request_id) rows+='<dt>request_id</dt><dd><code>'+esc(r.request_id)+'</code></dd>';
 if(r&&r.tool) rows+='<dt>工具</dt><dd>'+esc(r.tool)+'</dd>';
 if(r&&r.period_id) rows+='<dt>period_id</dt><dd><code>'+esc(r.period_id)+'</code></dd>';
 if(r&&r.journal_path) rows+='<dt>journal_path</dt><dd><code>'+esc(r.journal_path)+'</code></dd>';
 if(r&&r.executed!==undefined) rows+='<dt>executed</dt><dd>'+esc(String(r.executed))+'</dd>';
 if(r&&r.pending!==undefined) rows+='<dt>pending</dt><dd>'+esc(String(r.pending))+'</dd>';
 let h='<div class="approvalCard '+cls+'" data-approval-result="1" role="region" aria-label="Critical 审批续接结果">';
 h+='<div class="approvalHead"><span class="approvalBadge">'+(journalAlert?'必须核对结果':(ok?'续接执行完成':(stillPending?'仍在待批':'续接未成功')))+'</span><span class="approvalSub">HTTP '+esc(String((r&&r.http_status)!==undefined?r.http_status:''))+' · '+esc(approvalStatusText(st))+'</span></div>';
 if(journalAlert) h+='<div class="approvalAlert" role="note">工具已执行，但本地记录落盘失败，请先核对结果，切勿盲目重试</div>';
 if(ok) h+='<div class="approvalScopeNote">只完成这一条待批工具调用，原周期仍为 ApprovalPending，原任务未自动完成。</div>';
 if(executed&&!ok) h+='<div class="approvalScopeNote">仅执行了这一条待批工具调用（executed=true），原周期仍为 ApprovalPending，原任务未自动完成。</div>';
 if(executed) h+='<div class="approvalHint">工具已执行（executed=true）'+(journalAlert?'；本地 journal 落盘失败，请先核对结果。':'。')+'</div>';
 if(rows) h+='<dl class="approvalGrid">'+rows+'</dl>';
 if(r&&r.error) h+='<div class="approvalHint">error：'+esc(String(r.error))+'</div>';
 if(r&&r.detail) h+='<div class="approvalHint">detail：'+esc(String(r.detail))+'</div>';
 if(r&&r.journal_error) h+='<div class="approvalHint">journal_error：'+esc(String(r.journal_error))+'</div>';
 if(r&&r.result&&typeof r.result==='object'){
  let pretty=''; try{ pretty=JSON.stringify(r.result,null,2); }catch(e){ pretty=String(r.result); }
  h+='<div class="approvalCmdLabel">工具结果 (result / tool_result)</div><pre class="approvalResultJson" data-tool-result="1">'+esc(pretty)+'</pre>';
 }
 if(!ok && !journalAlert && !stillPending) h+='<div class="approvalNote">未显示成功，也不会自动重试；请按上述状态核对。</div>';
 if(stillPending) h+='<div class="approvalNote">仍在待批：请先在真实 TTY 完成人工批准，再显式点击「续接此工具」；本页不会自动轮询或自动续接。</div>';
 h+='</div>';
 return h;
}
function renderApproval(v){
 const box=$('approvalSlot'); if(!box) return;
 const ui=(v&&v.approval)||null; const p=ui&&ui.pending?ui.pending:null; const lr=ui&&ui.last_result?ui.last_result:null;
 if(p&&approvalShownId!==p.request_id){ approvalShownId=p.request_id; approvalCopyNote=''; approvalActionError=''; }
 let h='';
 if(p) h+=approvalPendingHtml(p,lr);
 else if(lr) h+=approvalResultHtml(lr);
 else { approvalShownId=''; approvalCopyNote=''; approvalActionError=''; }
 box.innerHTML=h;
 const cb=$('approvalCopyBtn'); if(cb) cb.addEventListener('click',()=>{
  const cur=approvalCurrentPending(); if(!cur) return;
  const text=String(cur.operator_hint||'');
  const done=()=>{ approvalCopyNote='已复制命令文本（未执行）'; renderApproval(lastState); };
  const fail=()=>{ approvalCopyNote='复制失败，请手动选中命令文本'; renderApproval(lastState); };
  if(navigator.clipboard&&navigator.clipboard.writeText){ navigator.clipboard.writeText(text).then(done).catch(()=>{
   try{ const ta=document.createElement('textarea'); ta.value=text; document.body.appendChild(ta); ta.select(); const ok=document.execCommand('copy'); ta.remove(); ok?done():fail(); }catch(e){ fail(); }
  }); } else { try{ const ta=document.createElement('textarea'); ta.value=text; document.body.appendChild(ta); ta.select(); const ok=document.execCommand('copy'); ta.remove(); ok?done():fail(); }catch(e){ fail(); } }
 });
 const rb=$('approvalResumeBtn'); if(rb) rb.addEventListener('click',approvalResume);
}
async function approvalResume(){
 if(resumeInFlight===true) return;
 const cur=approvalCurrentPending(); if(!cur||!cur.request_id) return;
 resumeInFlight=true; approvalCopyNote=''; approvalActionError=''; renderApproval(lastState);
 try{
  const r=await fetch('/api/action',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({action_id:'resume_approval',parameters:{request_id:cur.request_id}})});
  let j; try{ j=await r.json(); }catch(pe){ j={ok:false,error:'bad_response',detail:'HTTP '+r.status+' 非 JSON 响应'}; }
  if(j&&j.approval_result){ /* 服务端已更新 approval 状态，tick 取回并如实渲染 */ }
  else if(j&&j.approval&&j.status==='approval_pending'){ lastStable=''; }
  else if(j&&j.ok===false&&j.error){ approvalActionError='续接失败：'+String(j.error)+(j.detail?'（'+String(j.detail)+'）':''); }
  else if(!j||j.ok!==true){ approvalActionError='续接响应异常：'+(j&&j.error?String(j.error):'bad_response'); }
  lastStable='';
 }catch(e){ approvalActionError='续接请求失败（结果未知，请先核对，不要自动重试）：'+String(e); }
 finally { resumeInFlight=false; try{ await tick(); }catch(e){} renderApproval(lastState); }
}
async function tick(){
 try{
  const r=await fetch('/api/state',{cache:'no-store'}); if(!r.ok) throw new Error('HTTP '+r.status); const raw=await r.text(); const v=JSON.parse(raw);
  const stable=JSON.stringify([v.status,v.activity,v.nodes,v.actions,v.messages,v.approval,localEcho,sendError&&sendError.code]); if(stable===lastStable) return; lastStable=stable; lastState=v;
  const sc=statusContent(v);
  if(Object.prototype.hasOwnProperty.call(sc,'conversation_root')){ const sr=sc.conversation_root||''; if(sr!==currentRoot){ currentRoot=sr; if(sr) openRoots.add(sr); latestEnrichTried=''; } }
  if(Object.prototype.hasOwnProperty.call(sc,'period_anchor')){ const pa=sc.period_anchor||''; if(pa!==selectedTurn) selectedTurn=pa; }
  if(live&&helixCount(v)>live.baseHelix){ const hs=((v.messages&&v.messages.items)||[]).filter(i=>i.role==='helix'); if(hs.length){ const m=hs[hs.length-1]; processByAnchor[mkey(m)]={timeline:(live.steps||[]).slice()}; try{ const ks=Object.keys(processByAnchor); for(const k of ks.slice(0,Math.max(0,ks.length-120))) delete processByAnchor[k]; localStorage.setItem('cellrix.proc.v3',JSON.stringify(processByAnchor)); }catch(e){} } live=null; renderLive(); }
  renderStatus(v); renderSessions(v.nodes.find(n=>n.id==='sessions')); renderApproval(v); renderMessages(v); renderProcess(v); const hs=((v.messages&&v.messages.items)||[]).filter(i=>i.role==='helix'); if(hs.length){ const mh=hs[hs.length-1]; const k=mkey(mh); if(latestEnrichTried!==k){ latestEnrichTried=k; enrichLatestProcess(k,mh.text); } }
  hydrateCurrentProcesses(v);
 }catch(e){ const p=$('pill'); if(p){ p.textContent='连接中断'; p.className='pill danger'; } const n=$('note'); if(n) n.textContent='连接不上：'+String(e); }
}
$('send').onclick=sendAction;
$('queueBtn').onclick=queueDraft;
$('detailClose').onclick=closeTrace;
$('detailScrim').onclick=closeTrace;
$('sideToggle').onclick=()=>{ if($('app').classList.contains('side-open')) closeSide(); else openSide(); };
$('sideScrim').onclick=closeSide; $('sideClose').onclick=closeSide;
$('inp').addEventListener('input',()=>{ autoGrow(); renderComposer(); });
$('inp').addEventListener('keydown',e=>{ if(e.isComposing) return; if(e.key!=='Enter') return; if(sending){ if(!e.shiftKey){ e.preventDefault(); queueDraft(); } return; } if(SEND_KEY==='enter'){ if(!e.shiftKey){ e.preventDefault(); sendAction(); } } else if(e.ctrlKey||e.metaKey){ e.preventDefault(); sendAction(); } });
$('transcript').addEventListener('scroll',()=>{ updateJumpLatest(); });
$('jumpLatest').onclick=()=>{ const t=$('transcript'); try{ t.scrollTo({top:t.scrollHeight,behavior:reduceMotion()?'auto':'smooth'}); }catch(e){ t.scrollTop=t.scrollHeight; } };
try{ const es=new EventSource('/api/events'); es.onmessage=onLiveEvent; }catch(e){}
document.addEventListener('click',e=>{ const t=e.target&&e.target.closest&&e.target.closest('.claimref'); if(!t) return; const b=t.closest('[data-period]'); if(b&&b.dataset.period) showTrace(b.dataset.period); });
document.addEventListener('keydown',onGlobalKey);
const THEME_KEY='cellrix.theme'; let themePref='auto'; try{ themePref=localStorage.getItem(THEME_KEY)||'auto'; }catch(e){}
function themeResolved(p){ return (p==='light'||p==='dark')?p:(matchMedia('(prefers-color-scheme: dark)').matches?'dark':'light'); }
function applyTheme(p){ themePref=(p==='auto'||p==='light'||p==='dark')?p:'auto'; const d=themeResolved(themePref); document.documentElement.setAttribute('data-theme',d); document.documentElement.setAttribute('data-theme-pref',themePref); const b=$('themeBtn'); if(b){ const nm=themePref==='auto'?'自动':themePref==='light'?'浅色':'深色'; const label=themePref==='auto'?'◐ 自动':themePref==='light'?'☀ 浅色':'☾ 深色'; b.textContent=label; b.setAttribute('aria-label','切换主题，当前'+nm); b.title='主题：'+nm+'（点击切换 自动 → 浅色 → 深色）'; } }
function cycleTheme(){ const n=themePref==='auto'?'light':themePref==='light'?'dark':'auto'; applyTheme(n); try{ localStorage.setItem(THEME_KEY,n); }catch(e){} }
try{ $('themeBtn').addEventListener('click',cycleTheme); }catch(e){}
if(window.matchMedia){ const tq=window.matchMedia('(prefers-color-scheme: dark)'); if(tq.addEventListener) tq.addEventListener('change',()=>{ if(themePref==='auto') applyTheme('auto'); }); }
applyTheme(themePref);
syncPlaceholder(); autoGrow(); renderComposer();
ensureSessionIndex().then(()=>{ if(lastState) renderMessages(lastState); });
loadLodestone();
$('modelMenu').addEventListener('click', e=>{ const b=e.target&&e.target.closest&&e.target.closest('.modelopt'); if(!b||b.disabled||modelPending) return; e.preventDefault(); onModelSelect(b.dataset.choice); });
$('modelDd').addEventListener('toggle', ()=>{ if($('modelDd').open) renderModelOptions(); else placeModelMenu(); });
document.addEventListener('click', e=>{ const dd=$('modelDd'); if(dd&&dd.open&&!dd.contains(e.target)) dd.open=false; });
window.addEventListener('resize', ()=>{ const dd=$('modelDd'); if(dd&&dd.open) placeModelMenu(); const app=$('app'); if(app&&window.matchMedia('(min-width:841px)').matches&&app.classList.contains('side-open')){ app.classList.remove('side-open'); $('sideToggle').setAttribute('aria-expanded','false'); sideReturnFocus=null; } setDetailMode(); syncComposerClearance(); });
if(window.ResizeObserver){ const ro=new ResizeObserver(()=>syncComposerClearance()); const cd=$('composerDock'); if(cd) ro.observe(cd); }
setInterval(refreshWorking,1000);
loadLlmOptions();
tick(); setInterval(tick,__REFRESH_MS__);
</script>
</body>
</html>
"##;
    html.replace("__REFRESH_MS__", &refresh_ms.to_string()).replace("__SEND_KEY__", send_key)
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
    /* **Host 只认本机**（2026-12-12 复核读数）：只绑回环挡不住"别的域名解析到 127.0.0.1"——
     * 那种情况下浏览器会把页面当真发给那个域名，`/state` 就被跨站读走。
     * 这**不是鉴权**（没有凭据、没有身份），只是把"这台机器上的这个端口"钉死在 Host 上。 */
    let host_ok = req
        .lines()
        .find(|l| l.to_ascii_lowercase().starts_with("host:"))
        .map(|l| {
            /* 取 `host:` 之后的**字符**（HTTP 头是 ASCII，但判据按文本模式匹配，不写方括号区间）。 */
            let h: String = l.chars().skip(5).collect::<String>().trim().to_ascii_lowercase();
            let host = h.rsplit_once(':').map(|(a, _)| a).unwrap_or(&h).to_string();
            matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]")
        })
        .unwrap_or(false);
    if !host_ok {
        let resp = "HTTP/1.1 403 Forbidden\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: 43\r\nConnection: close\r\n\r\nHost 只接受回环地址（127.0.0.1/localhost/::1）\n";
        let _ = sock.write_all(resp.as_bytes()).await;
        let _ = sock.flush().await;
        let _ = sock.shutdown().await;
        return;
    }
    let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
    /* **自适应视口**（2026-12-16）：`/frame?w=<cols>&h=<rows>` 由页面按窗口尺寸报上来；夹到安全范围。 */
    let (mut vw, mut vh) = (ctx.width, ctx.height);
    if let Some(q) = path.split('?').nth(1) {
        for kv in q.split('&') {
            let mut it = kv.splitn(2, '=');
            let (k, v) = (it.next().unwrap_or(""), it.next().unwrap_or(""));
            if let Ok(n) = v.parse::<u16>() {
                if k == "w" { vw = n.clamp(40, 240); }
                if k == "h" { vh = n.clamp(10, 80); }
            }
        }
    }
    /* **批 3**（2026-12-16）：`POST /api/action` = **既有动作桥的转发**（同 `cellrix-cli action`：
     * `create_transport` → `connect` → `send_action(ActionRequest{action_id, parameters, view_hash})`）。
     * 白名单 = `CapabilityManifest.actions`；未声明/无/坏 id ⇒ **403 具名**。只回环 + Host 钉住（上面已校）。 */
    let method = req.lines().next().unwrap_or("").split_whitespace().next().unwrap_or("");
    if method == "POST" && path.split('?').next().unwrap_or("/") == "/api/action" {
        let body_txt = req.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
        let parsed: Option<serde_json::Value> = serde_json::from_str(&body_txt).ok();
        let reply = match parsed {
            None => ("400 Bad Request", serde_json::json!({"ok": false, "error": "bad_json"})),
            Some(v) => {
                let aid = v.get("action_id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                match ctx.live().await {
                    Err(e) => ("200 OK", serde_json::json!({"ok": false, "error": "unreachable", "detail": e.to_string()})),
                    Ok(live) => {
                        if aid.is_empty() || !live.manifest.actions.iter().any(|a| a.id == aid) {
                            ("403 Forbidden", serde_json::json!({"ok": false, "error": "undeclared_action", "action_id": aid}))
                        } else {
                            let req_action = cellrix_protocol::ActionRequest {
                                action_id: aid.clone(),
                                parameters: v.get("parameters").cloned().unwrap_or(serde_json::json!({})),
                                view_hash: None,
                            };
                            let res = live.transport.lock().await.send_action(req_action).await.map_err(|e| e.to_string());
                            match res {
                                Ok(cellrix_protocol::ActionResponse::Success { message }) => ("200 OK", serde_json::json!({"ok": true, "action_id": aid, "message": message})),
                                Ok(cellrix_protocol::ActionResponse::Failure { error, recoverable }) => ("200 OK", serde_json::json!({"ok": false, "action_id": aid, "error": error, "recoverable": recoverable})),
                                Ok(cellrix_protocol::ActionResponse::Pending { poll_id }) => ("200 OK", serde_json::json!({"ok": true, "action_id": aid, "pending": poll_id})),
                                Ok(cellrix_protocol::ActionResponse::ApprovalPending { pending }) => {
                                    let mut st = live.approval.lock().await;
                                    st.pending = Some(pending.clone());
                                    st.last_result = None;
                                    ("200 OK", serde_json::json!({
                                        "ok": false,
                                        "action_id": aid,
                                        "error": "approval_pending",
                                        "status": "approval_pending",
                                        "pending": true,
                                        "approval": pending,
                                    }))
                                }
                                Ok(cellrix_protocol::ActionResponse::ApprovalResume { outcome }) => {
                                    let mut st = live.approval.lock().await;
                                    if outcome.http_status == 428 {
                                        if let Some(p) = &outcome.pending_approval {
                                            st.pending = Some(p.clone());
                                        }
                                    } else if outcome.status != "approval_resume_in_progress" {
                                        if st.pending.as_ref().map(|p| p.request_id == outcome.request_id).unwrap_or(true) {
                                            st.pending = None;
                                        }
                                    }
                                    st.last_result = Some(outcome.clone());
                                    ("200 OK", serde_json::json!({
                                        "ok": outcome.success,
                                        "action_id": aid,
                                        "status": outcome.status,
                                        "approval_result": outcome,
                                    }))
                                }
                                Err(e) => ("200 OK", serde_json::json!({"ok": false, "error": "send_failed", "detail": e})),
                            }
                        }
                    }
                }
            }
        };
        let (status, v) = reply;
        let body = v.to_string();
        let ctype = "application/json; charset=utf-8";
        let resp = format!(
            "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = sock.write_all(resp.as_bytes()).await;
        let _ = sock.flush().await;
        let _ = sock.shutdown().await;
        return;
    }
    /* FlowModus projection bridge for the model picker. The browser only talks
     * to Cellrix; this endpoint reads the same public projection as the
     * standalone client / automation agent and returns text models only. */
    if method == "GET" && path.split('?').next().unwrap_or("/") == "/api/llm-options" {
        let v = match ctx.flowmodus_contract_endpoint.as_deref() {
            None => serde_json::json!({"ok": false, "error": "flowmodus projection endpoint not configured", "models": [], "routing_groups": [], "suppliers": []}),
            Some(ep) => match cellrix_transport::flowmodus_client::fetch_projection(ep).await {
                Ok(j) => llm_options_from_projection(&j),
                Err(e) => serde_json::json!({"ok": false, "error": e, "models": [], "routing_groups": [], "suppliers": []}),
            },
        };
        let body = v.to_string(); let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}", body.len());
        let _ = sock.write_all(resp.as_bytes()).await; let _ = sock.flush().await; let _ = sock.shutdown().await; return;
    }
    /* Lazy 经历 tree: /api/sessions?root=<root> fetches ONLY that root's period slice.
     * The default /api/state still carries roots only; expanding one root is the only load. */
    if method == "GET" && path.split('?').next().unwrap_or("/") == "/api/sessions" {
        let root = path.split_once('?').and_then(|(_, q)| q.split('&').find_map(|kv| kv.strip_prefix("root="))).unwrap_or("").to_string();
        let v = if root.is_empty() {
            serde_json::json!({"error": "root required"})
        } else if let Some(ep) = ctx.anaphase_endpoint.as_deref() {
            use cellrix_transport::anaphase_client::{AnaphaseClient as _, HttpAnaphaseClient};
            match HttpAnaphaseClient::new(ep).get_session_turns(&root).await {
                Ok(v) => v,
                Err(e) => serde_json::json!({"error": e.to_string(), "periods": []}),
            }
        } else {
            serde_json::json!({"error": "anaphase endpoint not configured (set --anaphase-endpoint or ANAPHASE_CONFIG cap_http_port)", "periods": []})
        };
        let body = v.to_string();
        let ctype = "application/json; charset=utf-8";
        let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}", body.len());
        let _ = sock.write_all(resp.as_bytes()).await; let _ = sock.flush().await; let _ = sock.shutdown().await; return;
    }
    /* DSH-style transient live stream: AgentEvent frames (text/thinking deltas) from the SAME
     * stdio connection. EventSource reads this; /api/state remains the durable truth. */
    if method == "GET" && path.split('?').next().unwrap_or("/") == "/api/events" {
        let live = match ctx.live().await { Ok(l) => l, Err(e) => { let b = serde_json::json!({"error": e.to_string()}).to_string(); let r = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}", b.len()); let _ = sock.write_all(r.as_bytes()).await; return; } };
        let mut rx = live.events.subscribe();
        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-cache\r\nX-Accel-Buffering: no\r\nConnection: close\r\n\r\n";
        if sock.write_all(head.as_bytes()).await.is_err() || sock.flush().await.is_err() { return; }
        let mut ping = tokio::time::interval(std::time::Duration::from_secs(15));
        loop {
            tokio::select! {
                ev = rx.recv() => { match ev { Ok(ev) => { if !matches!(ev, AgentEvent::Snapshot(_) | AgentEvent::Heartbeat { .. } | AgentEvent::Manifest(_)) { if let Ok(j) = serde_json::to_string(&ev) { if sock.write_all(format!("data: {j}\n\n").as_bytes()).await.is_err() || sock.flush().await.is_err() { break; } } } }, Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue, Err(_) => break } }
                _ = ping.tick() => { if live.dead.load(Ordering::Relaxed) || sock.write_all(b": ping\n\n").await.is_err() || sock.flush().await.is_err() { break; } }
            }
        }
        let _ = sock.shutdown().await; return;
    }
    /* ProveTrack memory evidence: one period's session events, proxied so the WebUI
     * (same origin) can render retrieval nodes/edges without CORS or a second port. */
    if method == "GET" && path.split('?').next().unwrap_or("/") == "/api/trace" {
        let period = path.split_once('?').and_then(|(_, q)| q.split('&').find_map(|kv| kv.strip_prefix("period="))).unwrap_or("").to_string();
        let v = if period.is_empty() {
            serde_json::json!({"error": "period required", "events": []})
        } else if let Some(ep) = ctx.anaphase_endpoint.as_deref() {
            use cellrix_transport::anaphase_client::{AnaphaseClient as _, HttpAnaphaseClient};
            match HttpAnaphaseClient::new(ep).get_session_events(&period).await {
                Ok(v) => v,
                Err(e) => serde_json::json!({"error": e.to_string(), "events": []}),
            }
        } else {
            serde_json::json!({"error": "anaphase endpoint not configured", "events": []})
        };
        let body = v.to_string();
        let resp = format!("HTTP/1.1 200 OK
Content-Type: application/json; charset=utf-8
Content-Length: {}
Cache-Control: no-store
Connection: close

{body}", body.len());
        let _ = sock.write_all(resp.as_bytes()).await; let _ = sock.flush().await; let _ = sock.shutdown().await; return;
    }
    if method == "GET" && path.split('?').next().unwrap_or("/") == "/api/session-index" {
        let limit = path.split_once('?').and_then(|(_, q)| q.split('&').find_map(|kv| kv.strip_prefix("limit="))).and_then(|v| v.parse::<usize>().ok()).unwrap_or(1000).clamp(1, 2000);
        let v = if let Some(ep) = ctx.anaphase_endpoint.as_deref() {
            use cellrix_transport::anaphase_client::HttpAnaphaseClient;
            match HttpAnaphaseClient::new(ep).session_index(limit).await { Ok(v) => v, Err(e) => serde_json::json!({"error": e.to_string(), "periods": []}) }
        } else { serde_json::json!({"error": "anaphase endpoint not configured", "periods": []}) };
        let body = v.to_string(); let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}", body.len());
        let _ = sock.write_all(resp.as_bytes()).await; let _ = sock.flush().await; let _ = sock.shutdown().await; return;
    }
    /* Lodestone theme-card library: read-only facade over Anaphase /v1/lodestone. */
    if method == "GET" && path.split('?').next().unwrap_or("/") == "/api/lodestone" {
        let q = path.split_once('?').map(|(_,q)| q).unwrap_or("");
        let v = if let Some(ep) = ctx.anaphase_endpoint.as_deref() {
            use cellrix_transport::anaphase_client::HttpAnaphaseClient;
            match HttpAnaphaseClient::new(ep).lodestone(q).await { Ok(v) => v, Err(e) => serde_json::json!({"ok": false, "error": e.to_string(), "cards": []}) }
        } else { serde_json::json!({"ok": false, "error": "anaphase endpoint not configured", "cards": []}) };
        let body = v.to_string(); let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}", body.len());
        let _ = sock.write_all(resp.as_bytes()).await; let _ = sock.flush().await; let _ = sock.shutdown().await; return;
    }
    /* Latest response trace: used only to attach memory fragments to the newest committed
     * process block (same /v1/events source as 证轨; no second fact). */
    if method == "GET" && path.split('?').next().unwrap_or("/") == "/api/latest-trace" {
        let v = if let Some(ep) = ctx.anaphase_endpoint.as_deref() {
            use cellrix_transport::anaphase_client::HttpAnaphaseClient;
            match HttpAnaphaseClient::new(ep).latest_session_events().await { Ok(v) => v, Err(e) => serde_json::json!({"error": e.to_string(), "events": []}) }
        } else { serde_json::json!({"error": "anaphase endpoint not configured", "events": []}) };
        let body = v.to_string(); let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}", body.len());
        let _ = sock.write_all(resp.as_bytes()).await; let _ = sock.flush().await; let _ = sock.shutdown().await; return;
    }
    let (status, ctype, body) = match path.split('?').next().unwrap_or("/") {
        "/" => ("200 OK", "text/html; charset=utf-8", page(ctx.refresh_ms, &ctx.send_key)),
        "/state" => {
            let t0 = std::time::Instant::now();
            match ctx.snapshot().await {
            Ok((snap, manifest)) => (
                "200 OK",
                "text/plain; charset=utf-8",
                format!(
                    "{}{}",
                    took_ms_line(t0.elapsed()),
                    state_body(&snap, &manifest, ctx.width, ctx.height)
                ),
            ),
            /* **缺数据要具名**（同族纪律：不可达不得显示成正常）。 */
            Err(e) => (
                "200 OK",
                "text/plain; charset=utf-8",
                format!(
                    "{}UNREACHABLE: {e}\n（本页只读·半成品；agent 未连上时不显示任何伪造内容）",
                    took_ms_line(t0.elapsed())
                ),
            ),
            }
        }
        "/api/state" => {
            /* **数据面（薄层）**（2026-12-16 · I.84）：**结构化**事实，不是字符帧也不是行文本。
             * 每个字段可追溯回同源投影（`SemanticSnapshot`）；对话为空时**必须**带 `unprojected: true`（不伪造）。 */
            match ctx.snapshot_with_approval().await {
                Ok((snap, manifest, approval)) => {
                    let t0 = std::time::Instant::now();
                    let v = api_state(&snap, &manifest, Some(&approval), ctx.width, ctx.height, t0.elapsed());
                    ("200 OK", "application/json; charset=utf-8", v)
                }
                Err(e) => (
                    "200 OK",
                    "application/json; charset=utf-8",
                    serde_json::json!({"unreachable": e.to_string(), "messages": {"items": [], "unprojected": true}, "approval": null}).to_string(),
                ),
            }
        }
        "/frame" => {
            /* **W1/W2**（2026-12-16）：**TUI 的同一帧**（无头直调 `cellrix_ui::render_frame`：同 Renderer、同布局、同主题）
             * 渲染成 HTML 网格（逐格 span 带前景色）。不再是 `rows()` 文本的 cat。 */
            match ctx.snapshot().await {
                Ok((snap, manifest)) => (
                    "200 OK",
                    "text/html; charset=utf-8",
                    frame_html(&cellrix_ui::render_frame(&snap, Some(&manifest), vw, vh), ctx.refresh_ms),
                ),
                Err(e) => (
                    "200 OK",
                    "text/plain; charset=utf-8",
                    format!("UNREACHABLE: {e}\n（agent 未连上时不显示伪造帧）"),
                ),
            }
        }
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

/// **文本分支不转义**（2026-12-12 复核读数）：`/state` 是 `text/plain`，页面用 `textContent` 赋值
/// ⇒ 浏览器**不解析**标签，转义的威胁模型不成立；而转义会把 `<` 变成 `&lt;`（4 个字符），
/// 使 `/state` 上的字 **≠** `cellrix_ui::rows()` 的网格字——那就违背了"人和模型能指着同一个格子说话"。
/// HTML 分支（页面模板）该转义的地方在 `page()` 里各自处理，不经过这里。
fn esc_free(body: String, ctype: &str) -> String {
    let _ = ctype; // 两个分支现在都原样返回；保留签名以便"将来只改一处"时看得见这里
    body
}

struct Ctx {
    mode: TransportMode,
    exec: Option<String>,
    socket: Option<std::path::PathBuf>,
    refresh_ms: u64,
    width: u16,
    height: u16,
    live: tokio::sync::Mutex<Option<Arc<Live>>>,
    anaphase_endpoint: Option<String>,
    flowmodus_contract_endpoint: Option<String>,
    send_key: String,
}

impl Ctx {
    async fn live(&self) -> anyhow::Result<Arc<Live>> {
        let mut slot = self.live.lock().await;
        if let Some(live) = slot.as_ref() {
            if !live.dead.load(Ordering::Relaxed) {
                return Ok(Arc::clone(live));
            }
            *slot = None;
        }
        let live = connect_live(&self.mode, self.exec.clone(), self.socket.clone()).await?;
        *slot = Some(Arc::clone(&live));
        Ok(live)
    }

    async fn snapshot(&self) -> anyhow::Result<(SemanticSnapshot, cellrix_protocol::CapabilityManifest)> {
        let live = self.live().await?;
        let snap = live
            .latest
            .lock()
            .await
            .clone()
            .ok_or_else(|| anyhow::anyhow!("agent online but snapshot not ready"))?;
        Ok((snap, live.manifest.clone()))
    }

    async fn snapshot_with_approval(
        &self,
    ) -> anyhow::Result<(SemanticSnapshot, cellrix_protocol::CapabilityManifest, ApprovalUiState)> {
        let live = self.live().await?;
        let snap = live
            .latest
            .lock()
            .await
            .clone()
            .ok_or_else(|| anyhow::anyhow!("agent online but snapshot not ready"))?;
        let approval = live.approval.lock().await.clone();
        Ok((snap, live.manifest.clone(), approval))
    }
}

/// The WebUI is launched by `up` (ANAPHASE_CONFIG in env). Read only that config's
/// declared cap_http_port so lazy turn fetch needs no second hand-typed address.
fn anaphase_endpoint_from_env() -> Option<String> {
    let cfg = std::env::var("ANAPHASE_CONFIG").ok()?;
    let text = std::fs::read_to_string(cfg).ok()?;
    let port: u16 = text.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == "cap_http_port").then(|| v.trim().trim_matches('"').parse().ok()).flatten()
    })?;
    Some(format!("http://127.0.0.1:{port}"))
}

/// FlowModus read-model endpoint: explicit env (set by `up` from ecosystem/chain.json)
/// or the `flowmodus_contract_endpoint` key in the Anaphase config file. The
/// browser never receives this URL; only the Cellrix backend calls it.
fn flowmodus_endpoint_from_env() -> Option<String> {
    for key in ["ANAPHASE_FLOWMODUS_CONTRACT_ENDPOINT", "FLOWMODUS_CONTRACT_ENDPOINT"] {
        if let Ok(v) = std::env::var(key) {
            if !v.trim().is_empty() { return Some(v.trim().to_string()); }
        }
    }
    let cfg = std::env::var("ANAPHASE_CONFIG").ok()?;
    let text = std::fs::read_to_string(cfg).ok()?;
    text.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == "flowmodus_contract_endpoint")
            .then(|| v.trim().trim_matches('"').trim()).filter(|v| !v.is_empty()).map(str::to_string)
    })
}

fn contract_models_are_text(m: &serde_json::Value) -> bool {
    let mut text = false;
    let mut nontext = false;
    if let Some(tags) = m.get("capability_tags").and_then(|v| v.as_array()) {
        for t in tags.iter().filter_map(|v| v.as_str()) {
            if t == "modality:text" { text = true; }
            else if t.starts_with("modality:") { nontext = true; }
        }
    }
    if let Some(mods) = m.get("capabilities").and_then(|c| c.get("modalities")).and_then(|v| v.as_array()) {
        for x in mods.iter().filter_map(|v| v.as_str()) {
            if x == "text" { text = true; } else if !x.is_empty() { nontext = true; }
        }
    }
    text && !nontext
}

/// Project FlowModus `/api/projection` (ADR-0115) into the picker shape:
/// embedded contract for model facts, plus non-secret connection stages.
/// `consumer_callable` stays whatever FlowModus says (`null` in v1) — never
/// inferred from `authorized`.
fn llm_options_from_projection(v: &serde_json::Value) -> serde_json::Value {
    let contract = match v.get("contract") {
        Some(c) if c.is_object() => c,
        _ => {
            return serde_json::json!({
                "ok": false,
                "error": "flowmodus projection missing contract",
                "models": [],
                "routing_groups": [],
                "suppliers": [],
            })
        }
    };
    let mut out = llm_options_from_contract(contract);
    let suppliers: Vec<serde_json::Value> = v
        .get("suppliers")
        .and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|s| {
                    Some(serde_json::json!({
                        "supplier_id": s.get("supplier_id")?.as_str()?,
                        "connection_state": s.get("connection_state").and_then(|x| x.as_str()).unwrap_or("not_connected"),
                        "directory_available": s.pointer("/stages/directory_available").and_then(|x| x.as_bool()).unwrap_or(false),
                        "authentication_completed": s.pointer("/stages/authentication_completed").and_then(|x| x.as_bool()).unwrap_or(false),
                        "models_discovered": s.pointer("/stages/models_discovered").cloned().unwrap_or(serde_json::Value::Null),
                        "models_enabled": s.pointer("/stages/models_enabled").and_then(|x| x.as_bool()).unwrap_or(false),
                        "consumer_callable": s.pointer("/stages/consumer_callable").cloned().unwrap_or(serde_json::Value::Null),
                    }))
                })
                .collect()
        })
        .unwrap_or_default();
    if let Some(obj) = out.as_object_mut() {
        obj.insert("suppliers".to_string(), serde_json::Value::Array(suppliers));
    }
    out
}

/// Project FlowModus `/api/contract` into the picker shape. Only text models
/// are offered (the route API's auto constraint); unknown capabilities stay
/// `null` — never coerced to 0.
fn llm_options_from_contract(v: &serde_json::Value) -> serde_json::Value {
    let models: Vec<serde_json::Value> = v.get("models").and_then(|x| x.as_array()).map(|arr| arr.iter().filter(|m| contract_models_are_text(m)).map(|m| {
        let caps = m.get("capabilities");
        let val = |k: &str| caps.and_then(|c| c.get(k)).and_then(|x| x.as_u64()).filter(|n| *n > 0);
        serde_json::json!({
            "supplier_id": m.get("supplier_id").and_then(|x| x.as_str()).unwrap_or(""),
            "model_id": m.get("model_id").and_then(|x| x.as_str()).unwrap_or(""),
            "display_name": m.get("display_name").and_then(|x| x.as_str()).filter(|s| !s.is_empty()).or_else(|| m.get("model_id").and_then(|x| x.as_str())).unwrap_or(""),
            "tier": m.get("tier").and_then(|x| x.as_str()).unwrap_or(""),
            "verified": m.get("verified").and_then(|x| x.as_bool()).unwrap_or(false),
            "capability_tags": m.get("capability_tags").cloned().unwrap_or(serde_json::json!([])),
            "capabilities": { "context_window": val("context_window"), "max_output_tokens": val("max_output_tokens") },
        })
    }).collect()).unwrap_or_default();
    let groups: Vec<serde_json::Value> = v.get("routing_groups").and_then(|x| x.as_array()).map(|arr| arr.iter().filter_map(|g| Some(serde_json::json!({
        "id": g.get("id")?.as_str()?,
        "display_name": g.get("display_name").and_then(|x| x.as_str()).unwrap_or(""),
        "description": g.get("description").and_then(|x| x.as_str()).unwrap_or(""),
    }))).collect()).unwrap_or_default();
    serde_json::json!({
        "ok": true,
        "contract_version": v.get("contract_version").and_then(|x| x.as_u64()).unwrap_or(0),
        "registry_digest": v.get("registry_digest").and_then(|x| x.as_str()).unwrap_or(""),
        "models": models,
        "routing_groups": groups,
    })
}

/// 起面。**只允许回环地址**；非回环直接拒（跨机可达就该先有鉴权，那是另一件事）。
pub async fn serve(
    mode: TransportMode,
    exec: Option<String>,
    socket: Option<std::path::PathBuf>,
    bind: &str,
    refresh_ms: u64,
    width: u16,
    height: u16,
    anaphase_endpoint: Option<String>,
    send_key: String,
) -> anyhow::Result<()> {
    let host = bind.rsplit_once(':').map(|(h, _)| h).unwrap_or(bind);
    let loopback = host == "127.0.0.1" || host == "localhost" || host == "[::1]";
    anyhow::ensure!(
        loopback,
        "--bind 只允许回环地址（现在给的是 {bind}）：跨机可达必须先有鉴权口径（属 ②），本半成品不做"
    );
    /* **`--refresh-ms 0` 会变成忙轮**（2026-12-12 实测）：页面 `setInterval(tick,0)` ⇒
     * 每个 tick 都起一个 agent 进程，一个笔误就能把机器打满。下限 100ms，越界**具名**。 */
    let refresh_ms = if refresh_ms < 100 {
        println!("[serve] --refresh-ms {refresh_ms} 低于下限 100 ⇒ 取 100（0 会变成忙轮：每个 tick 起一个 agent）");
        100
    } else {
        refresh_ms
    };
    let listener = match TcpListener::bind(bind).await {
        Ok(l) => l,
        Err(e) => anyhow::bail!("绑不上 {bind}：{e}（地址要写 host:port，例如 127.0.0.1:50062）"),
    };
    let addr = listener.local_addr()?;
    println!("[serve] 界面（半成品）已在 http://{addr}/ · 只绑回环 · 无鉴权 · 读=/api/state · 动作=/api/action（仅 manifest 已声明） · 每 {refresh_ms}ms 重取");
    let anaphase_endpoint = anaphase_endpoint.filter(|s| !s.trim().is_empty()).or_else(anaphase_endpoint_from_env);
    let flowmodus_contract_endpoint = flowmodus_endpoint_from_env();
    let ctx = Arc::new(Ctx { mode, exec, socket, refresh_ms, width, height, live: tokio::sync::Mutex::new(None), anaphase_endpoint, flowmodus_contract_endpoint, send_key });
    loop {
        let (sock, _peer) = listener.accept().await?;
        let ctx = Arc::clone(&ctx);
        tokio::spawn(async move { handle(sock, ctx).await });
    }
}

#[cfg(test)]
mod tests {
    use super::{api_state, esc_free, state_body};
    use cellrix_protocol::{IntentApplier, NodeType};

    /// **`/state` 与网格逐字相同**（2026-12-12）：文本分支**不许转义**——页面用 `textContent` 赋值，
    /// 浏览器不解析标签；而转义会把 `<` 变成 `&lt;`，让"人和模型指同一个格子"这句话不成立。
    #[test]
    fn the_state_body_is_the_grid_text_verbatim() {
        let mut snap = IntentApplier::snapshot("ready");
        IntentApplier::push_node(
            &mut snap,
            IntentApplier::node(
                "n1",
                NodeType::TextPanel,
                "P",
                serde_json::json!({ "text": "<b>a & b</b>" }),
            ),
        );
        let manifest = cellrix_protocol::CapabilityManifest {
            agent_name: "t".into(),
            version: "0".into(),
            actions: vec![],
            layout_hints: None,
        };
        let body = state_body(&snap, &manifest, 100, 30);
        let rows = cellrix_ui::rows(&snap);
        assert!(
            body.contains(&rows.join("\n")),
            "投影行必须**原样**出现（不转义、不重排）：\n{body}"
        );
        /* 反样本：转义后就不是同一段字了 ⇒ 这条断言会红。 */
        if rows.join("\n").contains('<') || rows.join("\n").contains('&') {
            assert!(
                !body.contains("&lt;") && !body.contains("&amp;"),
                "文本分支不得出现 HTML 实体：\n{body}"
            );
        }
    }

    /// `esc_free` 两向：文本原样、HTML 也原样（页面模板自己负责转义）。
    #[test]
    fn escaping_is_not_applied_to_the_state_text() {
        assert_eq!(esc_free("<a>&".into(), "text/plain; charset=utf-8"), "<a>&");
        assert_eq!(esc_free("<a>&".into(), "text/html; charset=utf-8"), "<a>&");
    }

    #[test]
    fn api_state_uses_the_conversation_field_and_its_watermark() {
        let snap: cellrix_protocol::SemanticSnapshot = serde_json::from_value(serde_json::json!({
            "status": "ready",
            "conversation": {
                "entries": [
                    {"seq": 7, "role": "driver", "text": "hi"},
                    {"seq": 8, "role": "helix", "text": "hello"}
                ],
                "as_of_seq": 8,
                "has_more": true
            }
        }))
        .unwrap();
        let manifest = cellrix_protocol::CapabilityManifest {
            agent_name: "t".into(),
            version: "0".into(),
            actions: vec![],
            layout_hints: None,
        };
        let body = api_state(&snap, &manifest, None, 100, 30, std::time::Duration::from_millis(1));
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["messages"]["unprojected"], false);
        assert_eq!(v["messages"]["as_of_seq"], 8);
        assert_eq!(v["messages"]["has_more"], true);
        assert_eq!(v["messages"]["items"].as_array().unwrap().len(), 2);
        assert_eq!(v["messages"]["items"][0]["anchor"], "#7");
        assert_eq!(v["messages"]["items"][0]["role"], "driver");
        assert_eq!(v["messages"]["items"][0]["text"], "hi");
        assert_eq!(v["messages"]["items"][1]["anchor"], "#8");
        assert_eq!(v["messages"]["items"][1]["role"], "helix");
    }
}

#[cfg(test)]
mod projection_note_tests {
    use super::projection_note;
    use cellrix_protocol::{IntentApplier, NodeType};

    /// **空节点会被 TUI 跳过，但仍在投影里** ⇒ 口径说明必须把这个数报出来（否则读者以为少了一个面板）。
    #[test]
    fn the_note_counts_empty_nodes_and_when_hidden_zones() {
        let mut snap = IntentApplier::snapshot("ready");
        IntentApplier::push_node(
            &mut snap,
            IntentApplier::node("panel", NodeType::TextPanel, "P", serde_json::json!({ "text": "x" })),
        );
        IntentApplier::push_node(
            &mut snap,
            IntentApplier::node("blank", NodeType::TextPanel, "B", serde_json::json!({ "text": "" })),
        );
        let note = projection_note(&snap, 2);
        assert!(note.contains("empty=1"), "空节点必须被数出来：{note}");
        assert!(note.contains("when_hidden=2"), "被 when 挡下的区数必须如实：{note}");
        assert!(note.starts_with("projection_note:"), "要有一个可取的前缀：{note}");

        /* 反向：没有空节点时不得报 1（防"恒报"）。 */
        let mut clean = IntentApplier::snapshot("ready");
        IntentApplier::push_node(
            &mut clean,
            IntentApplier::node("panel", NodeType::TextPanel, "P", serde_json::json!({ "text": "x" })),
        );
        assert!(projection_note(&clean, 0).contains("empty=0"));
    }

    #[test]
    fn stage2_stage0_consumption_baseline_is_wired() {
        let p = super::page(1000, "ctrl-enter");
        for token in [
            "--sys-canvas:", "--sys-surface:", "--sys-brand:", "--sys-text-1:", "--sys-overview-mark:",
            "--selection-container-surface:", "--selection-indicator-color:", "--focus-ring-color:",
            "--focus-ring-width:", "--focus-ring-offset:", "--focus-ring-reach:",
            "--motion-feedback-duration:", "--motion-state-duration:", "--motion-reveal-duration:",
            "--motion-reveal-offset:", "--overview-hit-size:", "--overview-inset:",
            "--overview-ladder-pitch:", "--overview-ladder-max-block:", "--overview-ladder-fade:",
        ] {
            assert!(p.contains(token), "Stage0 role token missing from the WebUI: {token}");
        }
        assert!(p.contains("[data-focus-owner]:has([data-focus-input]:focus-visible)"));
        assert!(p.contains("[data-focus-input]:focus-visible{outline:none}"));
        assert!(p.contains("[data-focus-clip]:has(:focus-visible){overflow:clip;overflow-clip-margin:var(--focus-ring-reach)}"));
        assert!(p.contains("[data-focus-scroll]{padding:var(--focus-ring-reach);margin:calc(var(--focus-ring-reach) * -1);scroll-padding:var(--focus-ring-reach)}"));
        for hook in ["data-focus-owner", "data-focus-input", "data-focus-clip", "data-focus-scroll"] {
            assert!(p.contains(hook), "Stage0 focus hook missing from the WebUI: {hook}");
        }
        for id in ["turnOverview", "turnOverviewTrack", "chatView"] {
            assert!(p.contains(&format!("id=\"{id}\"")), "Stage0 overview anchor missing: {id}");
        }
        assert!(p.contains("class=\"msg-ai\""));
        assert!(p.contains("class=\"turn-overview-mark\""));
        assert!(p.contains("class=\"turn-outline-row\""));
    }

    #[test]
    fn conversation_workbench_shell_layout_and_responsive_contract() {
        let p = super::page(1000, "ctrl-enter");
        assert!(
            p.contains("<aside id=\"side\""),
            "full-height left rail is the sessions region"
        );
        assert!(
            p.contains("<header id=\"topbar\" data-focus-clip>") && p.contains("id=\"convTitle\""),
            "conversation-local topbar owns the title"
        );
        assert!(p.contains("新对话"), "missing title falls back to 新对话");
        assert!(
            p.contains("grid-template-columns:var(--side-w) minmax(0,1fr)"),
            "shell spans the viewport beside a 280px rail"
        );
        assert!(
            !p.contains("max-width:1320px"),
            "old centered 1320px shell must be gone"
        );
        assert!(
            p.contains("--side-w:280px")
                && p.contains("--read-measure:680px")
                && p.contains("--chat-col:760px")
                && p.contains("--composer-col:792px"),
            "feature-local measures are declared"
        );
        assert!(p.contains("#app.detail-open{grid-template-columns:var(--side-w) minmax(0,1fr) clamp(340px,28vw,420px)}"), "wide detail is a third grid column, not an overlay");
        assert!(
            p.contains("@media (max-width:1199px)")
                && p.contains("#app.detail-open #detailPanel{display:flex}")
                && p.contains("#app.detail-open #detailScrim{display:block}"),
            "below 1200px detail becomes a sheet with scrim"
        );
        assert!(
            p.contains("@media (max-width:840px)")
                && p.contains("#sideToggle")
                && p.contains("id=\"sideScrim\"")
                && p.contains("id=\"sideClose\""),
            "below 840px the rail becomes an off-canvas drawer with exit"
        );
        assert!(
            p.contains("#app.side-open #side{transform:none;visibility:visible;")
                && p.contains("#side{position:fixed;inset:0 auto 0 0;width:var(--side-w);"),
            "closed drawer is visibility-hidden and not tabbable"
        );
        assert!(
            p.contains("id=\"detailScrim\"") && p.contains("id=\"detailPanel\""),
            "detail sheet scrim and panel exist"
        );
        assert!(
            p.contains("function openSide")
                && p.contains("function closeSide")
                && p.contains("function trapFocus"),
            "drawer/sheet focus management functions exist"
        );
        assert!(
            !p.contains("id=\"modelbar\"") && !p.contains("id=\"foot\""),
            "old floating modelbar/foot rows are gone"
        );
        assert!(
            !p.contains("<aside id=\"sess\""),
            "old non-scrolling sessions column is gone"
        );
        assert!(
            p.contains("details.root")
                && p.contains("/api/sessions?root=")
                && p.contains("renderSessions"),
            "lazy root tree remains"
        );
        assert!(
            p.contains("id=\"lode\"") && p.contains("/api/lodestone") && p.contains("lodebadge"),
            "theme cards remain in the rail"
        );
        assert!(
            p.contains("id=\"process\"") && p.contains("class=\"sideDebug\""),
            "debug projection is demoted to a collapsed rail entry"
        );
    }

    #[test]
    fn p0_send_failure_queue_and_no_fake_stop_contract() {
        let p = super::page(1000, "ctrl-enter");
        assert!(
            !p.contains("下一轮"),
            "the old 下一轮 wording is removed from DOM/JS"
        );
        assert!(
            !p.contains("steer_message"),
            "busy send must never silently call steer_message"
        );
        assert!(
            p.contains("id=\"queueBtn\"")
                && p.contains("本轮结束后发送")
                && p.contains("function queueDraft"),
            "explicit post-turn queue action exists"
        );
        assert!(
            p.contains("sendQueue.length>=20") && p.contains("已排队：本轮结束后发送"),
            "queue has a bounded state and visible count"
        );
        assert!(
            p.contains("if(e.isComposing) return;")
                && p.contains(
                    "if(sending){ if(!e.shiftKey){ e.preventDefault(); queueDraft(); } return; }"
                ),
            "IME-safe Enter queues while sending instead of interrupting"
        );
        assert!(
            p.matches("role=\"alert\"").count() == 1
                && p.contains("<div class=\"senderror\" role=\"alert\">"),
            "only the local send error bar is role=alert"
        );
        assert!(
            !p.contains("aria-live=\"assertive\""),
            "no assertive live stream"
        );
        assert!(
            p.contains("id=\"messages\" class=\"msg-ai\" role=\"log\" aria-live=\"polite\"")
                && p.contains("id=\"live\" aria-live=\"polite\""),
            "conversation stream stays polite log"
        );
        assert!(
            p.contains("function sendErrorReason")
                && p.contains("草稿已保留")
                && p.contains("data-retry-send")
                && p.contains("function retryFailedSend"),
            "human reason + preserved draft + retry action"
        );
        assert!(
            p.contains("data-copy-diag")
                && p.contains("function copySendDiag")
                && p.contains("errdiag")
                && p.contains("recoverable: "),
            "code/detail/recoverable/raw diagnosis is folded and copyable"
        );
        assert!(
            p.contains("function fetchWithTimeout")
                && p.contains("AbortController")
                && p.contains("20000"),
            "send has a 20s timeout instead of hanging forever"
        );
        assert!(
            p.contains("sendError=null; turnCache={}")
                && !p.contains("sending=true; sendStartedAt=Date.now(); sendError=null"),
            "error clears only after send succeeds, not before retry"
        );
        assert!(
            p.contains("重试发送上一条失败消息") && p.contains("发送中，当前消息尚未完成"),
            "send button swaps accessible labels with state"
        );
        assert!(
            !p.contains("停止") && !p.contains("cancel_turn"),
            "no fake stop/cancel UI without backend action"
        );
    }

    #[test]
    fn p0_r2_failure_modes_queue_cap_and_polite_live_contract() {
        let p = super::page(1000, "ctrl-enter");
        assert!(
            p.contains("code:aborted?'timeout':'network_error'")
                && p.contains("code:String((j&&j.error)||'send_failed')")
                && p.contains("raw:{ok:false,error:aborted?'timeout':'network_error'")
                && p.contains("code==='timeout'")
                && p.contains("code==='network_error'")
                && p.contains("code==='send_failed'"),
            "three distinct failure modes keep explicit timeout/network_error/send_failed codes"
        );
        assert!(
            p.contains("sendQueue.length>=20")
                && p.contains("队列已满（最多 20 条）")
                && p.contains("if(sendQueue.length) $('note').textContent='发送失败；已排队 '+sendQueue.length+' 条尚未发送'")
                && p.contains("const next=sendQueue.shift(); if(next){ await runSend(next); return; }"),
            "queue is bounded at 20, preserved on failure, and advances only after success"
        );
        assert!(
            p.contains("function retryFailedSend(){ if(sending||!sendError) return; const text=sendError.text;")
                && p.contains("if($('inp') && !$('inp').value.trim()){ $('inp').value=text; autoGrow(); }"),
            "failed send restores matching prompt before retry"
        );
        assert!(
            p.contains("id=\"messages\" class=\"msg-ai\" role=\"log\" aria-live=\"polite\" aria-relevant=\"additions text\"")
                && p.contains("id=\"live\" aria-live=\"polite\"")
                && p.contains("<div class=\"senderror\" role=\"alert\">")
                && p.matches("role=\"alert\"").count() == 1
                && !p.contains("aria-live=\"assertive\""),
            "transcript/live stay polite and only the local error uses role=alert"
        );
    }

    #[test]
    fn p1_retry_last_is_single_new_turn_with_busy_guard_contract() {
        let p = super::page(1000, "ctrl-enter");
        assert!(
            p.contains("function lastSettledPair(v)")
                && p.contains("answer.role!=='helix'")
                && p.contains("prev.role!=='driver'")
                && p.contains("String(prev.text||'').trim()"),
            "only a settled Helix answer with non-empty preceding driver prompt qualifies"
        );
        assert!(
            p.contains("i===items.length-1&&it.role==='helix'")
                && p.contains("lastHelix?retryLastHtml(v):''"),
            "retry action attaches only to the last settled Helix reply"
        );
        assert!(
            p.contains("class=\"retryLast\" data-retry-last")
                && p.contains("重试上一条")
                && p.contains("把上一条提问作为新一轮重新发送，旧回答保留")
                && p.contains("type=\"button\""),
            "native secondary button names its new-turn, keep-old-reply semantics"
        );
        assert!(
            p.contains("const blocked=sending||sendQueue.length>0")
                && p.contains("data-retry-last'+(blocked?' disabled':'')")
                && p.contains("function retryLastTurn(){ if(sending||sendQueue.length>0) return;"),
            "busy/queued state disables retry and handler refuses to bypass the queue"
        );
        assert!(
            p.contains("runSend(pair.prompt);")
                && !p.contains("retryLastTurn(){ if(sending||sendQueue.length>0) return; const pair=lastSettledPair(lastState); if(!pair) return; delete"),
            "retry reuses send_message as a new turn and never deletes/replaces old replies"
        );
        assert!(
            p.contains(".retryLast{min-height:var(--hit-min)")
                && p.contains(".retryLast[data-state='hover']")
                && !p.contains(":hover"),
            "retry target keeps 44px hit height and state-hook hover contract"
        );
        assert!(
            p.contains("if(lastState) renderMessages(lastState); updateJumpLatest();"),
            "completed send re-renders so retry re-enables after busy state clears"
        );
    }

    #[test]
    fn p2_composer_whole_card_scroll_follow_and_clearance_contract() {
        let p = super::page(1000, "ctrl-enter");
        assert!(
            p.contains("<div id=\"composer\" class=\"composer-card\" data-focus-owner>")
                && p.contains("id=\"modelDd\"")
                && p.contains("id=\"modelMenu\""),
            "single composer card owns the model selector"
        );
        assert!(
            p.contains("min-height:36px;max-height:var(--composer-input-max)")
                && p.contains("line-height:24px")
                && p.contains("--composer-input-max:344px"),
            "textarea grows 1-14 lines before inner scroll"
        );
        assert!(
            p.contains("function autoGrow")
                && p.contains("function syncComposerClearance")
                && p.contains("ResizeObserver")
                && p.contains("scrollPaddingBottom"),
            "scroll-padding tracks live composer height"
        );
        assert!(
            p.contains("function nearBottom")
                && p.contains("function updateJumpLatest")
                && p.contains("回到最新 ↓")
                && p.contains("正在生成 · 回到底部 ↓"),
            "streaming follows only near bottom and shows jump-latest"
        );
        assert!(
            p.contains("const keep=first||nearBottom(t)")
                && p.contains("const prevTop=t.scrollTop")
                && p.contains(
                    "if(keep){ t.scrollTop=t.scrollHeight; } else { t.scrollTop=prevTop; }"
                ),
            "re-render preserves reading position when user scrolled up"
        );
        assert!(
            p.contains("if(SEND_KEY==='enter')")
                && p.contains("e.ctrlKey||e.metaKey")
                && p.contains("function syncPlaceholder"),
            "send key default and placeholder stay in sync"
        );
        assert!(
            p.contains("id=\"queueHint\"") && p.contains("不会打断当前回答"),
            "queue/Enter semantics are visibly explained while busy"
        );
        assert!(
            p.contains("min-height:var(--hit-min)") && p.contains("--hit-min:44px"),
            "44px hit target token is applied"
        );
        assert!(
            !p.contains("modelbar"),
            "model selector is not duplicated in a floating bar"
        );
    }

    #[test]
    fn p3_wb_roles_semantic_distinctions_and_state_hooks() {
        let p = super::page(1000, "ctrl-enter");
        assert!(
            p.contains("--wb-link:#1d6f98")
                && p.contains("--wb-link:#6db7d9")
                && p.contains("--wb-hashtag-bg:#101010")
                && p.contains("--wb-code-bg:#151515"),
            "light/dark --wb-* semantic roles are defined"
        );
        for old in [
            "--blue",
            "--violet",
            "--green",
            "--red",
            "--amber",
            "--dim",
            "--selected",
            "--hover:",
            "--chip-",
            "--code-",
        ] {
            assert!(
                !p.contains(old),
                "old semantic alias {old} must not remain as a role"
            );
        }
        assert!(
            !p.contains(":hover")
                && p.contains("[data-state='hover']")
                && p.contains("STATE_SEL='button,summary,.turn,textarea,a,.claimref'"),
            "state styling uses data-state, no :hover pseudo"
        );
        assert!(
            p.contains(".hashtag{")
                && p.contains("<span class=\"hashtag\">")
                && p.contains("cursor:default"),
            "hashtags are static chips; tags are not interactive"
        );
        assert!(
            p.contains(".claimref{")
                && p.contains("class=\"claimref\"")
                && p.contains(".claimref::after")
                && p.contains("min-height:24px"),
            "claim reference is a distinct clickable anchor with expanded hit area"
        );
        assert!(
            p.contains(".md a{color:var(--wb-link)")
                && p.contains(".md code{background:var(--wb-code-bg)")
                && p.contains(
                    "::selection{background:var(--wb-selection-bg);color:var(--wb-selection-fg)}"
                ),
            "links, inline code and selection have separate roles"
        );
        assert!(p.contains(".pill.busy{background:var(--wb-running-bg)") && p.contains(".lodebadge.aligned{background:var(--wb-success-bg)") && p.contains(".senderror{max-width:var(--read-measure);margin:12px auto;padding:10px 12px;border:1px solid var(--wb-danger-border);border-radius:var(--radius-md);background:var(--wb-danger-bg)"), "status colors pair fg/bg");
        assert!(
            p.contains(".turn.active{background:var(--wb-row-selected)")
                && p.contains("box-shadow:inset 2px 0 0 var(--wb-row-selected-indicator)"),
            "selected row uses --wb-row-selected + indicator"
        );
        assert!(
            p.contains("0.5px") && p.contains("D-003"),
            "unresolved 0.5px/1px line width is flagged, not claimed compliant"
        );
        assert!(
            p.contains("data-theme=\"dark\"")
                && p.contains("THEME_KEY='cellrix.theme'")
                && p.contains("prefers-reduced-motion"),
            "theme + reduced-motion hooks remain"
        );
    }

    #[test]
    fn p4_memory_in_process_and_turn_detail_contract() {
        let p = super::page(1000, "ctrl-enter");
        assert!(
            p.contains("function normalizeMemory")
                && p.contains("function memoryRetrievalHtml")
                && p.contains("function memoryItemHtml")
                && p.contains("details.memretrieval"),
            "memory retrieval is a fold inside the process"
        );
        assert!(
            p.contains("检索记忆 '+mem.included.length+'/'+mem.total+' 条")
                && p.contains("系统备注 ")
                && p.contains("用户插话 "),
            "process summary counts real event types"
        );
        assert!(
            p.contains("实际注入 '+k+' / 检索 '+total+' 条")
                && p.contains("budget-dropped 未注入")
                && p.contains("预算裁剪未注入"),
            "injected K vs budget-dropped M-K are shown separately"
        );
        assert!(
            !p.contains("turnContextHtml")
                && !p.contains("上下文注入")
                && !p.contains("slice(0,600)"),
            "old context-injection block and forced 600-char truncation are gone"
        );
        assert!(
            p.contains("function extractL2")
                && p.contains("Claim 卡片")
                && p.contains("function extractManifest")
                && p.contains("上下文三泳道"),
            "technical evidence holds L2 claims/manifest"
        );
        assert!(
            p.contains("本轮详情")
                && p.contains("Turn '+period")
                && p.contains("完整 trace JSON")
                && p.contains("function renderTrace"),
            "detail is renamed and titled with the Turn id + full trace JSON"
        );
        assert!(
            p.contains("function selectTurn")
                && p.contains("showTrace(period,null,{keepFocus:true})")
                && p.contains("function closeTrace")
                && p.contains("detailReturnPeriod"),
            "detail stays synced with selected turn and restores focus"
        );
        assert!(
            p.contains("function renderTrace")
                && p.contains("details.tsec")
                && p.contains("data-node"),
            "trace sections are scannable and deep-linkable"
        );
    }

    #[test]
    fn webui_sessions_tree_is_lazy_and_default_closed() {
        let p = super::page(1000, "ctrl-enter");
        assert!(
            p.contains("<aside id=\"side\""),
            "left rail hosts the sessions tree"
        );
        assert!(
            p.contains("/api/sessions?root="),
            "expansion fetches only the root slice"
        );
        assert!(
            p.contains("details.root"),
            "roots are a collapsible tree, not a <select>"
        );
        assert!(
            !p.contains("<select id=exp"),
            "old always-rendered select is gone"
        );
        assert!(
            p.contains("const stable=JSON.stringify"),
            "unchanged state must not rebuild the DOM (took_ms excluded)"
        );
        assert!(p.contains("renderSessions"), "tree is repainted from state");
        assert!(
            p.contains("/api/trace?period=") && p.contains("memory_retrieval"),
            "memory evidence is reachable from a turn"
        );
        assert!(
            p.contains("function mdBlocks") && p.contains("function mdInline"),
            "safe markdown renderer is present"
        );
        assert!(
            p.contains("function queryTokens")
                && p.contains("检索关键词")
                && p.contains("details.tsec"),
            "本次详情 shows retrieval keywords and scannable sections"
        );
        assert!(
            p.contains("function extractL2") && p.contains("L2 注入"),
            "detail renders injected L2 claims (fallback label when no manifest)"
        );
        assert!(
            p.contains("旧经历已归档"),
            "archived provenance label is present"
        );
        assert!(
            p.contains("function extractManifest") && p.contains("上下文三泳道"),
            "three-lane context manifest is visible in detail"
        );
        assert!(
            p.contains("function turnProcessHtml") && p.contains("data-phase=\"final_answer\""),
            "turn-level final/process projection is present"
        );
        assert!(
            p.contains("class=\"turnproc\"")
                && p.contains("procLineHtml")
                && !p.contains("loopstep"),
            "process is flat, not nested"
        );
        assert!(!p.contains("来源未知"), "legacy 来源未知 label is gone");
        assert!(
            p.contains("data-theme=\"dark\"")
                && p.contains("THEME_KEY='cellrix.theme'")
                && p.contains("themeBtn")
                && p.contains("prefers-reduced-motion")
                && p.contains(":focus-visible"),
            "Lumtact-derived light/dark theme + accessibility hooks present"
        );
        assert!(
            p.contains("function refreshState")
                && p.contains("[data-state='hover']")
                && !p.contains(":hover"),
            "interaction states use single data-state, no hover pseudo"
        );
        assert!(
            p.contains("--hit-min:44px") && p.contains("--radius-md:8px"),
            "44px hit + radius tokens present"
        );
        assert!(
            p.contains("function buildTimeline")
                && p.contains("function extractUsage")
                && p.contains("assistant/usage")
                && p.contains("class=\"uusage\"")
                && p.contains("合计 "),
            "chronological events + model/token usage are drawn from trace"
        );
        assert!(
            p.contains("width:fit-content") && p.contains("max-width:min(70%,620px)"),
            "user bubble stays shrink-to-fit"
        );
        assert!(
            p.contains("sendQueue")
                && p.contains("已排队 ")
                && p.contains("text_message_start")
                && p.contains("live.steps"),
            "busy queue and per-call stream boundaries"
        );
        assert!(
            p.contains("const SEND_KEY='ctrl-enter'")
                && p.contains("if(SEND_KEY==='enter')")
                && p.contains("e.ctrlKey||e.metaKey"),
            "send key defaults to Ctrl/Cmd+Enter and can be configured to Enter"
        );
    }

}

#[cfg(test)]
mod llm_options_tests {
    use super::{contract_models_are_text, llm_options_from_contract, llm_options_from_projection};

    #[test]
    fn projection_adapter_embeds_contract_and_keeps_connection_stages_separate() {
        let projection = serde_json::json!({
            "projection_version": 1,
            "contract": {
                "contract_version": 1,
                "registry_digest": "sha256:proj",
                "models": [
                    {"supplier_id":"acme-ai","model_id":"acme-chat","display_name":"Acme Chat","tier":"free","verified":false,
                     "capability_tags":["modality:text"],"capabilities":null}
                ],
                "routing_groups": [{"id":"all-text","display_name":"全部文本模型","description":"全部文本","endpoints":[]}]
            },
            "suppliers": [{
                "supplier_id":"acme-ai",
                "connection_state":"authorized",
                "stages": {
                    "directory_available": true,
                    "authentication_completed": true,
                    "models_discovered": null,
                    "models_enabled": true,
                    "consumer_callable": null
                }
            }]
        });
        let out = llm_options_from_projection(&projection);
        assert_eq!(out["ok"], true);
        assert_eq!(out["registry_digest"], "sha256:proj");
        assert_eq!(out["models"].as_array().unwrap().len(), 1);
        let supplier = &out["suppliers"][0];
        assert_eq!(supplier["supplier_id"], "acme-ai");
        assert_eq!(supplier["connection_state"], "authorized");
        assert_eq!(supplier["authentication_completed"], true);
        assert_eq!(supplier["models_discovered"], serde_json::Value::Null);
        assert_eq!(supplier["consumer_callable"], serde_json::Value::Null);
        assert_eq!(llm_options_from_projection(&serde_json::json!({}))["ok"], false);
    }

    #[test]
    fn projects_only_text_models_and_keeps_unknown_capabilities_null() {
        let contract = serde_json::json!({
            "contract_version": 1,
            "registry_digest": "sha256:test",
            "models": [
                {"supplier_id":"agnes-ai","model_id":"agnes-3.0-flash","display_name":"Agnes 3.0 Flash","tier":"fast","verified":true,
                 "capability_tags":["modality:text"],"capabilities":{"context_window":524288,"max_output_tokens":65536}},
                {"supplier_id":"agnes-ai","model_id":"agnes-2.5-flash","display_name":"Agnes 2.5 Flash","tier":"fast","verified":false,
                 "capability_tags":["modality:text"],"capabilities":null},
                {"supplier_id":"agnes-ai","model_id":"agnes-video-2.5","display_name":"Agnes Video","tier":"video","verified":true,
                 "capability_tags":["modality:non-text"],"capabilities":null},
                {"supplier_id":"mixed","model_id":"text+image","display_name":"Mixed","tier":"x","verified":true,
                 "capability_tags":["modality:text","modality:image"],"capabilities":null},
                {"supplier_id":"nogod","model_id":"undeclared","display_name":"Undeclared","tier":"x","verified":false,
                 "capability_tags":[],"capabilities":null}
            ],
            "routing_groups": [{"id":"all-text","display_name":"全部文本模型","description":"所有文本模型","endpoints":[]}]
        });
        let out = llm_options_from_contract(&contract);
        assert_eq!(out["ok"], true);
        assert_eq!(out["registry_digest"], "sha256:test");
        let models = out["models"].as_array().unwrap();
        assert_eq!(models.len(), 2, "only pure text models may be offered: {models:?}");
        assert_eq!(models[0]["model_id"], "agnes-3.0-flash");
        assert_eq!(models[0]["capabilities"]["context_window"], 524288);
        assert_eq!(models[0]["capabilities"]["max_output_tokens"], 65536);
        assert_eq!(models[1]["model_id"], "agnes-2.5-flash");
        assert!(models[1]["capabilities"]["context_window"].is_null(), "unknown stays null, never 0");
        assert!(models[1]["capabilities"]["max_output_tokens"].is_null());
        let groups = out["routing_groups"].as_array().unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0]["id"], "all-text");
        assert!(groups[0].get("endpoints").is_none(), "group endpoints/policy stay backend-side");
    }

    #[test]
    fn text_detection_requires_explicit_text_and_no_nontext_modality() {
        assert!(contract_models_are_text(&serde_json::json!({"capability_tags":["modality:text"]})));
        assert!(!contract_models_are_text(&serde_json::json!({"capability_tags":["modality:non-text"]})));
        assert!(!contract_models_are_text(&serde_json::json!({"capability_tags":[]})));
        assert!(contract_models_are_text(&serde_json::json!({"capability_tags":[],"capabilities":{"modalities":["text"]}})));
        assert!(!contract_models_are_text(&serde_json::json!({"capability_tags":["modality:text"],"capabilities":{"modalities":["image"]}})));
    }

    #[test]
    fn picker_page_exposes_model_selector_and_window_copy() {
        let p = super::page(1000, "ctrl-enter");
        assert!(p.contains("id=\"modelDd\"") && p.contains("id=\"modelMenu\""), "compact model disclosure exists");
        assert!(!p.contains("id=\"modelSel\""), "old wide native select is gone");
        assert!(p.contains("details.memretrieval") && p.contains("<details class=\"memitem"), "conversation-process memory is folded inside the turn process");
        assert!(p.contains("当前实例无凭据"), "models without the instance credential are marked unavailable");
        assert!(p.contains("function placeModelMenu") && p.contains(".modelmenu.up{"), "model menu flips upward when the viewport has no room below");
        assert!(p.contains("function hydrateCurrentProcesses") && p.contains("/api/trace?period="), "historical process hydrates from each conversation's own traces, not only global latest");
        assert!(p.contains("/api/llm-options"), "cellrix backend bridge is used (browser never calls FlowModus)");
        assert!(p.contains("set_model_preference"), "selection posts the CAP action");
        assert!(p.contains("下一个 Turn 生效"), "effective time is shown");
        assert!(p.contains("窗口未知"), "unknown window is shown honestly");
        assert!(!p.contains("http://127.0.0.1:60053"), "FlowModus URL must not be embedded in browser page");
    }
}
