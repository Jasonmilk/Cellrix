use clap::{Parser, Subcommand};

mod serve;
use std::collections::HashMap;
use cellrix_protocol::{ActionRequest, ViewHash};
use cellrix_layout::{LayoutEngine, LayoutRequest, FocusManager, LayoutConfig};
use cellrix_transport::{CapTransport, StdioTransport, UdsTransport, UdsRole, AgentEvent};
use cellrix_ui::{grid_hash, paint_a, paint_a_with_clock, paint_b, rows, App};
use std::path::PathBuf;
use tokio_stream::StreamExt;


/// 条件 3② · **产品展示运行路径**消费 slice（2026-12-03 重裁授权；`CONVERGENCE:123` 登记制）。
///
/// 登记：既有子命令 `snapshot` 的**参数分支**（未新增子命令 / 端口 / route / 常驻进程 ⇒ 面计数不变）。
/// 输入 = `anaphase GET /v1/sessions?root=<id>` 的产出（`slice_of`/`slice_from`，`convergence.rs:627`/`:704`）。
/// 输出 = 展示层 `rows()` 的核心投影 + 两个 painter 的 hash（同源双投影 diff 空）+ 每个元素的 (行, 列) 地址。
fn print_slice_snapshot(
    path: &std::path::Path,
    width: u16,
    height: u16,
    clock: Option<u64>,
    html_out: Option<&std::path::Path>,
) -> anyhow::Result<()> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| anyhow::anyhow!("读不到 slice JSON（{}）：{e}", path.display()))?;
    let v: serde_json::Value = serde_json::from_str(&raw).map_err(|e| anyhow::anyhow!("slice JSON 解析失败：{e}"))?;
    let arr = v.get("periods").cloned().unwrap_or(v.clone());
    let elems = arr.as_array().ok_or_else(|| anyhow::anyhow!("slice JSON 既不是数组也没有 periods[]"))?;

    // 判据①的反面：无 id / 重复 id 必须被拒（拒绝要具名，不静默）
    let mut seen = std::collections::HashSet::new();
    let mut snap = cellrix_protocol::IntentApplier::snapshot("slice");
    let mut ids: Vec<String> = Vec::new();
    for e in elems {
        let period_id = e.get("period_id").and_then(|x| x.as_str()).unwrap_or("");
        if period_id.is_empty() {
            anyhow::bail!("切片元素没有 period_id：无法在 grid 里寻址");
        }
        if !seen.insert(period_id.to_string()) {
            anyhow::bail!("period_id 重复：{period_id}");
        }
        cellrix_protocol::IntentApplier::push_node(&mut snap, slice_period_node(period_id, e));
        ids.push(period_id.to_string());
    }

    let core = rows(&snap);
    let h = height.max((core.len() + 1) as u16);
    let a = paint_a(&core, width as usize, h as usize);
    let b = paint_b(&core, width as usize, h as usize);
    println!("=== Slice ===");
    println!("Source: {}", path.display());
    println!("Elements: {}", ids.len());
    println!("Nodes: {}", snap.semantic_tree().len());
    println!("Rows: {} (status 1 + elements {})", core.len(), ids.len());
    println!("Grid: {}x{}", width, h);
    println!("grid_hash(paint_a) = {:#018x}", grid_hash(&a));
    println!("grid_hash(paint_b) = {:#018x}", grid_hash(&b));
    println!("two_painters_agree = {}", a == b);
    if let Some(stamp) = clock {
        let poisoned = paint_a_with_clock(&core, width as usize, h as usize, stamp);
        println!("clock={stamp} grid_hash(poisoned) = {:#018x}", grid_hash(&poisoned));
        println!("clock_detected = {}", grid_hash(&poisoned) != grid_hash(&a));
    }
    if let Some(out) = html_out {
        /* 可见承载（2026-12-03 授权）：**单文件静态页**，不启服务、不开端口、无 route。
         * 页面只显示上面这份 grid 与地址表——同一份投影，不在 JS 里重算。 */
        let esc = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let mut cells = String::new();
        for (i, row) in a.iter().enumerate() {
            let text: String = row.iter().collect();
            cells.push_str(&format!("<div class=\"r\"><b>{:03}</b>{}</div>\n", i + 1, esc(&text)));
        }
        let mut addr = String::new();
        for (i, id) in ids.iter().enumerate() {
            let label_len = snap.semantic_tree()[i].label().chars().count();
            /* **行号 +2**（2026-12-06 实测的 off-by-one）：网格第 1 行是 status，元素行从第 2 行起；
             * 原来写 `i + 1` ⇒ 地址表把每个节点指到**上一行**（`row 1 = p-html`，而那行写的是 status）。
             * 地址表指错行，"人可见 ⇒ 可寻址"就是空话。 */
            /* 地址表报**标签所在的列**（可从 `grid.rs::rows()` 的格式推出：1 个 focus 标记 + label），
             * id 只作"agent 能指名"的元数据。原来报的是"id 在第几列"，而 id 出现在正文 JSON 里 ——
             * 那个列号只在当前夹具下凑巧成立，不是不变量（实测：`row 2 col 9` 落在 `{"text"` 上）。
             * 2026-12-06：行号 +2（网格第 1 行是 status），列号 = 2（focus 标记位之后）。 */
            let _ = label_len;
            addr.push_str(&format!(
                "<li>row {} col {} label {} · <code>{}</code></li>\n",
                i + 2,
                2,
                esc(snap.semantic_tree()[i].label()),
                esc(id)
            ));
        }
        let page = format!(
            "<!doctype html><meta charset=utf-8><title>Cellrix · slice</title>\
<style>body{{background:#0b0f14;color:#cfe3ff;font:12px/1.35 ui-monospace,Menlo,monospace;margin:0;padding:16px}}\
h1{{font-size:14px;color:#7fd3ff;margin:0 0 8px}}.r{{white-space:pre}}.r b{{color:#5b6b82;margin-right:6px}}\
#a{{color:#9db0c8;margin-top:14px}}.k{{color:#8ef0a8}}code{{color:#ffd48a}}</style>\
<h1>slice → grid（同一份投影，未在 JS 重算）</h1><div id=g>{cells}</div>\
<div id=a><div>elements={n} · rows={rows} · grid={w}x{h}</div>\
<div>grid_hash(paint_a)=<span class=k>{ha:#018x}</span> · grid_hash(paint_b)=<span class=k>{hb:#018x}</span> · agree={agree}</div>{clockline}\
<ol>{addr}</ol></div>",
            n = ids.len(),
            rows = core.len(),
            w = width,
            h = h,
            ha = grid_hash(&a),
            hb = grid_hash(&b),
            agree = a == b,
            cells = cells,
            addr = addr,
            clockline = match clock {
                Some(stamp) => format!(
                    "<div>clock={stamp} · grid_hash(poisoned)=<span class=k>{:#018x}</span> · clock_detected={}</div>",
                    grid_hash(&paint_a_with_clock(&core, width as usize, h as usize, stamp)),
                    grid_hash(&paint_a_with_clock(&core, width as usize, h as usize, stamp)) != grid_hash(&a)
                ),
                None => String::new(),
            }
        );
        let page_len = page.len();
        std::fs::write(out, page).map_err(|e| anyhow::anyhow!("写 HTML 失败（{}）：{e}", out.display()))?;
        println!("\nHTML: {} ({} B, 静态单文件)", out.display(), page_len);
    }
    println!("\n=== Addressable (row, col) ===");
    for (i, id) in ids.iter().enumerate() {
        let label_len = snap.semantic_tree()[i].label().chars().count();
        let col = 1 + label_len + 3;
        let got: String = a[i + 1].iter().skip(col).take(id.chars().count()).collect();
        println!("  row={} col={} id={} ok={}", i + 1, col, id, got == *id);
    }
    Ok(())
}


