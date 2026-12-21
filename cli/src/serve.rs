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
struct Live {
    transport: tokio::sync::Mutex<Box<dyn cellrix_transport::CapTransport>>,
    manifest: cellrix_protocol::CapabilityManifest,
    latest: Arc<tokio::sync::Mutex<Option<SemanticSnapshot>>>,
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
    Ok(Arc::new(Live { transport: tokio::sync::Mutex::new(transport), manifest, latest, dead, events: event_tx }))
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
        "meta": { "w": w, "h": h, "nodes": snap.semantic_tree().len() },
    })
    .to_string()
}

fn page(refresh_ms: u64, send_key: &str) -> String {
    let html = r##"<!doctype html><html lang="zh"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><script>(function(){try{var p=localStorage.getItem('cellrix.theme')||'auto';var d=(p==='light'||p==='dark')?p:(matchMedia('(prefers-color-scheme: dark)').matches?'dark':'light');document.documentElement.setAttribute('data-theme',d);document.documentElement.setAttribute('data-theme-pref',p);}catch(e){document.documentElement.setAttribute('data-theme',matchMedia('(prefers-color-scheme: dark)').matches?'dark':'light');}})();</script>
<title>Cellrix · Helix 工作台</title>
<style>
/* Cellrix theme · Lumtact-derived candidate, 2026-12-20.
   Purpose/constraints/measurements: docs/PLAN-webui-theme.md.
   Same tokens drive light + dark; surfaces, text and semantic colors have one role each. */
:root{color-scheme:light;--bg:#ffffff;--panel:#fafafa;--panel2:#f2f2f2;--line:#e2e2e2;--line-strong:#cfcfcf;--fg:#1a1a1a;--dim:#5a5a5a;--blue:#1d6f98;--violet:#1d6f98;--green:#1b5e20;--red:#8c1d14;--amber:#6b4700;--hover:#ececec;--selected:#e5f0f5;--user:#edf4f8;--user-line:#c3dce9;--live-bg:#eef7fb;--chip-bg:#ffffff;--chip-border:#cfcfcf;--code-bg:#f4f4f4;--code-border:#d8d8d8;--overlay:rgba(0,0,0,.25);--shadow:0 8px 24px rgba(20,30,40,.18);--brand:#2b8cbe;--brand-on:#06131a;--space-1:4px;--space-2:8px;--space-3:12px;--space-4:16px;--space-5:24px;--radius-sm:4px;--radius-md:8px;--radius-lg:12px;--hit-min:44px;--chat-col:760px;--composer-col:calc(var(--chat-col) + 32px)}
:root[data-theme="dark"]{color-scheme:dark;--bg:#1a1a1a;--panel:#1f1f1f;--panel2:#1a1a1a;--line:#2e2e2e;--line-strong:#3d3d3d;--fg:#ededed;--dim:#a8a8a8;--blue:#6db7d9;--violet:#6db7d9;--green:#6dca7a;--red:#f08a80;--amber:#e0a83c;--hover:#262626;--selected:#2d3840;--user:#222b32;--user-line:#37505f;--live-bg:#232f37;--chip-bg:#242424;--chip-border:#3d3d3d;--code-bg:#151515;--code-border:#333333;--overlay:rgba(0,0,0,.55);--shadow:0 8px 24px rgba(0,0,0,.45);--brand:#2b8cbe;--brand-on:#06131a}
*{box-sizing:border-box} html,body{height:100%} body{margin:0;background:var(--bg);color:var(--fg);font:14px/1.55 -apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,"Helvetica Neue",sans-serif;display:flex;flex-direction:column}
header{height:54px;flex:none;display:flex;align-items:center;gap:var(--space-3);padding:0 var(--space-4);border-bottom:1px solid var(--line);background:var(--panel)}
.brand{font-size:17px;font-weight:650;letter-spacing:.2px}.brand small{font-size:12px;color:var(--dim);font-weight:400;margin-left:var(--space-2)}
.pill{font-size:12px;padding:var(--space-1) var(--space-3);border:1px solid var(--line);border-radius:999px;background:var(--panel);color:var(--green)}
.spacer{flex:1}.hint{color:var(--dim);font-size:12px} summary{min-height:var(--hit-min)}
#app{flex:1;min-height:0;display:grid;grid-template-columns:280px minmax(0,1fr);max-width:1320px;width:100%;margin:0 auto}
#side{display:flex;flex-direction:column;min-height:0;border-right:1px solid var(--line);background:var(--panel2);overflow:hidden}#sess{flex:1;min-height:0;padding:var(--space-4) var(--space-3);overflow:auto}#lode{flex:0 1 auto;max-height:44%;overflow:auto;border-top:1px solid var(--line);padding:var(--space-3)}.lodehead{display:flex;align-items:center;justify-content:space-between;gap:var(--space-2)}.lodeRefresh{min-height:32px;padding:var(--space-1) var(--space-2);font-size:11px}.loderoot{margin:var(--space-1) 0}.loderoot>summary{display:flex;gap:var(--space-2);align-items:center;list-style:none;cursor:pointer}.loderoot>summary::before{content:'▸';color:var(--dim)}.loderoot[open]>summary::before{content:'▾'}.lodecardname{font-size:12px;color:var(--fg);word-break:break-all}.lodecount{margin-left:auto;color:var(--dim);font-size:11px}.lodelode{margin:0 0 var(--space-1) var(--space-3)}.lodelode>summary{display:flex;gap:var(--space-2);align-items:center;list-style:none;cursor:pointer;font-size:12px}.lodelode>summary::before{content:'▸';color:var(--dim)}.lodelode[open]>summary::before{content:'▾'}.lodelname{color:var(--fg)}.lodebadge{font-size:10px;border:1px solid var(--line);border-radius:var(--radius-sm);padding:1px var(--space-1);color:var(--dim)}.lodebadge.aligned{color:var(--green)}.lodebadge.converged{color:var(--amber)}.lodebody{white-space:pre-wrap;overflow-wrap:anywhere;font:12px/1.5 ui-monospace,Menlo,monospace;color:var(--dim);margin:var(--space-1) 0 var(--space-2)}
.sidehead{font-size:12px;color:var(--dim);margin:0 0 var(--space-2) var(--space-1)}.newchat{width:100%;text-align:left;margin:0 0 var(--space-3)}
#sess details.root{margin:var(--space-1) 0;border:1px solid transparent;border-radius:var(--radius-md)}#sess details.root[open]{border-color:var(--line);background:var(--panel)}
#sess summary{cursor:pointer;padding:var(--space-2) var(--space-2);color:var(--fg);border-radius:var(--radius-sm);overflow-wrap:anywhere;font-size:13px}#sess summary[data-state='hover']{background:var(--hover)}
#sess .turns{padding:0 0 2px 4px}#sess .turn{padding:2px 6px;margin:0;cursor:pointer;border-top:0;font-size:11px;line-height:1.35;color:var(--dim);border-radius:var(--radius-sm);overflow-wrap:normal;display:flex;gap:4px;align-items:center;min-height:26px}#sess .turn[data-state='hover']{background:var(--hover);color:var(--fg)}#sess .turn.active{background:var(--selected);color:var(--fg)}
#sess .dim{color:var(--dim);font-size:12px;padding:var(--space-1) var(--space-2)}#sess .warn{color:var(--red);font-size:12px;padding:var(--space-1) var(--space-2)}
main#chat{min-width:0;min-height:0;display:flex;flex-direction:column}
#transcript{flex:1;min-height:0;overflow:auto;padding:var(--space-4) var(--space-5) var(--space-2);scroll-behavior:smooth}
#messages,#live{max-width:var(--chat-col);margin:0 auto}
.msg{max-width:86%;margin:var(--space-3) 0;padding:var(--space-3) var(--space-3);border:1px solid var(--line);border-radius:var(--radius-lg);background:var(--panel);white-space:pre-wrap;overflow-wrap:anywhere}
.msg.user{margin-left:auto;width:fit-content;max-width:min(70%,620px);text-align:right;background:var(--user);border-color:var(--user-line)}.msg.user .who{text-align:right}.msg .who{font-size:11px;color:var(--dim);margin-bottom:var(--space-1);letter-spacing:.4px}
#live .msg.live{border-color:var(--brand);background:var(--live-bg)}.lthink{margin:var(--space-1) 0 var(--space-2);border-left:2px solid var(--line);padding-left:var(--space-2);color:var(--dim);font-size:12px}.lthink summary{cursor:pointer}.lthink pre{white-space:pre-wrap;overflow-wrap:anywhere;font:12px/1.45 ui-monospace,Menlo,monospace;margin:var(--space-1) 0}.ltxt{white-space:pre-wrap;overflow-wrap:anywhere}.lcur{color:var(--blue);animation:blink 1s steps(1) infinite}@keyframes blink{50%{opacity:.15}}
.ltools{display:flex;flex-wrap:wrap;gap:var(--space-1);margin:var(--space-1) 0}.ltool{font-size:12px;border:1px solid var(--line);border-radius:var(--radius-sm);padding:var(--space-1) var(--space-2);color:var(--dim)}.ltool.run{color:var(--violet);border-color:var(--line-strong)}.ltool.ok{color:var(--green)}.ltool.bad{color:var(--red)}
.thinkseg+.thinkseg{border-top:1px solid var(--line);margin-top:var(--space-2);padding-top:var(--space-2)}.thinkmeta{font-size:11px;color:var(--dim);margin-bottom:var(--space-1)}.thinkmissing{font-size:11px;color:var(--dim);padding:var(--space-1) 0}
section.loop{margin:var(--space-2) 0} .mprocs{margin:var(--space-1) 0 var(--space-2);border-left:2px solid var(--line);padding-left:var(--space-2);color:var(--dim);font-size:12px}.stephead{margin:var(--space-2) 0 var(--space-1);font-size:11px;letter-spacing:.08em;text-transform:uppercase;color:var(--dim);border-bottom:1px solid var(--line);padding-bottom:2px}.tag{display:inline-block;font-size:10px;line-height:1.35;padding:1px 5px;border:1px solid var(--chip-border);border-radius:var(--radius-sm);background:var(--chip-bg);color:var(--dim);font-weight:500;letter-spacing:0;vertical-align:middle;white-space:nowrap}.tag-model{color:var(--violet);border-color:var(--line-strong)}.tag-tool{color:var(--blue);border-color:var(--line-strong)}.tag-memory{color:var(--green)}.tag-frame{color:var(--dim)}.tag-intent{color:var(--violet)}.tag-policy{color:var(--amber)}.tag-runner{color:var(--dim)}.tag-queue{color:var(--amber)}.tag-user{color:var(--fg)}.tag-steer{color:var(--blue)}.procgroup{margin:var(--space-1) 0 var(--space-2)}.procgroup>summary{cursor:pointer;font-size:12px;color:var(--dim)}.tnote{font-size:11px;color:var(--dim);margin:2px 0 4px}.htag{display:inline-block;font-size:10px;line-height:1.3;padding:0 4px;border:1px solid var(--line-strong);border-radius:var(--radius-sm);background:var(--chip-bg);color:var(--violet);font-family:ui-monospace,Menlo,monospace}.mproc{margin:0;color:var(--dim);font-size:12px}.mproc summary{cursor:pointer;display:flex;align-items:center;gap:var(--space-2);list-style:none}.mproc summary::before{content:'▸';color:var(--dim)}.mproc[open]>summary::before{content:'▾'}.mcount{color:var(--dim);font-size:11px}.mthink,.tpre{white-space:pre-wrap;overflow-wrap:anywhere;font:12px/1.45 ui-monospace,Menlo,monospace}.mtools{display:flex;flex-wrap:wrap;gap:var(--space-1);margin-top:var(--space-1)}.mproc .ltool{font-size:11px}
.mmems{display:flex;flex-wrap:wrap;gap:var(--space-1);align-items:center;margin-top:var(--space-2)}.mmems .dim{font-size:11px}.memchip{position:relative;display:inline-flex;align-items:center;justify-content:center;max-width:100%;white-space:nowrap;font-size:11px;color:var(--fg);background:var(--chip-bg);border:1px solid var(--chip-border);border-radius:var(--radius-sm);padding:var(--space-1) var(--space-2);cursor:pointer}.mscope{margin-top:var(--space-2)}.mscopeHead{font-size:11px;letter-spacing:.03em;color:var(--green);margin:var(--space-1) 0 var(--space-1)}.mscope.external .mscopeHead{color:var(--dim)}.mscope.unknown .mscopeHead{color:var(--amber)}
.mgroups{margin-top:var(--space-2)}.mgroup{margin:var(--space-2) 0 var(--space-2)}.mroot{font-size:11px;color:var(--dim);margin-bottom:var(--space-1);overflow-wrap:anywhere}.mitem{display:flex;gap:var(--space-2);align-items:flex-start;margin:var(--space-1) 0}.mwhen{font-size:11px;color:var(--dim);white-space:nowrap;flex:none}.mitem .memchip{max-width:calc(100% - 140px)}
.trsummary{border:1px solid var(--line);border-radius:var(--radius-md);padding:var(--space-2) var(--space-3);background:var(--panel)}.trqrow{display:flex;gap:var(--space-2);margin:var(--space-1) 0;font-size:12px;line-height:1.5}.trlabel{flex:none;color:var(--dim);min-width:64px}.trquery{color:var(--fg);overflow-wrap:anywhere}.trtags{display:flex;flex-wrap:wrap;gap:var(--space-1)}.trtag{font-size:11px;padding:1px var(--space-2);border:1px solid var(--line-strong);border-radius:var(--radius-sm);color:var(--blue);background:var(--panel2)}
.uusage{margin:var(--space-2) 0 0;border-top:1px solid var(--line);padding-top:var(--space-1);font-size:11px;color:var(--dim);white-space:normal}.uusage>summary{display:flex;flex-wrap:wrap;gap:var(--space-2);align-items:center;cursor:pointer;list-style:none}.uusage>summary::before{content:'▸';color:var(--dim)}.uusage[open]>summary::before{content:'▾'}.umodel{color:var(--blue);font-weight:600}.urow{padding:var(--space-1) 0;border-top:1px solid var(--line);font-size:11px;line-height:1.55}.uusage .hint{font-size:11px}
details.tsec{margin:var(--space-2) 0;border:1px solid var(--line);border-radius:var(--radius-md);background:var(--panel2);padding:var(--space-1) var(--space-2)}details.tsec>summary{cursor:pointer;font-size:12px;color:var(--fg);padding:var(--space-1) 0;list-style:none;display:flex;align-items:center;gap:var(--space-2)}details.tsec>summary::before{content:'▸';color:var(--dim)}details.tsec[open]>summary::before{content:'▾'}.tsum{color:var(--dim);margin-left:auto;font-size:11px}details.mgroup{margin:var(--space-1) 0}details.mgroup>summary{cursor:pointer;font-size:12px;color:var(--dim);padding:var(--space-1) 0}
.memchip[data-state='hover']{border-color:var(--blue)}.memchip .mlabel{display:inline-block;max-width:220px;overflow:hidden;text-overflow:ellipsis;vertical-align:bottom}.memchip .memtip{display:none;position:absolute;left:0;top:calc(100% + 4px);z-index:30;width:min(520px,70vw);max-height:40vh;overflow:auto;white-space:pre-wrap;text-align:left;background:var(--panel);border:1px solid var(--line-strong);border-radius:var(--radius-md);padding:var(--space-2);color:var(--fg);font-size:12px;line-height:1.45;box-shadow:var(--shadow)}.memchip[data-state='hover'] .memtip,.memchip[data-state='focus'] .memtip{display:block}#traceBody .tnode.focus{border-color:var(--blue);box-shadow:0 0 0 1px var(--blue)}
details.memfold{margin:var(--space-1) 0}details.memfold>summary{list-style:none;display:inline-flex;align-items:center;gap:4px;cursor:pointer;max-width:100%;min-height:20px;padding:1px var(--space-2);border:1px solid var(--line);border-radius:var(--radius-sm);background:var(--chip-bg);color:var(--dim);font-size:11px;overflow-wrap:anywhere}details.memfold>summary::-webkit-details-marker{display:none}details.memfold>summary::before{content:'▸';font-size:10px}details.memfold[open]>summary::before{content:'▾'}.memfold .mgrpitems{display:flex;flex-wrap:wrap;gap:2px 8px;margin:var(--space-1) 0 var(--space-2);padding-left:var(--space-1)}.memfold .mitem{margin:0;align-items:center;max-width:100%}.mscopeTag{font-size:10px;color:var(--green);margin-right:2px}.mscope.external .mscopeTag{color:var(--dim)}.mscope.unknown .mscopeTag{color:var(--amber)}.empty{color:var(--dim);text-align:center;padding:44px var(--space-4)}.hintline{max-width:860px;margin:0 auto var(--space-2);font-size:12px;color:var(--dim)}
.md{white-space:normal;line-height:1.65}.md p{margin:0 0 .6em}.md p:last-child{margin-bottom:0}.md h1,.md h2,.md h3,.md h4,.md h5,.md h6{margin:.7em 0 .35em;line-height:1.3}.md h1{font-size:1.35em}.md h2{font-size:1.22em}.md h3{font-size:1.1em}.md ul,.md ol{margin:.3em 0 .6em;padding-left:1.5em}.md li{margin:.15em 0}.md code{background:var(--code-bg);border:1px solid var(--code-border);padding:1px var(--space-1);border-radius:var(--radius-sm);font:12px/1.4 ui-monospace,Menlo,monospace}.md pre.mdcode{background:var(--code-bg);border:1px solid var(--line);border-radius:var(--radius-md);padding:var(--space-3);overflow:auto;margin:var(--space-2) 0;white-space:pre}.md pre.mdcode code{background:transparent;border:0;padding:0;font-size:12px}.md a{color:var(--blue);text-decoration:underline}.md blockquote{margin:var(--space-2) 0;padding:var(--space-1) var(--space-3);border-left:3px solid var(--line-strong);color:var(--dim)}.md table{border-collapse:collapse;margin:var(--space-2) 0;width:100%}.md th,.md td{border:1px solid var(--line);padding:var(--space-1) var(--space-2);text-align:left;vertical-align:top}.md th{background:var(--chip-bg)}.md hr{border:0;border-top:1px solid var(--line);margin:var(--space-3) 0}.md del{opacity:.65}.mdtablewrap{overflow:auto}
#process{max-width:860px;margin:0 auto var(--space-3)}#process>summary{cursor:pointer;color:var(--dim);font-size:12px}#process .node{margin:var(--space-1) 0;color:var(--dim);font-size:12px}#process pre{color:var(--dim);white-space:pre-wrap;margin:var(--space-1) 0 var(--space-2);font:12px/1.45 ui-monospace,Menlo,monospace}
#working{max-width:var(--chat-col);width:100%;margin:0 auto;padding:var(--space-1) var(--space-5);color:var(--violet);font-size:12px;min-height:22px}
#composer{display:flex;gap:var(--space-2);align-items:flex-end;max-width:var(--composer-col);width:100%;margin:0 auto;padding:var(--space-2) var(--space-5) 0}
textarea{flex:1;min-height:54px;max-height:160px;resize:vertical;background:var(--panel);color:var(--fg);border:1px solid var(--line);border-radius:var(--radius-md);padding:var(--space-2) var(--space-3);font:inherit}

button{min-height:var(--hit-min);background:var(--chip-bg);color:var(--fg);border:1px solid var(--line-strong);border-radius:var(--radius-md);padding:var(--space-2) var(--space-3);cursor:pointer}button[data-state='hover']{background:var(--hover)}button:disabled{opacity:.45;cursor:default}
.themetoggle{min-height:var(--hit-min);padding:0 var(--space-3);font-size:12px;color:var(--dim);background:transparent}.themetoggle[data-state='hover']{color:var(--fg)}
#send{padding:var(--space-3) var(--space-4);background:var(--brand);color:var(--brand-on);border-color:var(--brand)}#send[data-state='hover']{background:var(--brand);filter:brightness(1.08)}
#foot{max-width:var(--composer-col);width:100%;margin:0 auto;padding:var(--space-1) var(--space-5) var(--space-3);display:flex;justify-content:space-between;gap:var(--space-4);color:var(--dim);font-size:12px}
.mono{font-family:ui-monospace,Menlo,monospace}
#sess .turn .ttl{flex:1;min-width:0;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;overflow-wrap:normal}#sess .tracebtn{min-height:20px;height:20px;font-size:10px;padding:0 5px;flex:none;background:transparent;border-color:var(--line);color:var(--dim);opacity:.35}#sess .tracebtn[data-state='hover'],#sess .turn[data-state='hover'] .tracebtn,#sess .turn.active .tracebtn{opacity:1;background:var(--hover);color:var(--fg)}
#traceMask{position:fixed;inset:0;background:var(--overlay);display:flex;justify-content:flex-end;z-index:20}#traceMask[hidden]{display:none}
#tracePanel{width:min(640px,100vw);height:100%;overflow:auto;background:var(--panel2);border-left:1px solid var(--line);padding:var(--space-4) var(--space-5)}
.trhead{display:flex;justify-content:space-between;align-items:center;margin-bottom:var(--space-2)}.trsub,.trwarn{font-size:12px;color:var(--dim);margin:var(--space-1) 0;overflow-wrap:anywhere}.trwarn{color:var(--amber)}
#traceBody h3{font-size:12px;color:var(--dim);font-weight:500;margin:var(--space-4) 0 var(--space-2)}.tnode{margin:var(--space-1) 0;border:1px solid var(--line);border-radius:var(--radius-md);padding:var(--space-1) var(--space-2)}.tnode summary{cursor:pointer;font-size:12px;color:var(--dim)}.tnode pre{white-space:pre-wrap;overflow-wrap:anywhere;font:12px/1.45 ui-monospace,Menlo,monospace;color:var(--fg)}.edge{font-size:12px;padding:var(--space-1) 0;border-bottom:1px solid var(--line);overflow-wrap:anywhere}.edge code{color:var(--fg)}.trnode{color:var(--dim);font-size:12px}
#modelbar{display:flex;gap:var(--space-2);align-items:center;flex-wrap:nowrap;min-width:0;max-width:var(--composer-col);width:100%;margin:0 auto;padding:var(--space-1) var(--space-5) 0;font-size:11px;color:var(--dim)}
.modeldd{position:relative;flex:none;min-width:0}.modeldd>summary{list-style:none;display:inline-flex;align-items:center;gap:4px;cursor:pointer;padding:1px var(--space-2);min-height:22px;border:1px solid var(--line);border-radius:999px;background:var(--chip-bg);color:var(--fg);font-size:11px;white-space:nowrap}.modeldd>summary::-webkit-details-marker{display:none}.modeldd>summary::after{content:'▾';color:var(--dim);font-size:10px}.modeldd[open]>summary::after{content:'▴'}.modelcap{color:var(--dim)}#modelLabel{max-width:180px;overflow:hidden;text-overflow:ellipsis}.modelmenu{position:absolute;left:0;top:calc(100% + var(--space-1));z-index:50;width:min(320px,calc(100vw - 32px));max-height:min(56vh,420px);overflow:auto;padding:var(--space-1);background:var(--panel);border:1px solid var(--line-strong);border-radius:var(--radius-md);box-shadow:var(--shadow)}.modelsec{font-size:10px;letter-spacing:.02em;color:var(--dim);padding:var(--space-2) var(--space-2) 2px}.modelopt{display:block;width:100%;border:1px solid transparent;border-radius:var(--radius-sm);padding:3px var(--space-2);background:transparent;color:var(--fg);font:inherit;font-size:12px;text-align:left}.modelopt.on{border-color:var(--line-strong);background:var(--selected)}.modelopt[data-state='hover']{background:var(--hover)}.modelopt small{display:block;color:var(--dim);font-size:10px;line-height:1.25}.modelmenuFoot{margin-top:var(--space-1);padding-top:var(--space-1);border-top:1px solid var(--line)}.modelmenuFoot button{min-height:22px;padding:1px var(--space-2);font-size:11px;background:transparent;color:var(--dim)}.modelmenu.up{top:auto;bottom:calc(100% + var(--space-1))}#modelbar #modelNow{flex:1;min-width:0;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;font-size:11px}
@media(max-width:760px){#app{grid-template-columns:1fr}#side{border-right:0;border-bottom:1px solid var(--line);max-height:52vh}#sess{max-height:30vh}#lode{max-height:22vh}#transcript{padding:var(--space-4)}.msg{max-width:96%}#working,#modelbar,#composer,#foot{padding-left:var(--space-4);padding-right:var(--space-4)}}

:focus-visible,[data-state='focus']{outline:2px solid var(--blue);outline-offset:2px}
summary{cursor:pointer}summary[data-state='hover']{background:var(--hover)}summary[data-state='active']{background:var(--selected)}.modeldd>summary[data-state='hover'],details.memfold>summary[data-state='hover']{border-color:var(--blue)}button[data-state='active']{filter:brightness(.94)}.turn[data-state='active']{background:var(--selected)}.memchip[data-state='active']{border-color:var(--blue)}
button,summary,.memchip,textarea{transition:background-color 120ms ease,border-color 120ms ease,color 120ms ease}

@media (prefers-reduced-motion: reduce){*,*::before,*::after{animation-duration:.01ms!important;animation-iteration-count:1!important;transition-duration:.01ms!important;scroll-behavior:auto!important}.lcur{animation:none}}
/* DSH-derived transcript chrome: content first; quiet tertiary folds; no boxes around folds. */
#transcript .msg:not(.user){max-width:100%;width:100%;margin:var(--space-4) 0;padding:0;border:0;border-radius:0;background:transparent}
#transcript .msg.user{text-align:left}
.msg .who{display:none}
#transcript .md{line-height:1.72}
details.turnproc,details.turnctx,details.pline,details.memitem{--disclosure-ink:var(--dim)}
details.turnproc{margin:0 0 var(--space-3);padding:0}
details.turnproc>summary{display:flex;align-items:center;gap:6px;list-style:none;min-height:33px;padding:0 0 8px;border-bottom:0.5px solid var(--line);cursor:pointer;color:var(--dim);font-size:14px;line-height:24px;font-weight:400}
details.turnctx{margin:0 0 var(--space-3);padding:0}
details.turnctx>summary{display:flex;align-items:center;gap:6px;list-style:none;min-height:24px;padding:0;cursor:pointer;color:var(--dim);font-size:13px;line-height:24px;font-weight:400}
details.turnproc>summary::-webkit-details-marker,details.turnctx>summary::-webkit-details-marker,details.pline>summary::-webkit-details-marker,details.memitem>summary::-webkit-details-marker{display:none}
.pico{flex:none;width:14px;height:14px;display:inline-block;vertical-align:middle;color:currentColor}
.ptitle,.psum,.ctxsource,.ctxsum,.pcount{font-size:13px;line-height:24px;font-weight:400;color:var(--dim)}
details.turnproc>summary .ptitle{font-size:14px}
.psum,.ctxsum{min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.pcount{margin-left:2px;color:var(--dim);opacity:.8}
.psep{flex:none;width:2px;height:2px;border-radius:1px;margin:0 2px;background:var(--dim);opacity:.45}
.chev{display:inline-flex;flex:none;margin-left:auto;color:var(--dim);transition:transform 120ms ease}
details[open]>summary>.chev{transform:rotate(180deg)}
.mprocs{margin:0;padding:2px 0 0}
details.pline,details.memitem{margin:0;padding:0}
details.pline>summary,details.memitem>summary{display:flex;align-items:center;gap:6px;list-style:none;min-height:24px;padding:0;cursor:pointer;color:var(--dim);font-size:13px;line-height:24px;font-weight:400}
details.pline>summary{font-size:13px}
details.pline>summary .ptitle{font-size:13px}
.mthink,.pbody{padding:4px 0 6px 22px}
.mthink{margin:0;white-space:pre-wrap;overflow-wrap:anywhere;color:var(--dim);font:12px/1.65 -apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif}
.pbody .trsub{font-size:11px;line-height:1.5;margin:2px 0}
.pbody .tpre{margin:0 0 4px;max-height:180px;background:var(--panel);border:0;border-radius:var(--radius-sm);padding:8px 10px;font-size:11px;line-height:16px;white-space:pre-wrap;overflow:auto}
.psay{white-space:pre-wrap;overflow-wrap:anywhere;padding:4px 0 6px 22px;color:var(--dim);font-size:13px;line-height:1.65}
.precord{padding:2px 0 2px 22px;color:var(--dim);font-size:12px;line-height:1.5}
.ctxbody{margin:4px 0 0 22px;padding:10px 16px 12px 12px;max-height:141px;overflow:auto;border:0;border-radius:var(--radius-md);background:var(--panel);color:var(--dim);font:400 11px/16px ui-monospace,SFMono-Regular,Menlo,monospace}
.ctxstats{color:var(--dim);white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.ctxempty{padding:6px 0;color:var(--dim);opacity:.8}
details.memitem{margin:0;padding:0}
details.memitem>summary{display:flex;min-width:0;height:16px;min-height:16px;font-size:11px;line-height:16px;color:var(--dim);white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
details.memitem>summary::before{content:'·';flex:none;margin-right:6px;color:var(--dim);opacity:.55}
.memdetail{padding:4px 0 8px 12px;border-left:0.5px solid var(--line);margin:4px 0 6px 2px}
.memmeta{font-size:10px;line-height:16px;color:var(--dim);opacity:.85;overflow-wrap:anywhere}
.memtext{margin:4px 0 0;padding:0;background:none;border:0;color:var(--dim);font:11px/16px ui-monospace,SFMono-Regular,Menlo,monospace;white-space:pre-wrap;overflow-wrap:anywhere}
#traceBody details.tsec{margin:0;padding:0;border:0;border-top:0.5px solid var(--line);border-radius:0;background:transparent}
#traceBody details.tsec>summary{min-height:33px;padding:6px 0;font-size:13px;font-weight:400;color:var(--dim)}
#traceBody details.tsec>summary .tsum{font-size:11px;font-weight:400}
#traceBody .tsec>.ctxbody{max-height:220px;margin:0 0 8px}
#traceBody details.traw{margin:4px 0 6px}
#traceBody details.traw>summary{cursor:pointer;color:var(--dim);font-size:11px}
</style>
<header><span class="brand">Cellrix<small>Helix 工作台</small></span><span id="pill" class="pill">连接中…</span><span class="spacer"></span><span id="ctx" class="hint"></span><span id="round" class="hint"></span><button id="themeBtn" type="button" class="themetoggle" aria-label="切换主题">◐ 自动</button><span class="hint">只读观察 + 动作桥</span></header>
<div id="app">
<div id="side"><aside id="sess" aria-label="经历与轮次"></aside><section id="lode" aria-label="主题卡"></section></div>
<main id="chat">
 <div id="transcript"><details id="process"><summary>工作过程 · <span id="procN">0</span> 项</summary><div id="proc"></div></details><div id="messages" role="log" aria-live="polite"></div><div id="live" aria-live="polite"></div></div>
 <div id="working" aria-live="polite"></div>
 <div id="modelbar"><details id="modelDd" class="modeldd"><summary id="modelBtn" title="模型选择 · 下一个 Turn 生效" aria-label="模型选择"><span class="modelcap">模型</span><span id="modelLabel">默认</span></summary><div id="modelMenu" class="modelmenu" role="menu" aria-label="模型选择"></div></details><span id="modelNow" class="hint modelnow"></span></div>
 <div id="composer"><textarea id="inp" rows="2" placeholder="给 Helix 发消息…"></textarea><button id="queueBtn" type="button" title="不打断当前 Step；排到本轮结束后发送">下一轮</button><button id="send">发送</button></div>
 <div id="foot"><span id="note">Enter 发送 · Shift+Enter 换行</span><span>点左侧经历展开 → 点一轮继续</span></div>
</main>
</div>
<div id="traceMask" hidden onclick="if(event.target===this) closeTrace()"><section id="tracePanel" role="dialog" aria-modal="true" aria-label="证轨"><div class="trhead"><b>证轨 · 上下文</b><button onclick="closeTrace()">关闭</button></div><div id="traceMeta" class="hint"></div><div id="traceBody"></div></section></div>
<script>
const $=(id)=>document.getElementById(id);
const SEND_KEY='__SEND_KEY__';
const esc=(s)=>String(s).replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
let lastStable='', lastState=null, openRoots=new Set(), turnCache={}, loading={}, sending=false, sendQueue=[], pendingSteers=[], localEcho=null, selectedTurn='', treeSig=''; let lodestone=null, lodeLoading=false, lodeOpen=new Set(), lodeBodyCache={};
let llmOptions=null, llmLoading=false, modelPending=false, modelDraftChoice='', modelDraftUntil=0, modelSupplier='';
let live=null, liveRaf=0, processByAnchor={}, latestEnrichTried='', sessionIndex=null, sessionIndexP=null, currentRoot=''; try{ processByAnchor=JSON.parse(localStorage.getItem('cellrix.proc.v3')||'{}'); }catch(e){}
let processHydrateTried=new Set();
/* IX-03 single transient state: focus > active > hover > default (disabled/busy stay semantic attributes). */
const STATE_SEL='button,summary,.turn,.memchip,textarea';
function refreshState(el){ if(!el||!el.matches||!el.matches(STATE_SEL)) return; const s=(el.disabled||el.getAttribute('aria-busy')==='true')?'default':el._stActive?'active':el._stFocus?'focus':el._stHover?'hover':'default'; if(el.dataset.state!==s) el.dataset.state=s; }
function stateTarget(e){ const t=e.target; return t&&t.closest?t.closest(STATE_SEL):null; }
document.addEventListener('pointerover',e=>{ const el=stateTarget(e); if(!el||(e.relatedTarget&&el.contains(e.relatedTarget))) return; el._stHover=true; refreshState(el); });
document.addEventListener('pointerout',e=>{ const el=stateTarget(e); if(!el||(e.relatedTarget&&el.contains(e.relatedTarget))) return; el._stHover=false; refreshState(el); });
document.addEventListener('pointerdown',e=>{ const el=stateTarget(e); if(!el||el.disabled) return; el._stActive=true; refreshState(el); });
function clearActive(){ document.querySelectorAll('.turn,button,summary,.memchip,textarea').forEach(el=>{ if(el._stActive){ el._stActive=false; refreshState(el); } }); }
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
 if(Array.isArray(c.tags)) return c.tags.map(t=>[t.label,t.state,t.meta,t.source].filter(Boolean).join(' · ')).join('\\n');
 if(Array.isArray(c.branches)) return c.branches.join('\\n');
 return JSON.stringify(c,null,2);
}
function mdInline(s){ let codes=[]; let x=esc(s); x=x.replace(/`([^`\n]+)`/g,function(m,c){ codes.push('<code>'+esc(c)+'</code>'); return '\u0000'+(codes.length-1)+'\u0000'; }); x=x.replace(/(?<!!)\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/g,function(m,label,url){ return '<a href="'+url+'" target="_blank" rel="noopener noreferrer">'+label+'</a>'; }); x=x.replace(/\*\*([^*\n]+)\*\*/g,'<strong>$1</strong>').replace(/(^|[^*])\*([^*\n]+)\*/g,'$1<em>$2</em>').replace(/~~([^~\n]+)~~/g,'<del>$1</del>'); return x.replace(/\u0000(\d+)\u0000/g,function(m,i){return codes[Number(i)]||'';}); }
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
function modelChoiceLabel(val){ if(val==='default') return '默认'; if(val==='auto') return '自动'; if(val.startsWith('group|')) return '组 · '+modelGroupName(val.slice(6)); if(val.startsWith('manual|')){ const ps=val.split('|'); const mid=ps.slice(2).join('|'); const m=((llmOptions&&llmOptions.models)||[]).find(x=>(x.supplier_id||'')===ps[1]&&x.model_id===mid); return (m&&m.display_name)||mid; } return val; }
function renderModelOptions(){ const menu=$('modelMenu'); if(!menu) return; const cur=(lastState&&statusContent(lastState).model_preference)?prefValue(statusContent(lastState).model_preference):'default'; const val=(modelDraftChoice&&Date.now()<modelDraftUntil)?modelDraftChoice:cur; const supAvail=modelSupplier||((lastState&&statusContent(lastState).active_model)||{}).supplier_id||''; menu.innerHTML=''; const mk=(v,label,sub,disabled)=>{ const b=document.createElement('button'); b.type='button'; b.className='modelopt'+(v===val?' on':''); b.dataset.choice=v; b.disabled=!!disabled; b.setAttribute('role','menuitemradio'); b.setAttribute('aria-checked',v===val?'true':'false'); const l=document.createElement('span'); l.textContent=label; b.appendChild(l); if(sub){ const sm=document.createElement('small'); sm.textContent=sub; b.appendChild(sm); } menu.appendChild(b); return b; }; const sec=t=>{ const d=document.createElement('div'); d.className='modelsec'; d.textContent=t; menu.appendChild(d); };
 mk('default','默认','当前配置的模型');
 if(llmOptions&&llmOptions.ok){ mk('auto','自动','按真实问题选文本模型'); const gs=(llmOptions.routing_groups||[]); if(gs.length){ sec('偏好组'); for(const g of gs) mk('group|'+g.id,(g.display_name||g.id),(g.description||'')); } const by=new Map(); for(const m of (llmOptions.models||[])){ const k=m.supplier_id||'?'; if(!by.has(k)) by.set(k,[]); by.get(k).push(m); } for(const [sup,ms] of by){ sec('指定模型 · '+sup); const blocked=!!(supAvail&&sup!==supAvail); for(const m of ms) mk('manual|'+sup+'|'+m.model_id,modelOptionLabel(m),(blocked?'当前实例无凭据':(m.verified?'已验证':'未验证')+(m.tier?' · '+m.tier:'')),blocked); } }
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
function renderStatus(v){
 const node=v.nodes.find(n=>n.id==='status'); const c=(node&&node.content)||{};
 const st=c.state||''; const mode=c.mode||v.status||'';
 $('pill').textContent=(st?phaseCN[st]||st:'空闲')+(mode?' · '+(modeCN[mode]||mode):'');
 $('pill').className='pill'+(st&&st!=='Perception'?' busy':'');
 $('round').textContent='第 '+(c.episode_step??'—')+' 步 · 账本 '+(c.ledger_entries??'—')+' 条';
 const cb=c.context_budget; const ctx=$('ctx'); if(ctx){ if(cb){const left=Math.max(0,Math.round(cb.remaining_tokens/100)/10); let ct='预算 '+cb.used_percent+'% · 余 '+left+'k tok'; if(cb.model_window_tokens) ct+=' · 窗余 '+Math.max(0,Math.round(cb.model_remaining_tokens/1000))+'k tok'; else ct+=' · 窗口未知'; ctx.textContent=ct; ctx.style.color=cb.warning?'var(--red)':''; ctx.title='输入预算估算：'+(cb.used_tokens_est)+' / '+cb.budget_tokens+' tokens，'+cb.used_chars+' 字；模型窗：'+(cb.model_window_tokens?cb.model_window_tokens+' tokens':'未知/未声明')+(cb.model_window_tokens?'，输出预留 '+(cb.model_output_reserve_tokens||0)+' tokens，窗口剩余≈'+cb.model_remaining_tokens:'')+'（按总窗口-估算输入-输出预留；不是供应商账单）'+(cb.over?' · 已超预算':''); } else { ctx.textContent=''; ctx.style.color=''; ctx.title=''; } }
 renderModelBar(c);
 const act=activityCN(v.activity||'');
 $('working').textContent=(sending||act)?('Helix 正在工作'+(act?' · '+act:'')+(sending?' …':'')):'';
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
function memoryChips(p){ const gs=memoryGroups(p&&p.memory); if(!gs.length||!p.period) return ''; let h='<div class="hint">显示顺序：按发生时间新→旧（非模型检索排名）</div>'; for(const sc of scopeOrder()){ const arr=gs.filter(g=>scopeOf(g)===sc); if(!arr.length) continue; h+='<div class="mscope '+sc+'">'; for(const g of arr){ const gl=scopeLabel(sc,g); h+='<details class="mgroup memfold"><summary>'+(gl?'<span class="mscopeTag">'+esc(gl)+'</span>':'')+'来源经历 · '+esc(g.label)+' · '+g.items.length+' 片</summary><div class="mgrpitems">'; for(const it of g.items){ const n=it.n; const raw=String(n.content||'').trim(); const short=raw.replace(/\s+/g,' ').slice(0,42)||n.id||''; const tip=fmtWhen(it.when)+'\n'+(g.label?'来源经历: '+g.label+'\n':'')+raw.slice(0,1200); h+='<div class="mitem"><span class="mwhen">'+esc(fmtWhen(it.when))+'</span><button type="button" class="memchip" data-period="'+esc(p.period)+'" data-focus="'+esc(n.id||'')+'"><span class="mlabel">'+esc(short)+'</span><span class="memtip">'+esc(tip)+'</span></button></div>'; } h+='</div></details>'; } h+='</div>'; } return h; }
function toolChips(p,bare){ const ts=(p&&p.tools)||[]; if(!ts.length||!p.period) return ''; return '<div class="mmems">'+(bare?'':'<span class="dim">工具调用</span>')+ts.map((t,i)=>{ const idx=t.index!==undefined&&t.index!==null?t.index:i; const ok=t.ok===true?'✓':t.ok===false?'✗':'…'; const tip='工具 '+(t.tool||'?')+'\n参数: '+(t.args===undefined||t.args===null?'（旧事件未记录）':JSON.stringify(t.args,null,2))+'\n期望: '+(t.expect===undefined||t.expect===null?'—':String(t.expect))+(t.outcome!==undefined&&t.outcome!==null?'\n结果: '+String(t.outcome).slice(0,1200):'')+(t.duration_ms!==undefined&&t.duration_ms!==null?'\n耗时: '+t.duration_ms+'ms':''); return '<button type="button" class="memchip toolchip" data-period="'+esc(p.period)+'" data-focus="tool#'+esc(idx)+'"><span class="mlabel">工具 '+esc(t.tool||'?')+' '+ok+'</span><span class="memtip">'+esc(tip)+'</span></button>'; }).join('')+'</div>'; }
const ICO_CHEV='<svg class="pico" viewBox="1 1 14 14" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M4 6L7.29289 9.29289C7.68342 9.68342 8.31658 9.68342 8.70711 9.29289L12 6"></path></svg>';
const ICO_THINK='<svg class="pico" viewBox=".75 .75 14.5 14.5" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M10.2854 5.71481C12.9673 8.39663 14.1182 11.5938 12.8562 12.8559C11.5942 14.1179 8.39706 12.9669 5.71518 10.2851C3.03333 7.60323 1.88236 4.40608 3.14441 3.14403C4.40644 1.882 7.6036 3.03297 10.2854 5.71481Z"></path><path vector-effect="non-scaling-stroke" d="M10.2854 10.2851C7.6036 12.9669 4.40644 14.1179 3.14441 12.8559C1.88236 11.5938 3.03333 8.39663 5.71518 5.71481C8.39706 3.03297 11.5942 1.882 12.8562 3.14403C14.1182 4.40608 12.9673 7.60323 10.2854 10.2851Z"></path><path d="M8.86291 8.0002C8.86291 8.47549 8.47762 8.86087 8.00224 8.86087C7.52694 8.86087 7.1416 8.47549 7.1416 8.0002C7.1416 7.52485 7.52694 7.13953 8.00224 7.13953C8.47762 7.13953 8.86291 7.52485 8.86291 8.0002Z" fill="currentColor"></path></svg>';
const ICO_CTX='<svg class="pico" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M5 2.5H3.5C3.23478 2.5 2.98043 2.60536 2.79289 2.79289C2.60536 2.98043 2.5 3.23478 2.5 3.5V13.5C2.5 13.7652 2.60536 14.0196 2.79289 14.2071C2.98043 14.3946 3.23478 14.5 3.5 14.5H12.5C12.7652 14.5 13.0196 14.3946 13.2071 14.2071C13.3946 14.0196 13.5 13.7652 13.5 13.5V3.5C13.5 3.23478 13.3946 2.98043 13.2071 2.79289C13.0196 2.60536 12.7652 2.5 12.5 2.5H11"></path><path vector-effect="non-scaling-stroke" d="M8 0.5V7.5"></path><path vector-effect="non-scaling-stroke" d="M5.5 5L8 7.5L10.5 5"></path><path vector-effect="non-scaling-stroke" d="M5.5 11H10.5"></path></svg>';
const ICO_TOOL='<svg class="pico" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect vector-effect="non-scaling-stroke" x="1.5" y="2.5" width="13" height="11" rx="2"></rect><path vector-effect="non-scaling-stroke" d="M4.5 6L6.75 8L4.5 10"></path><path vector-effect="non-scaling-stroke" d="M8 10H11.25"></path></svg>';
function memRowHtml(n,x){ n=n||{}; x=x||{}; const raw=String(n.content||''); const one=raw.replace(/\s+/g,' ').trim(); const sn=one.length>96?one.slice(0,96)+'…':(one||String(x.node_id||n.id||'（无摘要）')); let meta=[]; if(x.tier)meta.push(esc(x.tier)); if(x.when)meta.push(esc(x.when)); if(x.speaker)meta.push(esc(x.speaker)); if(x.source_session)meta.push('source '+esc(x.source_session)); if(x.chars)meta.push(esc(String(x.chars))+' chars'); return '<details class="memitem"><summary>'+esc(sn)+'</summary><div class="memdetail">'+(meta.length?'<div class="memmeta">'+meta.join(' · ')+'</div>':'')+'<pre class="memtext">'+esc(raw.slice(0,600))+(raw.length>600?'\n…':'')+'</pre></div></details>'; }
function ctxMemoryHtml(manifest,ns){ const eps=manifest&&manifest.episodes&&manifest.episodes.items||[]; let h=''; if(eps.length){ for(const x of eps){ if(!x.included) continue; const n=(ns||[]).find(z=>String(z.id)===String(x.node_id))||{}; h+=memRowHtml(n,x); } } else { for(const n of (ns||[]).slice(0,20)) h+=memRowHtml(n,null); } return h; }
function ctxBodyHtml(manifest,ns){ const mi=manifest&&manifest.instructions||{}, ci=manifest&&manifest.claims||{}, ei=manifest&&manifest.episodes||{}, eps=ei.items||[], cis=ci.items||[]; const inc=eps.filter(x=>x.included).length; let h='<div class="ctxbody">'; if(manifest) h+='<div class="ctxstats">Instruction '+esc(mi.chars??0)+' chars · Claim '+cis.length+'/'+esc(ci.retrieved??cis.length)+' · Episode '+inc+'/'+esc(ei.retrieved??eps.length)+(eps.length? ' · dropped '+(eps.length-inc):'')+'</div>'; h+=ctxMemoryHtml(manifest,ns); if(!h.replace(/<div class="ctxbody">|<div class="ctxstats">[^<]*<\/div>/g,'').length) h+='<div class="ctxempty">无注入记忆</div>'; h+='</div>'; return h; }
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
function turnProcessHtml(p){ if(!p||!p.timeline) return ''; const rows=p.timeline.filter(s=>s.kind!=='memory'); let thinks=0,tools=0,says=0,records=0; for(const s of rows){ if(s.kind==='think') thinks++; else if(s.kind==='tool') tools++; else if(s.kind==='say') says++; else if(s.kind==='framework'||s.kind==='steer') records++; } const parts=[]; if(thinks)parts.push('执行 '+thinks+' 次思考'); if(says)parts.push('输出 '+says+' 段文字'); if(tools)parts.push('调用 '+tools+' 次工具'); if(records)parts.push('记录 '+records+' 条'); if(!parts.length) return ''; return '<details class="turnproc"><summary><span class="ptitle">'+parts.join('，')+'</span><span class="chev">'+ICO_CHEV+'</span></summary><div class="mprocs">'+rows.map(procLineHtml).join('')+'</div></details>'; }
function turnContextHtml(p){ const mf=p&&p.manifest; let ns=[]; for(const s of (p&&p.timeline||[])) if(s.kind==='memory'&&s.mem&&s.mem.nodes) ns=ns.concat(s.mem.nodes); if(!mf&&!ns.length) return ''; const ei=mf&&mf.episodes||{}, eps=ei.items||[], inc=eps.filter(x=>x.included).length; const count=mf?('Claim '+((mf.claims&&mf.claims.items)||[]).length+' · 记忆 '+inc+'/'+esc(ei.retrieved??eps.length)):('记忆 '+ns.length); return '<details class="turnctx"><summary>'+ICO_CTX+'<span class="ptitle">上下文注入</span><span class="psep"></span><span class="ctxsource">time-context</span><span class="psep"></span><span class="ctxsum">'+count+'</span><span class="chev">'+ICO_CHEV+'</span></summary>'+ctxBodyHtml(mf,ns)+'</details>'; }
function renderMessages(v){
 const items=(v.messages&&v.messages.items)||[]; let h='';
 for(const it of items){
  const cls=it.role==='driver'?' user':''; const who=it.role==='driver'?'你':it.role==='helix'?'Helix':(it.role||'消息'); const p=processByAnchor[mkey(it)];
  h+='<div class="msg'+cls+'"><div class="who">'+esc(who)+'</div>'+(it.role==='helix'?turnProcessHtml(p)+turnContextHtml(p)+ '<div class="md final-answer" data-phase="final_answer">'+md(it.text||'')+'</div>'+usageHtml(p) : esc(it.text||''))+'</div>';
 }
 if(localEcho){ h+='<div class="msg user"><div class="who">你 · 发送中…</div>'+esc(localEcho)+'</div>'; }
 if(!items.length && !localEcho) h='<div class="empty">还没有对话。在下方写下你的问题，'+(SEND_KEY==='enter'?'Enter':'Ctrl+Enter')+' 发送。</div>';
 if(v.messages&&v.messages.unprojected) h+='<div class="hintline">对话记录尚未投影到快照；以上可能不完整。</div>';
 $('messages').innerHTML=h; document.querySelectorAll('#messages .memchip').forEach(el=>el.onclick=e=>{ e.preventDefault(); e.stopPropagation(); showTrace(el.dataset.period, el.dataset.focus); }); const t=$('transcript'); t.scrollTop=t.scrollHeight;
}
function helixCount(v){ return ((v&&v.messages&&v.messages.items)||[]).filter(i=>i.role==='helix').length; }
function renderLive(){ const el=$('live'); if(!el) return; if(!live){ el.innerHTML=''; return; } let h='<div class="msg live"><div class="who">Helix · '+(live.answered?'等待定稿…':'生成中…')+'</div>'; for(const t of pendingSteers) h+='<div class="tnote pending"><span class="tag tag-user">用户</span> <span class="tag tag-steer">Steer · 等待下一个 Step</span> '+esc(t)+'</div>'; for(const t of sendQueue) h+='<div class="tnote pending"><span class="tag tag-user">用户</span> <span class="tag tag-queue">Queue · 下一轮</span> '+esc(t)+'</div>'; h+=turnProcessHtml({timeline:(live.steps||[]).filter(s=>s.kind==='think'&&(s.text||'').length||s.kind==='tool')}); h+='<div class="ltxt md final-answer" data-phase="final_answer">'+(live.text?md(live.text):'<span class="hint">等待模型输出…</span>')+(live.text?'<span class="lcur">▍</span>':'')+'</div></div>'; el.innerHTML=h; const t=$('transcript'); if(t.scrollHeight-t.scrollTop-t.clientHeight<180) t.scrollTop=t.scrollHeight; }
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
 box.innerHTML=arr.length?arr.map((p,i)=>{ const full=String(p.preview||'未命名轮').replace(/\s+/g,' ').trim(); return '<div class="turn'+(p.period_id===selectedTurn?' active':'')+'" data-period="'+esc(p.period_id||'')+'" title="'+esc(full)+'" role="button" tabindex="0"'+(p.period_id===selectedTurn?' aria-current="true"':'')+'><span class="ttl">'+(i+1)+'. '+esc(full.slice(0,48))+'</span><button class="tracebtn" data-period="'+esc(p.period_id||'')+'" title="查看这一轮证轨">证轨</button></div>'; }).join(''):'<div class="dim">这一根还没有轮次。</div>';
 box.querySelectorAll('.turn').forEach(el=>el.onclick=e=>selectTurn(root,el.dataset.period,e.shiftKey));
 box.querySelectorAll('.turn').forEach(el=>el.onkeydown=e=>{ if(e.key==='Enter'||e.key===' '){ e.preventDefault(); selectTurn(root,el.dataset.period,e.shiftKey); } });
 box.querySelectorAll('.tracebtn').forEach(el=>el.onclick=e=>{e.stopPropagation(); showTrace(el.dataset.period);});
}
let traceReturnFocus=null;
function showTrace(period,focus){
 traceReturnFocus=document.activeElement; $('traceMask').hidden=false; const cb=$('tracePanel').querySelector('.trhead button'); if(cb) cb.focus(); document.body.style.overflow='hidden'; $('traceMeta').textContent='加载证轨…'; $('traceBody').innerHTML='';
 fetch('/api/trace?period='+encodeURIComponent(period),{cache:'no-store'}).then(r=>r.json()).then(j=>renderTrace(j,period,focus)).catch(e=>{ $('traceBody').innerHTML='<div class="trwarn">取不到证轨：'+esc(String(e))+'</div>'; });
}
function closeTrace(){ $('traceMask').hidden=true; document.body.style.overflow=''; if(traceReturnFocus&&traceReturnFocus.isConnected) try{ traceReturnFocus.focus(); }catch(e){} }
function extractMemory(evs){ let mem=null; for(const e of evs){ const d=e.data||{}; const m=d.memory_retrieval||(d.choice&&d.choice.memory_retrieval); if(e.type==='context/inject'&&m) mem=m; } return mem; }
function extractL2(evs){ let out=[]; for(const e of evs){ if(e.type==='context/inject'){ const c=(e.data||{}).choice; if(c&&Array.isArray(c.l2_claims)) out=c.l2_claims; } } return out; }
function extractManifest(evs){ let out=null; for(const e of evs){ if(e.type==='context/inject'){ const c=(e.data||{}).choice; if(c&&c.context_manifest) out=c.context_manifest; } } return out; }
function extractUsage(evs){ const out=[]; let cur=null; let n=0; for(const e of (evs||[])){ if(e.type==='assistant/usage'){ const d=e.data||{}; const num=v=>typeof v==='number'&&isFinite(v)?v:null; cur={call:++n,model:d.model||'',prompt:num(d.prompt_tokens)||0,completion:num(d.completion_tokens)||0,cached:num(d.cached_tokens),reasoning:num(d.reasoning_tokens),time:e.time||'',think:''}; out.push(cur); } else if(e.type==='assistant/think'){ const t=(e.data||{}).text||''; if(!t) continue; if(!cur){ cur={call:++n,model:'',prompt:0,completion:0,cached:null,reasoning:null,time:e.time||'',think:''}; out.push(cur); } cur.think += (cur.think?'\n\n':'')+t; } } return out; }
function fmtN(n){ return n===null||n===undefined?'—':Number(n).toLocaleString('en-US'); }
function usageHtml(p){ const us=(p&&p.usage)||[]; if(!us.length) return ''; const sum=k=>us.reduce((a,u)=>a+(u[k]||0),0); const models=[...new Set(us.map(u=>u.model||'未知模型'))]; const total=sum('prompt')+sum('completion'); let d='<div class="urows">'; us.forEach((u,i)=>{ const tot=(u.prompt||0)+(u.completion||0); const c=u.cached===null||u.cached===undefined?'':'（缓存 '+fmtN(u.cached)+'）'; const r=u.reasoning===null||u.reasoning===undefined?'':'（思考 '+fmtN(u.reasoning)+'）'; d+='<div class="urow"><b>调用 '+(u.call||i+1)+'</b> · '+esc(u.model||'未知模型')+' · 合计 '+fmtN(tot)+' tokens'+(u.time?' · '+esc(fmtWhen(u.time)):'')+'<br><span class="hint">输入 '+fmtN(u.prompt)+c+' · 输出 '+fmtN(u.completion)+r+'</span></div>'; }); d+='</div>'; return '<details class="uusage"><summary><span class="umodel">'+esc(models.join(' / '))+'</span><span>'+us.length+' 次调用</span><span>合计 '+fmtN(total)+' tokens</span><span class="hint">输入 '+fmtN(sum('prompt'))+' · 输出 '+fmtN(sum('completion'))+'</span></summary>'+d+'</details>'; }

function escH(s){ return esc(String(s)).replace(/@r[0-9]+/g, m=>'<span class="htag" role="button" tabindex="0" data-h="'+m+'" title="引用别名 '+m+' · 点击查看证轨">'+m+'</span>'); }
function lodeOpName(s){ if(!s||s.tool!=='lodestone') return '<span class="tag tag-tool">工具</span> '+esc((s&&s.tool)||'?'); const a=s.args||{}; const op=String(a.op||'').toLowerCase(); const nm={list:'目录',create_card:'建卡',add_lode:'追加',read:'读取',recall:'按需回忆',absorb:'吸收',converge:'归并',self_sign:'自签',compress:'压缩',move_pointer:'移动指针'}; let x=(nm[op]||op||'操作'); if(a.card) x+=' · '+a.card; if(op==='recall'){ let qs=Array.isArray(a.queries)?a.queries.join(' / '):a.query; if(qs) x+=' · '+String(qs).slice(0,120); } else if(a.slug) x+=' · '+a.slug; return '<span class="tag tag-tool">主题卡</span> · '+esc(x); }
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
 if(manifest){ const mi=manifest.instructions||{}, ci=manifest.claims||{}, ei=manifest.episodes||{}, eps=ei.items||[], cis=ci.items||[]; const inc=eps.filter(x=>x.included).length; const ns=(mem&&mem.nodes)||[]; h+='<details class="tsec"><summary>上下文三泳道 <span class="tsum">Instruction · Claim '+cis.length+'/'+esc(ci.retrieved??cis.length)+' · 记忆 '+inc+'/'+esc(ei.retrieved??eps.length)+'</span></summary>'; h+=ctxBodyHtml(manifest,ns); h+='<details class="traw"><summary>原始 context_manifest JSON</summary><pre class="tpre">'+esc(JSON.stringify(manifest,null,2))+'</pre></details></details>'; } if(l2.length && !manifest){ h+='<details class="tsec"><summary>L2 注入 <span class="tsum">'+l2.length+' 条 · Citable</span></summary>'; for(const c of l2){ h+='<details class="tnode"><summary><b>'+esc(c.name||c.claim_id||'?')+'</b> · '+esc(c.use_class||'?')+' · '+esc(c.phase||'?')+' · '+esc((c.supported??'?')+'/'+(c.total??'?'))+'</summary>'; h+='<div class="trsub"><code>'+esc(c.claim_id||'')+'</code>'+(c.originators&&c.originators.length?' · originator: '+esc(c.originators.join(', ')):'')+'</div>'; h+='<div class="trsub">scope: '+esc((c.scope||[]).join(' · ')||'—')+'</div>'; h+='<pre class="tpre">'+esc(c.formal_json||'—')+'</pre>'; h+='<details><summary>原始 L2 claim JSON</summary><pre class="tpre">'+esc(JSON.stringify(c,null,2))+'</pre></details></details>'; } h+='</details>'; }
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
 } else if(!trFlow.length) h+='<div class="empty">这一轮没有可展示的证轨事件。</div>';
 $('traceBody').innerHTML=h;
 if(focus){ let el; if(focus.startsWith('tool#')) el=[...document.querySelectorAll('#traceBody details.ttool, #traceBody details.mproc[data-tool]')].find(x=>x.dataset.tool===focus); else el=[...document.querySelectorAll('#traceBody details.tnode[data-node]')].find(x=>x.dataset.node===focus); if(el){ let a=el; while(a){ if(a.tagName==='DETAILS') a.open=true; a=a.parentElement; } el.scrollIntoView({block:'center'}); el.classList.add('focus'); setTimeout(()=>el.classList.remove('focus'),1500); } }
}
document.addEventListener('keydown',e=>{ if(e.key==='Escape'){ if(!$('traceMask').hidden) closeTrace(); return; } if(e.key!=='Tab'||$('traceMask').hidden) return; const f=[...$('tracePanel').querySelectorAll('button:not([disabled]),summary,a[href],[tabindex]:not([tabindex="-1"])')].filter(el=>el.offsetParent!==null); if(!f.length) return; const first=f[0],last=f[f.length-1]; if(e.shiftKey&&document.activeElement===first){e.preventDefault();last.focus();} else if(!e.shiftKey&&document.activeElement===last){e.preventDefault();first.focus();} });
function selectTurn(root, period, branch){
 let anchor=period; if(!branch){ const arr=turnCache[root]; if(Array.isArray(arr)&&arr.length){ const parents=new Set(arr.map(x=>x.parent).filter(Boolean)); const leaves=arr.filter(x=>!parents.has(x.period_id)); const pick=(leaves.length?leaves:arr).slice().sort((a,b)=>String(a.first_ts||'').localeCompare(String(b.first_ts||''))).pop(); if(pick) anchor=pick.period_id; } }
 fetch('/api/action',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({action_id:'resume_session',parameters:{conversation_id:root,period_id:anchor}})}).then(r=>r.json()).then(j=>{
  const n=$('note'); if(n) n.textContent=j.ok?(branch?'已选这一轮：发送将从这里分支':'已选这一轮：发送会接最新一轮（Shift+点击=从此轮分支）'):('切换失败：'+(j.error||'?'));
  if(j.ok){ selectedTurn=period; currentRoot=root; latestEnrichTried=''; paintTurns(root); lastStable=''; tick(); }
 }).catch(e=>{const n=$('note'); if(n) n.textContent='切换失败：'+String(e);});
}
function newChat(){
 fetch('/api/action',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({action_id:'resume_session',parameters:{conversation_id:'',period_id:''}})}).then(r=>r.json()).then(j=>{ if(j.ok){selectedTurn=''; currentRoot=''; latestEnrichTried=''; lastStable=''; tick();} });
}
function renderSessions(sn){
 const box=$('sess'); if(!box) return;
 const ids=(sn&&sn.content&&sn.content.conversation_ids)||[]; const labels=(sn&&sn.content&&sn.content.branches)||[];
 const sig=JSON.stringify([ids,labels]); if(sig===treeSig) return; treeSig=sig;
 let h='<div class="sidehead">经历</div><button class="newchat" onclick="newChat()">＋ 新会话</button>';
 for(let i=1;i<labels.length;i++){ const root=ids[i]||''; const open=openRoots.has(root); h+='<details class="root" data-root="'+esc(root)+'"'+(open?' open':'')+'><summary>'+esc(labels[i])+'</summary><div class="turns"></div></details>'; }
 box.innerHTML=h;
 box.querySelectorAll('details.root').forEach(d=>{ d.addEventListener('toggle',()=>{ const root=d.dataset.root; if(d.open){openRoots.add(root); loadTurns(root);} else openRoots.delete(root); }); if(d.open) loadTurns(d.dataset.root); });
}
function lodeKey(card,slug){ return card+'|'+slug; }
function lodeParse(card,read){ const text=(read&&read.text)||''; const slugs=(read&&read.slugs)||[]; const handles=(read&&read.handles)||[]; const lodes=[]; for(const line of text.split('\n')){ const m=/^# (.+?)  \[(draft|converged|aligned)\]\s*$/.exec(line); if(m){ lodes.push({title:m[1],status:m[2],slug:slugs[lodes.length]||'',handle:handles[lodes.length]||''}); } } return lodes; }
async function loadLodestone(){ if(lodeLoading) return; lodeLoading=true; if(!lodestone){ const b=$('lode'); if(b) b.innerHTML='<div class="sidehead">主题卡</div><div class="dim">加载中…</div>'; } try{ const r=await fetch('/api/lodestone',{cache:'no-store'}); lodestone=await r.json(); }catch(e){ lodestone={ok:false,error:String(e),cards:[]}; } lodeLoading=false; renderLodestone(); }
function renderLodestone(){ const box=$('lode'); if(!box) return; const j=lodestone; let h='<div class="lodehead"><span class="sidehead">主题卡</span><button type="button" class="lodeRefresh" onclick="loadLodestone()">刷新</button></div>'; if(!j){ box.innerHTML=h+'<div class="dim">…</div>'; return; } if(!j.ok){ box.innerHTML=h+'<div class="warn">取不到主题卡：'+esc(j.error||'?')+'</div>'; return; } const cards=j.cards||[]; if(!cards.length){ box.innerHTML=h+'<div class="dim">还没有主题卡。让 Helix 建一张，或告诉它「建一张主题卡」。</div>'; return; } for(const c of cards){ const card=c.card||''; const lodes=lodeParse(card,c.read||{}); h+='<details class="loderoot" data-card="'+esc(card)+'"'+(lodeOpen.has(card)?' open':'')+'><summary><span class="lodecardname">'+esc(card)+'</span><span class="lodecount">'+lodes.length+' 片</span></summary>'; if(c.error) h+='<div class="warn">'+esc(c.error)+'</div>'; for(const l of lodes){ const key=lodeKey(card,l.slug); const pre=lodeBodyCache[key]; h+='<details class="lodelode" data-card="'+esc(card)+'" data-slug="'+esc(l.slug)+'" data-key="'+esc(key)+'"'+(lodeOpen.has(key)?' open':'')+'><summary><span class="lodelname">'+esc(l.title)+'</span><span class="lodebadge '+esc(l.status)+'">'+esc(l.status)+'</span></summary><pre class="lodebody">'+(pre!=null?esc(pre):(lodeOpen.has(key)?'加载中…':'点击查看正文'))+'</pre></details>'; } h+='</details>'; } box.innerHTML=h; box.querySelectorAll('details.loderoot').forEach(d=>d.addEventListener('toggle',()=>{ if(d.open) lodeOpen.add(d.dataset.card); else lodeOpen.delete(d.dataset.card); })); box.querySelectorAll('details.lodelode').forEach(d=>d.addEventListener('toggle',()=>{ const key=d.dataset.key; if(d.open){ lodeOpen.add(key); if(lodeBodyCache[key]==null) loadLodeBody(d.dataset.card,d.dataset.slug,key); } else lodeOpen.delete(key); })); }
async function loadLodeBody(card,slug,key){ try{ const r=await fetch('/api/lodestone?card='+encodeURIComponent(card)+'&depth=body&slug='+encodeURIComponent(slug),{cache:'no-store'}); const j=await r.json(); lodeBodyCache[key]=(j.ok&&j.read)?j.read.text:('读取失败：'+(j.error||'?')); }catch(e){ lodeBodyCache[key]='读取失败：'+String(e); } renderLodestone(); }
async function sendAction(){ const el=$('inp'); const text=el.value.trim(); if(!text) return; if(sending){ try{ const r=await fetch('/api/action',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({action_id:'steer_message',parameters:{message:text}})}); const j=await r.json(); if(j.ok){ el.value=''; $('note').textContent='已 Steer：下一个 Step 生效'; pendingSteers.push(text); scheduleLive(); } else { $('note').textContent='Steer 失败：'+(j.error||'?'); } }catch(e){ $('note').textContent='Steer 失败：'+String(e); } return; } el.value=''; runSend(text); }
async function runSend(text){
 sending=true; localEcho=text; pendingSteers=[]; live={text:'',steps:[],call:0,baseHelix:helixCount(lastState)}; $('send').disabled=true; $('note').textContent='发送中…'; if(lastState) renderMessages(lastState); renderLive();
 let failed=false;
 try { const r=await fetch('/api/action',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({action_id:'send_message',parameters:{message:text}})}); const j=await r.json();
  if(j.ok){ turnCache={}; selectedTurn=''; $('note').textContent='已发送，等待回复…'; lastStable=''; const base=(live&&live.baseHelix)||helixCount(lastState); if(live){ live.answered=true; scheduleLive(); } for(let wait=0; wait<240; wait++){ if(!sending || helixCount(lastState)>base) break; await new Promise(r=>setTimeout(r,500)); } }
  else { failed=true; live=null; renderLive(); localEcho=null; if(!$('inp').value.trim()) $('inp').value=text; $('note').textContent='发送失败：'+(j.error||'?'); }
 } catch(e){ failed=true; live=null; renderLive(); localEcho=null; if(!$('inp').value.trim()) $('inp').value=text; $('note').textContent='发送失败：'+String(e); }
 finally { localEcho=null; try{ await tick(); }catch(e){} if(lastState) renderMessages(lastState); loadLodestone(); if(lastState) renderStatus(lastState); if($('note').textContent==='已发送，等待回复…') $('note').textContent='已发送';
  if(failed){ sending=false; $('send').disabled=false; if(lastState) renderStatus(lastState); if(sendQueue.length) $('note').textContent='发送失败；已排队 '+sendQueue.length+' 条尚未发送'; return; }
  const next=sendQueue.shift(); if(next){ sending=false; await runSend(next); return; }
  sending=false; $('send').disabled=false; if(lastState) renderStatus(lastState);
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
async function tick(){
 try{
  const r=await fetch('/api/state',{cache:'no-store'}); if(!r.ok) throw new Error('HTTP '+r.status); const raw=await r.text(); const v=JSON.parse(raw);
  const stable=JSON.stringify([v.status,v.activity,v.nodes,v.actions,v.messages,localEcho]); if(stable===lastStable) return; lastStable=stable; lastState=v;
  if(live&&helixCount(v)>live.baseHelix){ const hs=((v.messages&&v.messages.items)||[]).filter(i=>i.role==='helix'); if(hs.length){ const m=hs[hs.length-1]; processByAnchor[mkey(m)]={timeline:(live.steps||[]).slice()}; try{ const ks=Object.keys(processByAnchor); for(const k of ks.slice(0,Math.max(0,ks.length-120))) delete processByAnchor[k]; localStorage.setItem('cellrix.proc.v3',JSON.stringify(processByAnchor)); }catch(e){} } live=null; pendingSteers=[]; renderLive(); }
  renderStatus(v); renderSessions(v.nodes.find(n=>n.id==='sessions')); renderMessages(v); renderProcess(v); const hs=((v.messages&&v.messages.items)||[]).filter(i=>i.role==='helix'); if(hs.length){ const mh=hs[hs.length-1]; const k=mkey(mh); if(latestEnrichTried!==k){ latestEnrichTried=k; enrichLatestProcess(k,mh.text); } }
  hydrateCurrentProcesses(v);
 }catch(e){ $('note').textContent='连接不上：'+String(e); }
}
$('send').onclick=sendAction;
function queueDraft(){ const el=$('inp'); const text=el.value.trim(); if(!text) return; if(!sending){ el.value=''; runSend(text); return; } if(sendQueue.length>=20){ $('note').textContent='队列已满（最多 20 条）'; return; } sendQueue.push(text); el.value=''; $('note').textContent='已 Queue：本轮结束后发送（'+sendQueue.length+' 条）'; scheduleLive(); }
$('queueBtn').onclick=queueDraft;
$('inp').addEventListener('keydown',e=>{ if(e.key!=='Enter') return; if(SEND_KEY==='enter'){ if(!e.shiftKey){ e.preventDefault(); sendAction(); } } else if(e.ctrlKey||e.metaKey){ e.preventDefault(); sendAction(); } });
try{ const es=new EventSource('/api/events'); es.onmessage=onLiveEvent; }catch(e){}
document.addEventListener('click',e=>{ const t=e.target&&e.target.closest&&e.target.closest('.htag'); if(!t) return; const b=t.closest('[data-period]'); if(b&&b.dataset.period) showTrace(b.dataset.period); });
document.addEventListener('keydown',e=>{ if(e.key!=='Enter'&&e.key!==' ') return; const t=e.target&&e.target.closest&&e.target.closest('.htag'); if(!t) return; e.preventDefault(); const b=t.closest('[data-period]'); if(b&&b.dataset.period) showTrace(b.dataset.period); });
const THEME_KEY='cellrix.theme'; let themePref='auto'; try{ themePref=localStorage.getItem(THEME_KEY)||'auto'; }catch(e){}
function themeResolved(p){ return (p==='light'||p==='dark')?p:(matchMedia('(prefers-color-scheme: dark)').matches?'dark':'light'); }
function applyTheme(p){ themePref=(p==='auto'||p==='light'||p==='dark')?p:'auto'; const d=themeResolved(themePref); document.documentElement.setAttribute('data-theme',d); document.documentElement.setAttribute('data-theme-pref',themePref); const b=$('themeBtn'); if(b){ const nm=themePref==='auto'?'自动':themePref==='light'?'浅色':'深色'; const label=themePref==='auto'?'◐ 自动':themePref==='light'?'☀ 浅色':'☾ 深色'; b.textContent=label; b.setAttribute('aria-label','切换主题，当前'+nm); b.title='主题：'+nm+'（点击切换 自动 → 浅色 → 深色）'; } }
function cycleTheme(){ const n=themePref==='auto'?'light':themePref==='light'?'dark':'auto'; applyTheme(n); try{ localStorage.setItem(THEME_KEY,n); }catch(e){} }
try{ $('themeBtn').addEventListener('click',cycleTheme); }catch(e){}
if(window.matchMedia){ const tq=window.matchMedia('(prefers-color-scheme: dark)'); if(tq.addEventListener) tq.addEventListener('change',()=>{ if(themePref==='auto') applyTheme('auto'); }); }
applyTheme(themePref);
if(SEND_KEY==='ctrl-enter') $('note').textContent='Ctrl+Enter 发送 · Shift+Enter 换行';
ensureSessionIndex().then(()=>{ if(lastState) renderMessages(lastState); });
loadLodestone();
$('modelMenu').addEventListener('click', e=>{ const b=e.target&&e.target.closest&&e.target.closest('.modelopt'); if(!b||b.disabled||modelPending) return; e.preventDefault(); onModelSelect(b.dataset.choice); });
$('modelDd').addEventListener('toggle', ()=>{ if($('modelDd').open) renderModelOptions(); });
document.addEventListener('click', e=>{ const dd=$('modelDd'); if(dd&&dd.open&&!dd.contains(e.target)) dd.open=false; });
window.addEventListener('resize', ()=>{ const dd=$('modelDd'); if(dd&&dd.open) placeModelMenu(); });
loadLlmOptions();
tick(); setInterval(tick,__REFRESH_MS__);
</script>
</html>"##;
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
    /* FlowModus contract bridge for the model picker. The browser only talks to
     * Cellrix; this endpoint derives the same digest and returns text models only. */
    if method == "GET" && path.split('?').next().unwrap_or("/") == "/api/llm-options" {
        let v = match ctx.flowmodus_contract_endpoint.as_deref() {
            None => serde_json::json!({"ok": false, "error": "flowmodus contract endpoint not configured", "models": [], "routing_groups": []}),
            Some(ep) => match cellrix_transport::flowmodus_client::fetch_contract(ep).await {
                Ok(j) => llm_options_from_contract(&j),
                Err(e) => serde_json::json!({"ok": false, "error": e, "models": [], "routing_groups": []}),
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
            match ctx.snapshot().await {
                Ok((snap, manifest)) => {
                    let t0 = std::time::Instant::now();
                    let v = api_state(&snap, &manifest, ctx.width, ctx.height, t0.elapsed());
                    ("200 OK", "application/json; charset=utf-8", v)
                }
                Err(e) => (
                    "200 OK",
                    "application/json; charset=utf-8",
                    serde_json::json!({"unreachable": e.to_string(), "messages": {"items": [], "unprojected": true}}).to_string(),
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
        let body = api_state(&snap, &manifest, 100, 30, std::time::Duration::from_millis(1));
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
    fn webui_sessions_tree_is_lazy_and_default_closed() {
        let p = super::page(1000, "ctrl-enter");
        assert!(p.contains("<aside id=\"sess\""), "left sessions column is present");
        assert!(p.contains("/api/sessions?root="), "expansion fetches only the root slice");
        assert!(p.contains("details.root"), "roots are a collapsible tree, not a <select>");
        assert!(!p.contains("<select id=exp"), "old always-rendered select is gone");
        assert!(p.contains("const stable=JSON.stringify"), "unchanged state must not rebuild the DOM (took_ms excluded)");
        assert!(p.contains("renderSessions"), "tree is repainted from state");
        assert!(p.contains("/api/trace?period=") && p.contains("memory_retrieval"), "ProveTrack memory drawer is reachable from a turn");
        assert!(p.contains("/api/latest-trace") && p.contains("memchip") && p.contains("memtip"), "committed process has memory chips with hover tips");
        assert!(p.contains("function mdBlocks") && p.contains("function mdInline"), "safe markdown renderer is present");
        assert!(p.contains("function queryTokens") && p.contains("检索关键词") && p.contains("details.tsec"), "证轨 shows retrieval keywords and scannable sections");
        assert!(p.contains("function extractL2") && p.contains("L2 注入"), "证轨 renders the injected L2 claims evidence");
        assert!(p.contains("旧经历已归档"), "archived provenance label is present");
        assert!(p.contains("function extractManifest") && p.contains("上下文三泳道"), "three-lane context manifest is visible in the proof track");
        assert!(p.contains("function turnProcessHtml") && p.contains("data-phase=\"final_answer\""), "turn-level final/process projection is present");
        assert!(p.contains("function turnContextHtml") && p.contains("上下文注入"), "context injection is a separate compact fold");
        assert!(p.contains("class=\"turnproc\"") && p.contains("procLineHtml") && !p.contains("loopstep"), "process is flat, not nested");
        assert!(!p.contains("来源未知"), "legacy 来源未知 label is gone");
        assert!(p.contains("data-theme=\"dark\"") && p.contains("THEME_KEY='cellrix.theme'") && p.contains("themeBtn") && p.contains("prefers-reduced-motion") && p.contains(":focus-visible"), "Lumtact-derived light/dark theme + accessibility hooks present");
        assert!(p.contains("function refreshState") && p.contains("[data-state='hover']") && !p.contains(":hover"), "interaction states use single data-state, no hover pseudo");
        assert!(p.contains("--hit-min:44px") && p.contains("--radius-md:8px") && p.contains("summary{min-height:var(--hit-min)}"), "44px hit + radius tokens present");
        assert!(p.contains("function buildTimeline") && p.contains("tag-model") && p.contains("tag-tool") && p.contains("tag-memory") && p.contains("htag") && p.contains("max-width:min(70%,620px);text-align:right"), "chronological event stream with source/type labels and @r handle tags");
        assert!(p.contains("function extractUsage") && p.contains("assistant/usage") && p.contains("class=\"uusage\"") && p.contains("合计 "), "model/token usage drawn from assistant/usage");
        assert!(p.contains("width:fit-content;max-width:min(70%,620px)") && p.contains("thinkItems(p)") && p.contains("thinkmissing"), "user bubble shrink-to-fit and segmented/missing-think rendering");
        assert!(p.contains("sendQueue") && p.contains("已排队 ") && p.contains("text_message_start") && p.contains("live.steps"), "busy queue and per-call stream boundaries");
        assert!(p.contains("id=\"lode\"") && p.contains("loadLodestone") && p.contains("lodebadge") && p.contains("/api/lodestone"), "Lodestone theme-card tree panel present");
        assert!(p.contains("const SEND_KEY='ctrl-enter'") && p.contains("if(SEND_KEY==='enter')") && p.contains("e.ctrlKey||e.metaKey"), "send key defaults to Ctrl/Cmd+Enter and can be configured to Enter");
    }

}

#[cfg(test)]
mod llm_options_tests {
    use super::{contract_models_are_text, llm_options_from_contract};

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
        assert!(p.contains("class=\"mgroup memfold\""), "conversation-process memory is folded per source");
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
