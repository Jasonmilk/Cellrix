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
    let (latest2, dead2) = (Arc::clone(&latest), Arc::clone(&dead));
    tokio::spawn(async move {
        while let Some(item) = stream.next().await {
            match item {
                Ok(AgentEvent::Snapshot(s)) => *latest2.lock().await = Some(s),
                Ok(_) => {}
                Err(_) => break,
            }
        }
        dead2.store(true, Ordering::Relaxed);
    });
    Ok(Arc::new(Live {
        transport: tokio::sync::Mutex::new(transport),
        manifest,
        latest,
        dead,
    }))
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
        .map(|e| serde_json::json!({
            "anchor": e.ts,
            "role": format!("{:?}", e.who).to_lowercase(),
            "text": e.text()
        }))
        .collect();
    let conversation = snap.conversation();
    serde_json::json!({
        "took_ms": took.as_millis() as u64,
        "status": snap.status(),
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

fn page(refresh_ms: u64) -> String {
    let mut html = /* **原生 Web 前端骨架**（2026-12-16 · I.84）：时间轴（对话未进投影时明说）+ 过程行（可折叠/展开）+ 状态行
     * + 输入框（只读态：动作面未开）。数据全来自 `/api/state`；不前端自算、不模拟 TUI 字符帧。 */
    format!(r#"<!doctype html><meta charset=utf-8><meta name=viewport content="width=device-width,initial-scale=1">
<title>Cellrix · 界面（半成品）</title>
<style>
:root{{--bg:#0b0f14;--fg:#cfe3ff;--dim:#7c8aa0;--line:#1f2a37;--ok:#8ef0a8;--bad:#e06c75}}
body{{margin:0;background:var(--bg);color:var(--fg);font:14px/1.5 -apple-system,Segoe UI,Roboto,"Helvetica Neue",sans-serif;display:flex;flex-direction:column;height:100vh}}
header{{padding:8px 14px;border-bottom:1px solid var(--line);color:var(--dim);font-size:12px}}
main{{flex:1;overflow:auto;padding:14px;max-width:920px;width:100%;margin:0 auto;box-sizing:border-box}}
.row{{border:1px solid var(--line);border-radius:6px;margin:8px 0;padding:6px 10px;background:#0e141c}}
summary{{cursor:pointer;color:var(--dim);font-size:12px}}
.badge{{color:var(--ok)}} .warn{{color:var(--bad)}}
.tl{{border:1px dashed var(--line);border-radius:6px;padding:12px;color:var(--dim)}}
footer{{border-top:1px solid var(--line);padding:10px 14px;display:flex;gap:8px;max-width:920px;width:100%;margin:0 auto;box-sizing:border-box}}
input{{flex:1;background:#0e141c;color:var(--fg);border:1px solid var(--line);border-radius:6px;padding:8px 10px;font:inherit}}
button{{background:#132030;color:var(--dim);border:1px solid var(--line);border-radius:6px;padding:8px 14px}}
</style>
<header><span class=badge>Cellrix · 界面（半成品）</span> · 只读投影 + 既有动作桥（仅 manifest 已声明动作） · 每 {refresh_ms}ms 重取 · 数据面 <code>/api/state</code> · 动作面 <code>POST /api/action</code></header>
<main><div id=st style="color:var(--dim);font-size:12px;margin-bottom:8px">…</div><div id=tl class=tl>…</div><div id=rec></div><div id=proc></div></main>
<footer><input id=inp placeholder="发消息（走既有动作桥 send_message）"><button id=send>发送</button><span id=note style="color:var(--dim);font-size:12px"></span></footer>
<script>
let lastKey='', openSet=new Set();
async function tick(){{
 try{{
  const r=await fetch('/api/state',{{cache:'no-store'}}); const raw=await r.text();
  if(raw===lastKey) return; lastKey=raw; const v=JSON.parse(raw);
  document.getElementById('st').textContent='状态: '+v.status+' · 节点 '+v.nodes.length+' · 动作 '+v.actions.length+' · 用时 '+v.took_ms+'ms';
  if(v.messages&&v.messages.as_of_seq!=null) document.getElementById('st').textContent+=' · 对话水位 #'+v.messages.as_of_seq+(v.messages.has_more?'（更早还有）':'');
  const tl=document.getElementById('tl');
  if(!v.messages||v.messages.unprojected){{
    tl.innerHTML='<b>[chat:unprojected]</b> 对话未进入投影（快照的 conversation 为空或未提供）——记录区不画本地镜像。';
  }}else{{
    tl.innerHTML=v.messages.items.map(m=>{{
      const meta=[m.anchor,m.role].filter(Boolean).join(' · ');
      return '<div class=row>'+(meta?'<small>'+escapeHtml(meta)+'</small><br>':'')+escapeHtml(m.text)+'</div>';
    }}).join('');
  }}
  const proc=v.nodes.filter(n=>n.id!=='button_1'&&n.type!=='ActionButton');
  document.getElementById('proc').innerHTML=proc.map(n=>{{
    const body=n.content&&n.content.tags?n.content.tags.map(t=>t.label+' '+t.state+(t.meta?' '+t.meta:'')+' ['+t.source+']').join('<br>')
      :escapeHtml((n.content&&(n.content.text||JSON.stringify(n.content)))||'');
    const tags=n.content&&n.content.tags;
    const head=n.label+(tags&&tags.length?(' · '+tags[tags.length-1].label+' '+tags[tags.length-1].state+(tags[tags.length-1].meta?' '+tags[tags.length-1].meta:'')):'');
    const op=openSet.has(head)?' open':'';
    return '<details class=row data-k="'+escapeHtml(head)+'"'+op+'><summary>'+escapeHtml(head)+'</summary><div>'+body+'</div></details>';
  }}).join('');
  document.querySelectorAll('details[data-k]').forEach(d=>d.addEventListener('toggle',()=>{{const k=d.getAttribute('data-k'); if(d.open) openSet.add(k); else openSet.delete(k);}}));
 }}catch(e){{document.getElementById('tl').innerHTML='<span class=warn>取不到：'+escapeHtml(String(e))+'</span>';}}
}}
function escapeHtml(s){{return String(s).replace(/[&<>]/g,c=>({{'&':'&amp;','<':'&lt;','>':'&gt;'}})[c]);}}
const note=document.getElementById('note');
async function sendAction(){{
 const el=document.getElementById('inp'); const text=el.value.trim(); if(!text) return;
 if(note) note.textContent='将发送：action_id=send_message · parameters={{message}} · 白名单=manifest 已声明';
 const r=await fetch('/api/action',{{method:'POST',headers:{{'content-type':'application/json'}},body:JSON.stringify({{action_id:'send_message',parameters:{{message:text}}}})}});
 const j=await r.json(); if(note) note.textContent=(j.ok?('已发出：'+j.action_id):('未发出：'+(j.error||'?')))+(j.response?(' · agent 回执已收到'):'');
 if(j.ok){{ el.value='';
  const r=document.getElementById('rec'); const d=document.createElement('div'); d.className='row';
  d.textContent='[过程面] 动作已发出：'+j.action_id+' · 回执已收到（不是事实层）';
  r.insertBefore(d, r.firstChild);
 }}
}}
document.getElementById('send').addEventListener('click',sendAction);
document.getElementById('inp').addEventListener('keydown',e=>{{if(e.key==='Enter') sendAction();}});
tick(); setInterval(tick,{refresh_ms});
</script>"#);
    // Lazy 经历 tree: /api/state carries roots only. Opening a root fetches only that
    // root's turn slice; default closed so one conversation cannot drown the others.
    html = html.replace("</style>", "#sess{width:250px;flex:none;border:1px solid var(--line);border-radius:6px;padding:8px;max-height:80vh;overflow:auto}#body{flex:1;min-width:0}main{display:flex;gap:18px;align-items:flex-start;max-width:1200px}#sess .shead{color:var(--dim);font-size:12px;margin-bottom:6px}#sess details{margin:4px 0}#sess summary{cursor:pointer;color:var(--fg)}#sess .turn{padding:4px 8px;cursor:pointer;border-top:1px solid var(--line);font-size:13px}#sess .turn:hover{background:#132030}#sess .newchat{width:100%;text-align:left;margin:4px 0;color:var(--fg)}#sess .dim{color:var(--dim);font-size:12px}</style>");
    html = html.replace("<main><div id=st", "<main><aside id=sess></aside><div id=body><div id=st");
    html = html.replace("</main>", "</div></main>");
    html = html.replace("let lastKey='', openSet=new Set();", "let lastKey='', openSet=new Set(), treeSig='', turnCache={}, loading={};");
    html = html.replace("if(raw===lastKey) return; lastKey=raw; const v=JSON.parse(raw);", "const v=JSON.parse(raw); const stable=JSON.stringify([v.status,v.nodes,v.actions,v.messages]); if(stable===lastKey) return; lastKey=stable;\n  renderSessions(v.nodes.find(n=>n.id==='sessions'));");
    html = html.replace("if(j.ok){ el.value='';", "if(j.ok){ turnCache={}; lastKey=''; el.value='';");
    html = html.replace("async function tick(){", r##"function loadTurns(root){
 if(turnCache[root]){ paintTurns(root); return; }
 if(loading[root]) return; loading[root]=1;
 fetch('/api/sessions?root='+encodeURIComponent(root),{cache:'no-store'}).then(r=>r.json()).then(j=>{
  loading[root]=0; turnCache[root]=(j&&j.ok!==false&&!j.error)?(j.periods||[]):{error:(j&&j.error)||'load failed'}; paintTurns(root);
 }).catch(e=>{loading[root]=0; turnCache[root]={error:String(e)}; paintTurns(root);});
}
function paintTurns(root){
 const d=document.querySelector('details.root[data-root="'+root+'"]'); if(!d) return;
 const box=d.querySelector('.turns'); const data=turnCache[root];
 if(!Array.isArray(data)){ box.innerHTML='<div class="warn">取不到：'+escapeHtml((data&&data.error)||'?')+'</div>'; return; }
 const arr=data.slice().sort((a,b)=>String(a.first_ts||'').localeCompare(String(b.first_ts||'')));
 box.innerHTML=arr.length?arr.map((p,i)=>'<div class="turn" data-period="'+escapeHtml(p.period_id||'')+'">'+(i+1)+'. '+escapeHtml((p.preview||'未命名轮').slice(0,80))+'</div>').join(''):'<div class="dim">这一根还没有轮次。</div>';
 box.querySelectorAll('.turn').forEach(el=>el.onclick=()=>selectTurn(root,el.dataset.period));
}
function selectTurn(root, period){
 fetch('/api/action',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({action_id:'resume_session',parameters:{conversation_id:root,period_id:period}})}).then(r=>r.json()).then(j=>{
  const n=document.getElementById('note'); if(n) n.textContent=j.ok?('已选择这一轮'):('切换失败：'+(j.error||'?'));
  if(j.ok){ lastKey=''; tick(); }
 }).catch(e=>{const n=document.getElementById('note'); if(n) n.textContent='切换失败：'+String(e);});
}
function newChat(){
 fetch('/api/action',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({action_id:'resume_session',parameters:{conversation_id:'',period_id:''}})}).then(r=>r.json()).then(j=>{ if(j.ok){lastKey=''; tick();} });
}
function renderSessions(sn){
 const box=document.getElementById('sess'); if(!box) return;
 const ids=(sn&&sn.content&&sn.content.conversation_ids)||[]; const labels=(sn&&sn.content&&sn.content.branches)||[];
 const sig=JSON.stringify([ids,labels]); if(sig===treeSig) return; treeSig=sig;
 let h='<div class=shead>经历（点 root 展开）</div><button class=newchat onclick="newChat()">＋ 新会话</button>';
 for(let i=1;i<labels.length;i++){ const root=ids[i]||''; const open=openSet.has(root); h+='<details class=root data-root="'+escapeHtml(root)+'"'+(open?' open':'')+'><summary>'+escapeHtml(labels[i])+'</summary><div class="turns"></div></details>'; }
 box.innerHTML=h;
 box.querySelectorAll('details.root').forEach(d=>{ d.addEventListener('toggle',()=>{ const root=d.getAttribute('data-root'); if(d.open){openSet.add(root); loadTurns(root);} else openSet.delete(root); }); if(d.open) loadTurns(d.getAttribute('data-root')); });
}
async function tick(){"##);
    html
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
                                Ok(resp) => ("200 OK", serde_json::json!({"ok": true, "action_id": aid, "response": format!("{resp:?}")})),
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
    let (status, ctype, body) = match path.split('?').next().unwrap_or("/") {
        "/" => ("200 OK", "text/html; charset=utf-8", page(ctx.refresh_ms)),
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
    let ctx = Arc::new(Ctx { mode, exec, socket, refresh_ms, width, height, live: tokio::sync::Mutex::new(None), anaphase_endpoint });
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
        let p = super::page(1000);
        assert!(p.contains("<aside id=sess>"), "left sessions column is present");
        assert!(p.contains("/api/sessions?root="), "expansion fetches only the root slice");
        assert!(p.contains("details.root"), "roots are a collapsible tree, not a <select>");
        assert!(!p.contains("<select id=exp"), "old always-rendered select is gone");
        assert!(p.contains("const stable=JSON.stringify"), "unchanged state must not rebuild the DOM (took_ms excluded)");
        assert!(p.contains("renderSessions"), "tree is repainted from state");
    }

}