/// **切片元素 → 文本节点：唯一一处**（2026-12-04）。
///
/// 以前 `snapshot` 与 `run` 各自抄了一份，除了格式不一样，连**标题取哪个字段**都不同
/// （一个 `job_id`、一个 `period_id`）⇒ 同一份 JSON 在两个子命令里长得不一样，而两边都没有判据。
/// 现在只有这一处：标题取 `job_id`，正文带 `period_id` 以便寻址，内容放 `content["text"]`
/// （`TextPanel` 的取数契约，放裸字符串会静默退回标题、正文一个字不显示）。
fn slice_period_node(period_id: &str, e: &serde_json::Value) -> cellrix_protocol::SemanticNode {
    let job_id = e.get("job_id").and_then(|x| x.as_str()).unwrap_or("");
    let skipped = e.get("skipped").and_then(|x| x.as_u64()).unwrap_or(0);
    let rejected = e.get("rejected").and_then(|x| x.as_bool()).unwrap_or(false);
    /* `skipped` / `rejected` 原来**不上屏**（2026-12-09 实读：真 TUI 里只有
     * `period -> job | a..b · N events`）⇒ 跳过的证据已经在数据里，却在展示层消失。
     * 同族于"跳过必须被计数"：**统计了却不显示，等于没统计**。 */
    let line = format!(
        "{} -> {} | {}..{} · {} events{}{}",
        period_id,
        job_id,
        e.get("first_ts").and_then(|x| x.as_str()).unwrap_or(""),
        e.get("last_ts").and_then(|x| x.as_str()).unwrap_or(""),
        e.get("count").and_then(|x| x.as_u64()).unwrap_or(0),
        if skipped > 0 { format!(" · skipped {skipped}") } else { String::new() },
        if rejected { " · REJECTED" } else { "" },
    );
    cellrix_protocol::IntentApplier::node(
        period_id,
        cellrix_protocol::NodeType::TextPanel,
        job_id,
        serde_json::json!({ "text": line }),
    )
}

/// 条件 3② · **既有 TUI 渲染路径**的 slice 承载（2026-12-03 重裁授权；`CONVERGENCE:123` 登记制）。
///
/// 登记：`cellrix-cli` 内新增一个 `CapTransport` 实现（**进程内**，无 socket / 无端口 / 无子进程），
/// 经既有 `Command::Run` 的 `--slice-file` 参数分支使用 ⇒ 子命令仍 5、路由 19/4 不变。
struct SliceTransport {
    snap: cellrix_protocol::SemanticSnapshot,
}

impl SliceTransport {
    fn new(path: &std::path::Path) -> anyhow::Result<Self> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| anyhow::anyhow!("读不到 slice JSON（{}）：{e}", path.display()))?;
        let v: serde_json::Value = serde_json::from_str(&raw)
            .map_err(|e| anyhow::anyhow!("slice JSON 解析失败：{e}"))?;
        let arr = v.get("periods").cloned().unwrap_or(v.clone());
        let elems = arr
            .as_array()
            .ok_or_else(|| anyhow::anyhow!("slice JSON 既不是数组也没有 periods[]"))?;

        let mut snap = cellrix_protocol::IntentApplier::snapshot("slice");
        /* 格 A：**可寻址确认节点**放在最前 —— 它是首个 focusable，TUI 启动即聚焦，
         * pty 里按一次 Enter 就命中（不靠猜焦点顺序）。 */
        let confirm = cellrix_protocol::IntentApplier::node(
            "000-confirm-intent",
            cellrix_protocol::NodeType::ActionButton,
            "确认这次操作",
            serde_json::json!({"action_id": "confirm_intent"}),
        );
        cellrix_protocol::IntentApplier::push_node(&mut snap, confirm);
        let mut seen = std::collections::HashSet::new();
        for e in elems {
            let period_id = e.get("period_id").and_then(|x| x.as_str()).unwrap_or("");
            if period_id.is_empty() {
                anyhow::bail!("切片元素没有 period_id：无法在 grid 里寻址");
            }
            if !seen.insert(period_id.to_string()) {
                anyhow::bail!("period_id 重复：{period_id}");
            }
            cellrix_protocol::IntentApplier::push_node(&mut snap, slice_period_node(period_id, e));
        }
        Ok(Self { snap })
    }
}

#[async_trait::async_trait]
impl CapTransport for SliceTransport {
    async fn connect(
        &mut self,
    ) -> Result<(cellrix_protocol::CapabilityManifest, cellrix_transport::TransportStream), cellrix_transport::TransportError> {
        let manifest = cellrix_protocol::CapabilityManifest {
            agent_name: "slice".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            actions: Vec::new(),
            layout_hints: None,
        };
        // 一次快照，然后挂住：TUI 的事件循环照常跑（Ctrl+C 退出）。
        let first = vec![Ok(cellrix_protocol::AgentEvent::Snapshot(self.snap.clone()))];
        let stream = tokio_stream::iter(first).chain(tokio_stream::pending());
        Ok((manifest, Box::pin(stream)))
    }

    async fn send_action(
        &mut self,
        _request: ActionRequest,
    ) -> Result<cellrix_protocol::ActionResponse, cellrix_transport::TransportError> {
        Err(cellrix_transport::TransportError::NotImplemented(
            "slice transport has no actions".into(),
        ))
    }
}


/// CPPC v2.2.0 接口 1 · **产品二进制**上行入口（2026-12-03 授权）。
///
/// 登记：既有子命令 `action` 的**参数分支**（未新增子命令 / 端口 / route / 常驻进程 ⇒ 面计数不变）。
///
/// 《调用契约》：
///   · 输入：一个 JSON（`PhysicalIntent` 单条或数组）；`deny_unknown_fields` ⇒ 未知键即解析失败。
///   · 时间：**必须由调用方给**（`--intent-time`）；本函数**从不读钟**（`VISION:442` 注入时钟纪律）。
///   · 写入：只在确认门放行后 append 一行；同参重复不写第二行（幂等）。
///   · 输出：每条的 `id`（`period#seq`）、`appended`、`route_priority`、`interpretation`、`degradation`。
fn apply_intent_file(
    path: &std::path::Path,
    stream: Option<&std::path::Path>,
    period: Option<&str>,
    time: Option<&str>,
    confirm: Option<&str>,
) -> anyhow::Result<()> {
    let time = time.ok_or_else(|| {
        anyhow::anyhow!("--intent-time 必填：事件流的时间只能由调用方注入，CLI 不读钟")
    })?;
    let period = period.ok_or_else(|| anyhow::anyhow!("--intent-period 必填：行地址以 period 开头"))?;
    let out = stream
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::env::temp_dir().join("cellrix-intents.jsonl"));

    let raw = std::fs::read_to_string(path)
        .map_err(|e| anyhow::anyhow!("读不到 intent JSON（{}）：{e}", path.display()))?;
    let v: serde_json::Value = serde_json::from_str(&raw)?;
    let items = match &v {
        serde_json::Value::Array(a) => a.clone(),
        other => vec![other.clone()],
    };

    /* 确认门：CLI 调用即"人已确认"（**真人确认 UI 未做** —— 具名）。
     * `--intent-confirm reject:<理由>` 让"门能拒"这件事在产品路径上可判定：
     * 拒绝带 `gate:"confirm"` 与理由，且**一行都不写**。 */
    /* 三态（件丙 C 硬要求）：`accept`（默认 allow）· `reject:<理由>` · **`cancel`**。
     * cancel 与 reject **必须可区分**：前者是"人改主意了"，后者是"门拒了这次意图"；
     * 两者都不落行，但退回的 `gate` 不同（`cancel` vs `confirm`），不得混用空理由判据。 */
    enum CliGate<'a> {
        Allow,
        Reject(&'a str),
        Cancel,
    }
    impl cellrix_protocol::physical_intent::ConfirmGate for CliGate<'_> {
        fn confirm(
            &self,
            _i: &cellrix_protocol::physical_intent::PhysicalIntent,
        ) -> Result<(), cellrix_protocol::physical_intent::Refusal> {
            match self {
                CliGate::Allow => Ok(()),
                CliGate::Cancel => Err(cellrix_protocol::physical_intent::Refusal {
                    gate: "cancel".into(),
                    reason: "已取消（cancel）：人撤回，未落行".into(),
                }),
                CliGate::Reject(why) => Err(cellrix_protocol::physical_intent::Refusal {
                    gate: "confirm".into(),
                    reason: (*why).into(),
                }),
            }
        }
    }
    let gate = match confirm {
        None | Some("allow") => CliGate::Allow,
        Some("cancel") => CliGate::Cancel,
        Some(spec) => match spec.strip_prefix("reject:") {
            // 空理由 = 静默丢弃的同义词（库层头注同句）⇒ 必须具名拒，不许写空 reason。
            Some(why) if why.trim().is_empty() => anyhow::bail!(
                "--intent-confirm reject: 的理由不得为空（空理由的拒绝与静默丢弃同义）：{spec:?}"
            ),
            Some(why) => CliGate::Reject(why),
            None => anyhow::bail!("--intent-confirm 只接受 allow / cancel / reject:<理由>，实得：{spec:?}"),
        },
    };
    let mut applied = 0usize;
    let mut idempotent = 0usize;
    for item in items {
        /* Q1（2026-12-03）：域字段名为 `direction`（`kind` 已指事件类型）。带 `direction` 的载荷先按域判定 —— `outbound` 是逻辑侧下发，
         * 走上行入口一律具名拒（库层同判据）。缺省 = 未声明，按旧行为继续。
         * 域解决的是**方向**，类型（物理意图 / 图像意图）仍按 `image_ref` 是否存在区分；
         * 两型同名反向的风险由此被域挡住，这一步的残留已在回执里具名。 */
        if let Some(k) = item.get("direction").and_then(|v| v.as_str()) {
            if k == "outbound" {
                anyhow::bail!("拒绝[domain]: 上行入口只收 inbound：outbound 是逻辑侧下发，不经本入口");
            }
        }
        if item.get("image_ref").is_some() {
            let img: cellrix_protocol::physical_intent::ImageIntent = serde_json::from_value(item)
                .map_err(|e| anyhow::anyhow!("image intent 解析失败（未知键或不合法字段 ⇒ 具名拒绝）：{e}"))?;
            let r = cellrix_protocol::physical_intent::apply_image(&out, period, time, &img)
                .map_err(|e| anyhow::anyhow!("拒绝[{}]: {}", e.gate, e.reason))?;
            if r.appended { applied += 1 } else { idempotent += 1 }
            println!("id={} appended={} interpretation={}", r.id, r.appended, r.interpretation);
            continue;
        }
        let intent: cellrix_protocol::physical_intent::PhysicalIntent = serde_json::from_value(item)
            .map_err(|e| {
                anyhow::anyhow!("intent 解析失败（未知键或不合法字段 ⇒ 具名拒绝）：{e}")
            })?;
        let r = cellrix_protocol::physical_intent::apply(&out, period, time, &intent, &gate)
            .map_err(|e| anyhow::anyhow!("拒绝[{}]: {}", e.gate, e.reason))?;
        if r.appended {
            applied += 1;
        } else {
            idempotent += 1;
        }
        println!(
            "id={} appended={} route_priority={} interpretation={} degradation={}",
            r.id,
            r.appended,
            r.route_priority,
            r.interpretation,
            cellrix_protocol::physical_intent::degradation(&intent).unwrap_or("-")
        );
    }
    println!("stream={} applied={} idempotent={}", out.display(), applied, idempotent);
    Ok(())
}


/// CPPC 闭环 · **展示层读 intent 事件流**（2026-12-03，沿用 `CONVERGENCE:123` 重裁注的允许项）。
///
/// 登记：既有子命令 `snapshot` 的**参数分支**（`--intent-stream`），面计数不变。
///
/// 三件事刻意不做：
///   · **不读钟**：行里的 `time` 是调用方注入的，展示侧不补、不改（`VISION:442` 分轴）。
///   · **不新造展示逻辑**：行投影复用库层 `project()`，格子/两 painter/hash 复用 `cellrix_ui`。
///   · **不改库层签名**：`physical_intent.rs` 本件一个字节不动。
/// 把 **AG-UI 事件行**渲染成静态页里的一节「证轨」（2026-12-06）。
///
/// 判据要能回答的三件事，全部来自事件行本身（不重算、不猜）：
///   ① 这轮**收尾了没有**（`RUN_FINISHED` 有/无）；② 跑了哪些工具（`TOOL_CALL_START`/`END`）；
///   ③ 两者都只作页码上的字，**不启服务、不开端口**（面计数 0）。
fn append_agui_section(agui: &std::path::Path, html: &std::path::Path) -> anyhow::Result<()> {
    let text = std::fs::read_to_string(agui)?;
    let (mut started, mut finished) = (false, false);
    let mut tools: Vec<(String, Option<bool>)> = Vec::new();
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        match v.get("type").and_then(|t| t.as_str()).unwrap_or("") {
            "RUN_STARTED" => started = true,
            "RUN_FINISHED" => finished = true,
            "TOOL_CALL_START" => {
                let id = v.get("toolCallId").or_else(|| v.get("tool_call_id"))
                    .and_then(|x| x.as_str()).unwrap_or("?").to_string();
                tools.push((id, None));
            }
            "TOOL_CALL_END" | "TOOL_CALL_RESULT" => {
                let id = v.get("toolCallId").or_else(|| v.get("tool_call_id"))
                    .and_then(|x| x.as_str()).unwrap_or("?").to_string();
                if let Some(t) = tools.iter_mut().find(|t| t.0 == id && t.1.is_none()) {
                    t.1 = Some(true);
                } else {
                    tools.push((id, Some(true)));
                }
            }
            _ => {}
        }
    }
    let state = if !started {
        "未开始".to_string()
    } else if finished {
        "finished".to_string()
    } else {
        "started（未收尾）".to_string()
    };
    let rows: String = tools
        .iter()
        .map(|(id, done)| format!("<li><code>{}</code> · {}</li>", id, if done.is_some() { "ended" } else { "running" }))
        .collect();
    let section = format!(
        "<div id=agui><h2>证轨（AG-UI 事件行）</h2><div>run: <span class=k>{state}</span></div><ul>{rows}</ul></div>"
    );
    let mut page = std::fs::read_to_string(html)?;
    page.push_str(&section);
    std::fs::write(html, page)?;
    Ok(())
}

fn print_intent_stream(
    path: &std::path::Path,
    width: u16,
    height: u16,
    clock: Option<u64>,
    html_out: Option<&std::path::Path>,
) -> anyhow::Result<()> {
    /* 时钟**只经既有显式注入口**进来（`--slice-clock` → `project(clock)`）：
     * 展示侧自己不读钟、不补时间；这与 `VISION:442` 的生产渲染管线是两条轴。 */
    let core = cellrix_protocol::physical_intent::project(path, clock);
    let h = height.max((core.len() + 1) as u16);
    let a = paint_a(&core, width as usize, h as usize);
    let b = paint_b(&core, width as usize, h as usize);
    println!("=== Intent stream ===");
    println!("Source: {}", path.display());
    println!("Rows: {}", core.len());
    println!("Grid: {}x{}", width, h);
    println!("grid_hash(paint_a) = {:#018x}", grid_hash(&a));
    println!("grid_hash(paint_b) = {:#018x}", grid_hash(&b));
    println!("two_painters_agree = {}", a == b);
    /* T8④（2026-12-04 M2.2）：**仅凭 semantic 就能说清「画了什么形状、在哪画」**。
     * 数据本就在事件行的 `data.value` 里（`apply_image` 写的是 shape/label/bbox），
     * 这里只是把它**读出来给人看**：不改行形状、不新增字段、不碰存储层。 */
    let mut described = 0usize;
    if let Ok(text) = std::fs::read_to_string(path) {
        for line in text.lines() {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
            if v.get("type").and_then(|t| t.as_str()) != Some("intent/applied") {
                continue;
            }
            let data = v.get("data").cloned().unwrap_or_default();
            if data.get("action").and_then(|a| a.as_str()) != Some("IMAGE") {
                continue;
            }
            let value = data.get("value").cloned().unwrap_or_default();
            /* 行里的 `value` 还带 `image_ref`（`Semantic` 是 `deny_unknown_fields`）⇒
             * 只挑 semantic 的三个字段重建，不整包反序列化。 */
            let sem = (|| {
                let shape = value.get("shape")?.as_str()?.to_string();
                let label = value.get("label").and_then(|v| v.as_str()).map(str::to_string);
                let arr = value.get("bbox")?.as_array()?;
                if arr.len() != 4 {
                    return None;
                }
                let mut bbox = [0f64; 4];
                for (i, v) in arr.iter().enumerate() {
                    bbox[i] = v.as_f64()?;
                }
                Some(cellrix_protocol::physical_intent::Semantic { shape, label, bbox })
            })();
            if let Some(sem) = sem {
                if described == 0 {
                    println!("\n=== Semantic (image intent) ===");
                }
                println!("  {} · {}", data.get("source").and_then(|s| s.as_str()).unwrap_or("-"),
                    cellrix_protocol::physical_intent::describe(&sem));
                described += 1;
            }
        }
    }
    println!("\n=== Addressable (row) ===");
    for (i, line) in core.iter().enumerate() {
        let addr = line.split(' ').next().unwrap_or("");
        println!("  row={} addr={} ok={}", i + 1, addr, a[i].iter().take(addr.chars().count()).collect::<String>() == addr);
    }
    if let Some(out) = html_out {
        let esc = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let mut cells = String::new();
        for (i, row) in a.iter().enumerate() {
            let text: String = row.iter().collect();
            cells.push_str(&format!("<div class=\"r\"><b>{:03}</b>{}</div>\n", i + 1, esc(&text)));
        }
        let page = format!(
            "<!doctype html><meta charset=utf-8><title>Cellrix · intents</title>\
<style>body{{background:#0b0f14;color:#cfe3ff;font:12px/1.35 ui-monospace,Menlo,monospace;margin:0;padding:16px}}\
h1{{font-size:14px;color:#7fd3ff;margin:0 0 8px}}.r{{white-space:pre}}.r b{{color:#5b6b82;margin-right:6px}}\
.k{{color:#8ef0a8}}</style><h1>intent 事件流 → grid（展示层读事实层，未在 JS 重算）</h1>\
<div id=g>{cells}</div><div>rows={rows} · grid={w}x{h}</div>\
<div>grid_hash(paint_a)=<span class=k>{ha:#018x}</span> · (paint_b)=<span class=k>{hb:#018x}</span> · agree={agree}</div>",
            rows = core.len(),
            w = width,
            h = h,
            ha = grid_hash(&a),
            hb = grid_hash(&b),
            agree = a == b,
            cells = cells
        );
        std::fs::write(out, &page).map_err(|e| anyhow::anyhow!("写 HTML 失败：{e}"))?;
        println!("\nHTML: {} ({} B)", out.display(), page.len());
    }
    Ok(())
}

#[derive(Parser)]
#[command(name = "cellrix-cli")]
#[command(about = "Debug tool for Cellrix pipeline", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

/* 格 B（件寅）：轮询周期外置为常量，禁魔法值；两条 poller **默认关**，
 * 只有显式 `--enable-pollers` 才 spawn（回退开启 ⇒ 仍能取到一次）。 */
const COCKPIT_POLL_SECS: u64 = 2;
const PROVE_TRACK_POLL_SECS: u64 = 3;

#[derive(Subcommand)]
enum Command {
    /// Run the full interactive Terminal UI (TUI) with Agent loop
    Run {
        #[arg(short, long)]
        mode: TransportMode,
        #[arg(long, help = "Command to execute for stdio mode")]
        exec: Option<String>,
        #[arg(long, help = "UDS socket path")]
        socket: Option<PathBuf>,
        #[arg(long, help = "Anaphase snapshot endpoint (e.g. http://127.0.0.1:28330) to enable the cockpit")]
        anaphase_endpoint: Option<String>,
        #[arg(long, help = "Tuck governance gateway base (e.g. http://127.0.0.1:60052) to enable the ProveTrack imprint panel")]
        tuck_endpoint: Option<String>,
        #[arg(long, help = "Tuck identity credential (Bearer) for /v1/audit — never the upstream secret")]
        tuck_key: Option<String>,
        #[arg(long, help = "Render a session slice JSON (GET /v1/sessions?root= 的产出) in this TUI instead of connecting to an agent")]
        slice_file: Option<PathBuf>,
        #[arg(long, help = "TUI 确认落点：事件流路径（与 --intent-period/--intent-time 同时给才生效）")]
        intent_stream: Option<PathBuf>,
        #[arg(long, help = "TUI 确认落点：period id（行地址前缀）")]
        intent_period: Option<String>,
        #[arg(long, help = "TUI 确认落点：显式时间（必填，CLI 不读钟）")]
        intent_time: Option<String>,
        /// 模式事件的落点（**显式注入**；缺省 ⇒ 不写）。形状与 `--intent-stream` 同一套：
        /// path 由调用方给，`period`/`time` 必须同时给（CLI 不读钟）。
        #[arg(long)]
        mode_stream: Option<PathBuf>,
        #[arg(long, help = "TUI 确认门：allow（默认）/ cancel / reject:<理由>")]
        intent_confirm: Option<String>,
        #[arg(long, default_value_t = 200, help = "ProveTrack poll window: newest N chain entries per fetch (CLI contract default)")]
        tuck_limit: usize,
        #[arg(long, default_value_t = false, help = "Spawn the two background pollers (default OFF; --anaphase-endpoint / --tuck-endpoint alone no longer start tasks)")]
        enable_pollers: bool,
    },
    /// One-shot: fetch the Tuck audit imprint once, print JSON to stdout, exit.
    /// Reuses the existing `GET /v1/audit` client; no TUI, no polling thread.
    Audit {
        #[arg(long, help = "Tuck governance gateway base (e.g. http://127.0.0.1:60052)")]
        tuck_endpoint: String,
        #[arg(long, default_value = "", help = "Bearer credential for /v1/audit")]
        tuck_key: String,
        #[arg(long, default_value_t = 200, help = "Newest N chain entries")]
        limit: usize,
    },
    /// Test manifest fetch (via connect)
    Manifest {
        #[arg(short, long)]
        mode: TransportMode,
        #[arg(long, help = "Command to execute for stdio mode")]
        exec: Option<String>,
        #[arg(long, help = "UDS socket path")]
        socket: Option<PathBuf>,
    },
    /// Test snapshot fetch and layout (via connect)
    Snapshot {
        #[arg(short, long)]
        mode: TransportMode,
        #[arg(long, help = "Command to execute for stdio mode")]
        exec: Option<String>,
        #[arg(long, help = "UDS socket path")]
        socket: Option<PathBuf>,
        #[arg(long, default_value = "80", help = "Terminal width for layout")]
        width: u16,
        #[arg(long, default_value = "24", help = "Terminal height for layout")]
        height: u16,
        #[arg(long, help = "Read a session slice JSON (GET /v1/sessions?root= 的产出) instead of connecting; renders it through the display projection")]
        slice_file: Option<PathBuf>,
        #[arg(long, help = "Debug: let a clock into the painter (proves the render-purity criterion can go red)")]
        slice_clock: Option<u64>,
        #[arg(long, help = "Also write a self-contained HTML page rendering the same grid (no server, no port)")]
        html: Option<PathBuf>,
        #[arg(long, help = "Render a fact-layer intent stream (intent/applied rows) in the display path instead of a slice")]
        intent_stream: Option<PathBuf>,
        /// 可选的 **AG-UI JSONL**（`anaphase --bin agui` 的产出）：给出时静态页多一节「生命周期 + 工具轨迹」；不启服务、不开端口。
        #[arg(long)]
        agui: Option<PathBuf>,
    },
    /// **本机只读界面（半成品）**：起一个只绑回环、无鉴权、无写操作的 HTTP 面，
    /// 页面每 `--refresh-ms` 重取一次同一份投影（`GET /` 页面 · `GET /state` 文本）。
    /// 跨机可达必须先有鉴权口径（属 ②）⇒ `--bind` 只接受回环地址。
    Serve {
        #[arg(short, long)]
        mode: TransportMode,
        #[arg(long, help = "Command to execute for stdio mode")]
        exec: Option<String>,
        #[arg(long, help = "UDS socket path")]
        socket: Option<PathBuf>,
        #[arg(long, default_value = "127.0.0.1:50062", help = "只允许回环地址")]
        bind: String,
        #[arg(long, default_value = "1000", help = "页面重取间隔（毫秒）")]
        refresh_ms: u64,
        #[arg(long, default_value = "ctrl-enter", value_parser = ["ctrl-enter", "enter"], help = "发送快捷键：ctrl-enter（默认，也接受 Cmd+Enter）或 enter")]
        send_key: String,
        #[arg(long, default_value = "100", help = "计算布局用的宽度（读数里的 w=）")]
        width: u16,
        #[arg(long, default_value = "30", help = "计算布局用的高度（读数里的 h=）")]
        height: u16,
        #[arg(long, help = "Anaphase HTTP base for lazy session-turn fetch (default: from ANAPHASE_CONFIG cap_http_port)")]
        anaphase_endpoint: Option<String>,
    },
    /// Test action sending (via connect then send_action)
    Action {
        #[arg(short, long)]
        mode: TransportMode,
        #[arg(long, help = "Command to execute for stdio mode")]
        exec: Option<String>,
        #[arg(long, help = "UDS socket path")]
        socket: Option<PathBuf>,
        #[arg(long, help = "Action ID (required unless --intent-file is used)")]
        action_id: Option<String>,
        #[arg(long, help = "Parameters as JSON string (required unless --intent-file is used)")]
        params: Option<String>,
        #[arg(long, help = "Optional view hash (hex)")]
        view_hash: Option<String>,
        #[arg(long, help = "Append a PhysicalIntent JSON file to the fact-layer event stream instead of connecting (CPPC interface 1)")]
        intent_file: Option<PathBuf>,
        #[arg(long, help = "Event-stream path for --intent-file (append-only)")]
        intent_stream: Option<PathBuf>,
        #[arg(long, help = "Period id for --intent-file (the address prefix)")]
        intent_period: Option<String>,
        #[arg(long, help = "Explicit event time (RFC3339). Required: the CLI never reads the clock for the event stream")]
        intent_time: Option<String>,
        #[arg(long, help = "Confirmation gate: `allow` (default) or `reject:<reason>` — a rejection is named and writes nothing")]
        intent_confirm: Option<String>,
    },
}

#[derive(clap::ValueEnum, Clone, Debug)]
enum TransportMode {
    Stdio,
    Uds,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::Audit { tuck_endpoint, tuck_key, limit } => {
            // 一次性出口：复用既有客户端与既有 GET /v1/audit 边，只加 stdout 出口。
            use cellrix_transport::tuck_audit_client::{AuditQuery, TuckAuditClient, TuckAuditFetcher};
            let client = TuckAuditClient::new(tuck_endpoint, tuck_key);
            let q = AuditQuery { trace_id: None, kind: None, action: None, limit: Some(limit) };
            let got = client.fetch(&q).await.map_err(|e| {
                /* 失败信息要**能指向下一步怎么起服务**（2026-12-04）：
                 * 以前只有一句 `audit fetch failed: …`，读的人只知道失败、不知道 Tuck 该从哪起。
                 * 正本不复制命令，只给指针 —— 命令写在这里就会与真本分叉。 */
                anyhow::anyhow!(
                    "audit fetch failed: {e:?}\n\
                     （需要活着的 Tuck 网关。启动顺序的正本：\
                     ../helix-mind/docs/helixECO/ECOSYSTEM.md「启动顺序（2026-12-04 全链实测）」；\
                     端口 SSOT：../helix-mind/docs/helixECO/canon/ports.json）"
                )
            })?;
            println!("{}", serde_json::to_string(&got)?);
        }
        Command::Run { mode, exec, socket, anaphase_endpoint, tuck_endpoint, tuck_key, tuck_limit, mode_stream, enable_pollers, slice_file, intent_stream, intent_period, intent_time, intent_confirm } => {
            let transport: Box<dyn CapTransport> = match slice_file {
                Some(path) => Box::new(SliceTransport::new(&path)?),
                None => create_transport(mode, exec, socket, UdsRole::Server).await?,
            };
            let mut app = App::new(transport).await?;
            app.set_anaphase_endpoint(anaphase_endpoint.clone());
            /* 格 B：确认落点**显式注入**（不读 env、不读钟）。三件必须同时给；
             * 缺一就报错而不是悄悄不落行 —— 静默不落行与"确认了"无法区分。 */
            // 供模式事件复用（`--intent-*` 被 move 进 intent_sink 之前先留一份）
            let mode_period = intent_period.clone();
            let mode_time = intent_time.clone();
            if let Some(stream) = intent_stream {
                let period = intent_period.ok_or_else(|| anyhow::anyhow!("--intent-period 与 --intent-stream 必须同时给"))?;
                let time = intent_time.ok_or_else(|| anyhow::anyhow!("--intent-time 必填：事件流的时间只能由调用方注入，TUI 不读钟"))?;
                app.set_intent_sink(Some((stream, period, time, intent_confirm)));
            } else if (intent_period.is_some() || intent_time.is_some()) && mode_stream.is_none() {
                /* `--intent-*` 也可以只服务于 `--mode-stream`（模式行同样需要 period/time）
                 * ⇒ 只有在**两个流都没给**时才算"孤立参数"。 */
                anyhow::bail!("--intent-period / --intent-time 必须与 --intent-stream 或 --mode-stream 一起给");
            }
            /* 模式事件：**同一套形状**（调用方注入 path/period/time）。
             * 注意 period/time 与 `--intent-*` 共用：两类事件因此落在**同一个 period_id** 下
             * （可 join 成全貌），但**各自分配自己类型的 seq**（`mode_event::next_mode_seq` 按 max+1）。 */
            if let Some(stream) = mode_stream {
                let period = mode_period.clone().ok_or_else(|| {
                    anyhow::anyhow!("--mode-stream 需要 --intent-period：模式行必须落在同一 period 下")
                })?;
                let time = mode_time.clone().ok_or_else(|| {
                    anyhow::anyhow!("--mode-stream 需要 --intent-time：事件时间只能由调用方注入")
                })?;
                app.set_mode_sink(Some((stream, period, time)));
            }
            // 格 B：默认 0 个后台任务；`--enable-pollers` 才回退到旧的两条 interval。
            if enable_pollers {
                // Candidate G: attach the cockpit poller when an endpoint is given.
                if let Some(ep) = anaphase_endpoint.as_deref().filter(|s| !s.is_empty()) {
                    app.anaphase_configured = true;
                    /* 组件健康（tentacle / mind / flowmodus …）走**同一个** anaphase 端点，
                     * 一次拉取；灯只显示真正报上来的（没报=不出现，灰的排最后）。 */
                    {
                        let client = std::sync::Arc::new(
                            cellrix_transport::anaphase_client::HttpAnaphaseClient::new(ep),
                        );
                        let app_health = app.health_handle();
                        tokio::spawn(async move {
                            use cellrix_transport::anaphase_client::AnaphaseClient as _;
                            let mut tick = tokio::time::interval(std::time::Duration::from_secs(COCKPIT_POLL_SECS));
                            loop {
                                tick.tick().await;
                                if let Ok(checks) = client.health_checks().await {
                                    let now: Vec<(String, bool)> = checks.into_iter().map(|(n, ok, _)| (n, ok)).collect();
                                    if app_health.send(now).await.is_err() {
                                        break;
                                    }
                                }
                            }
                        });
                    }
                    app.attach_cockpit(
                        std::sync::Arc::new(cellrix_transport::anaphase_client::HttpAnaphaseClient::new(ep)),
                        std::time::Duration::from_secs(COCKPIT_POLL_SECS),
                    );
                }
                // ProveTrack: attach the audit poller when the gateway is given.
                // The key has no default — the gateway is fail-closed; without
                // a credential the panel simply shows the gateway error.
                if let Some(ep) = tuck_endpoint.as_deref().filter(|s| !s.is_empty()) {
                    let key = tuck_key.clone().unwrap_or_default();
                    let client = std::sync::Arc::new(
                        cellrix_transport::tuck_audit_client::TuckAuditClient::new(ep, key),
                    );
                    app.tuck_configured = true;
                    app.attach_prove_track(client, std::time::Duration::from_secs(PROVE_TRACK_POLL_SECS), tuck_limit);
                }
            }
            if let Err(e) = app.run().await {
                match e {
                    cellrix_ui::UiError::NormalExit => {
                    }
                    other => return Err(other.into()),
                }
            }
        }
        Command::Manifest { mode, exec, socket } => {
            let mut transport = create_transport(mode, exec, socket, UdsRole::Client).await?;
            let (manifest, _stream) = transport.connect().await?;
            println!("{:#?}", manifest);
        }
        Command::Serve { mode, exec, socket, bind, refresh_ms, send_key, width, height, anaphase_endpoint } => {
            serve::serve(mode, exec, socket, &bind, refresh_ms, width, height, anaphase_endpoint, send_key).await?;
            return Ok(());
        }
        Command::Snapshot { mode, exec, socket, width, height, slice_file, slice_clock, html, intent_stream, agui } => {
            if let Some(path) = intent_stream {
                print_intent_stream(&path, width, height, slice_clock, html.as_deref())?;
                return Ok(());
            }
            if let Some(path) = slice_file {
                print_slice_snapshot(&path, width, height, slice_clock, html.as_deref())?;
                if let (Some(a), Some(h)) = (agui.as_deref(), html.as_deref()) {
                    append_agui_section(a, h)?;
                }
                return Ok(());
            }
            let mut transport = create_transport(mode, exec, socket, UdsRole::Client).await?;
            let (manifest, mut stream) = transport.connect().await?;

            let snapshot = loop {
                match stream.next().await {
                    Some(Ok(AgentEvent::Snapshot(snap))) => break snap,
                    Some(Ok(_)) => continue,
                    Some(Err(e)) => anyhow::bail!("Stream error: {}", e),
                    None => anyhow::bail!("Stream ended before snapshot"),
                }
            };

            println!("=== Snapshot ===");
            println!("Status: {}", snapshot.status());
            println!("Epoch: {}", snapshot.epoch_time());
            println!("Nodes: {}", snapshot.semantic_tree().len());

            // Run layout engine with explicit Config Injection to prevent hardcoding
            let mut layout_engine = LayoutEngine::new();
            let req = LayoutRequest {
                snapshot: snapshot.clone(),
                /* **manifest 必须传**（2026-12-06 实测）：漏传时引擎只能走隐式三槽，
                 * 于是"离屏快照"看到的布局**不是 TUI 看到的布局** —— 声明过的 grid 在这一路上
                 * 从未生效，而 M-5 的"无界面判定"正是靠这条路。 */
                manifest: Some(manifest.clone()),
                terminal_width: width,
                terminal_height: height,
                zen_focus_node_id: None,
                active_overrides: HashMap::new(),
                config: LayoutConfig::default(), // Config injected natively!
            };
            let layout_output = layout_engine.compute(&req)?;
            println!("\n=== Layout ===");
            for (node_id, rect) in &layout_output.node_rects {
                println!("  {} -> x={}, y={}, w={}, h={}", node_id, rect.x, rect.y, rect.width, rect.height);
            }
            println!("\nSlot active nodes:");
            for (slot_id, active) in &layout_output.active_node_per_slot {
                println!("  {}: {}", slot_id, active);
            }

            /* **读数与 TUI 同源**（2026-12-11）：候选集用 `cellrix_ui::app::writers::focusable_ids`
             * （类型可聚焦 + 本帧会出现），决议用同一个 `resolve_focus`。
             * 过去这里 `rebuild(全节点)` ⇒ 会把被 `when` 挡下的节点报成焦点。 */
            let mut focus = FocusManager::new();
            let (node_ids, target) = cellrix_ui::app::writers::focus_decision(&snapshot, None);
            focus.rebuild(node_ids, target.as_deref());
            if let Some(focused) = focus.current_focus() {
                println!("\nFocus: {}", focused);
            }
        }
        Command::Action { mode, exec, socket, action_id, params, view_hash, intent_file, intent_stream, intent_period, intent_time, intent_confirm } => {
            if let Some(path) = intent_file {
                apply_intent_file(
                    &path,
                    intent_stream.as_deref(),
                    intent_period.as_deref(),
                    intent_time.as_deref(),
                    intent_confirm.as_deref(),
                )?;
                return Ok(());
            }
            let action_id = action_id.ok_or_else(|| anyhow::anyhow!("--action-id 必填（未使用 --intent-file）"))?;
            let params = params.ok_or_else(|| anyhow::anyhow!("--params 必填（未使用 --intent-file）"))?;
            let mut transport = create_transport(mode, exec, socket, UdsRole::Client).await?;
            let (_manifest, _stream) = transport.connect().await?;

            let params_value: serde_json::Value = serde_json::from_str(&params)?;
            let view_hash_bytes = if let Some(hash_hex) = view_hash {
                let bytes = hex::decode(&hash_hex)
                    .map_err(|e| anyhow::anyhow!("Invalid hex for view_hash: {}", e))?;
                if bytes.len() != 32 {
                    anyhow::bail!("view_hash must be 32 bytes");
                }
                let mut arr = [0u8; 32];
                arr.copy_from_slice(&bytes);
                Some(ViewHash(arr))
            } else {
                None
            };
            let action = ActionRequest {
                action_id,
                parameters: params_value,
                view_hash: view_hash_bytes,
            };
            let response = transport.send_action(action).await?;
            println!("{:#?}", response);
        }
    }
    Ok(())
}

async fn create_transport(
    mode: TransportMode,
    exec: Option<String>,
    socket: Option<PathBuf>,
    role: UdsRole,
) -> Result<Box<dyn CapTransport>, anyhow::Error> {
    match mode {
        TransportMode::Stdio => {
            let cmdline = exec.ok_or_else(|| anyhow::anyhow!("--exec required for stdio mode"))?;
            // Split the exec line shell-style so `--exec "agent --flag"` works
            // (the program path may carry its own args; transport-level flags
            // are appended by the launcher, never by the user).
            let words = shell_words::split(&cmdline)
                .map_err(|e| anyhow::anyhow!("invalid --exec: {e}"))?;
            let (cmd, args) = words
                .split_first()
                .ok_or_else(|| anyhow::anyhow!("--exec is empty"))?;
            let mut args: Vec<String> = args.to_vec();
            args.extend(vec!["--mode".into(), "stdio".into()]);
            let transport = StdioTransport::new(cmd, &args).await?;
            Ok(Box::new(transport))
        }
        TransportMode::Uds => {
            let path = socket.ok_or_else(|| anyhow::anyhow!("--socket required for uds mode"))?;
            let transport = match role {
                UdsRole::Server => UdsTransport::new_server(path).await?,
                UdsRole::Client => {
                    UdsTransport::new_client(path).await?
                }
            };
            Ok(Box::new(transport))
        }
    }
}

#[cfg(test)]
mod slice_content_shape_tests {
    use super::*;

    /// **slice 造的文本节点必须符合 `TextPanel` 的取数契约**（`content["text"]`）。
    /// 现场（2026-12-04）：slice 把内容直接塞成 JSON 字符串 ⇒ 面板 `.get("text")` 取不到
    /// ⇒ 静默退回节点标题，正文**一个字都不显示**，而网格 hash 照样绿。
    /// 中文尤甚：人想选的就是正文，屏幕上根本没有。
    #[test]
    fn a_slice_text_node_carries_its_body_under_the_text_key() {
        let dir = std::env::temp_dir().join("cellrix-slice-shape");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("cjk.json");
        std::fs::write(
            &path,
            r#"[{"period_id":"p-cjk","job_id":"中文作业","first_ts":"00:01","last_ts":"00:09","count":7}]"#,
        )
        .unwrap();

        let t = SliceTransport::new(&path).expect("slice 解析");
        let node = t
            .snap
            .semantic_tree()
            .iter()
            .find(|n| n.id() == "p-cjk")
            .expect("period 节点必须在");

        let body = node.content().get("text").and_then(|v| v.as_str());
        assert!(
            body.is_some(),
            "正文必须放在 content[\"text\"]（否则 TextPanel 回退到 label，屏上什么都不显示）：{:?}",
            node.content()
        );
        let body = body.unwrap();
        assert!(body.contains("中文作业"), "正文里必须带作业名：{body:?}");
        assert!(body.contains("7 events"), "正文里必须带事件数：{body:?}");
    }
}

#[cfg(test)]
mod slice_single_source_tests {
    use super::*;

    /// 同一份 JSON，**两个子命令必须得到同一个节点**（以前各抄一份，标题字段都不一样）。
    /// 现在只有一个构造点 ⇒ 这条测试就是它的栓。
    #[test]
    fn one_slice_element_yields_one_canonical_node() {
        let e = serde_json::json!({
            "period_id": "p-cjk", "job_id": "中文作业",
            "first_ts": "00:01", "last_ts": "00:09", "count": 7
        });
        let n = slice_period_node("p-cjk", &e);
        assert_eq!(n.id(), "p-cjk", "id 用于寻址，必须是 period_id");
        assert_eq!(n.label(), "中文作业", "标题取 job_id（人能认的名字）");
        let body = n.content().get("text").and_then(|v| v.as_str()).expect("content[\"text\"]");
        assert!(body.starts_with("p-cjk -> 中文作业"), "正文同时带 period 与 job：{body:?}");
        assert!(body.ends_with("· 7 events"), "正文带事件数：{body:?}");
    }
}
