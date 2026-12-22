//! **本机只读界面（半成品）的三条硬约束**（2026-12-12 · owner 要"先看到界面"）。
//!
//! 半成品可以简陋，但不许含糊：
//!   ① **只绑回环**：`--bind 0.0.0.0:...` 必须被**拒**（跨机可达就得先有鉴权，属 ②）；
//!   ② **只读**：只有 `GET /` 与 `GET /state`；其它路径 404，**没有**任何写操作；
//!   ③ **同一份投影**：`/state` 的行 == `cellrix_ui::rows(&snapshot)`（页面不在前端重算投影）；
//!      且 agent 连不上时**具名** `UNREACHABLE`，不显示伪造内容。
//!
//! 面计数：本文件配套改动是 `tools/surface-count.js` 期望值 `[5,19,4,0] → [6,19,4,1]`（同批）。

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// 起一个面并把**真实端口**读回来（用 `:0` 让内核分配 ⇒ 并行跑/残留监听都不会抢端口）。
mod common;

/// **一定会被杀掉的子进程**（2026-12-12 CI 实测）：用裸 `Child` 时，断言先失败就漏杀，
/// 残留的 `serve` 会继续吃 CPU/端口，把**别的** pty 用例（3 秒窗口）挤到超时。
/// 这类"我的测试把别人的测试弄红"的耦合必须用结构消灭。
struct KillOnDrop(Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn_serve(bind: &str) -> (KillOnDrop, u16, String) {
    spawn_serve_with(bind, &[])
}

/// **清残留前置**（2026-12-16 · 批 2 · I.79 的观察落成前置）：
/// 前几次被 kill 的测试运行会留下 `cellrix-cli serve` **孤儿**（ppid == 1；`KillOnDrop` 只在正常 drop 跑）。
/// 只杀**孤儿** ⇒ 不碰本次运行里并行测试自己的 children。零产品行为改动。
fn reap_orphan_serve() {
    /* **匹配范围收窄**（2026-12-16 · YB）：只认**本仓产物**的绝对路径 + ` serve`，
     * 不做全局按名匹配（避免跨会话/跨工作树误杀）；`ppid == 1` 过滤保留（不碰本次并行测试的 children）。 */
    let pat = format!("{} serve", env!("CARGO_BIN_EXE_cellrix-cli"));
    let Ok(out) = Command::new("pgrep").args(["-f", &pat]).output() else { return };
    for pid in String::from_utf8_lossy(&out.stdout).split_whitespace() {
        let ppid = Command::new("ps").args(["-o", "ppid=", "-p", pid]).output().ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
        if ppid == "1" {
            let _ = Command::new("kill").args(["-9", pid]).status();
            eprintln!("[reap] 清掉孤儿 serve 子进程 pid={pid}");
        }
    }
}

fn spawn_serve_with(bind: &str, extra: &[&str]) -> (KillOnDrop, u16, String) {
    reap_orphan_serve();
    let bin = env!("CARGO_BIN_EXE_cellrix-cli");
    /* **必须用 `fresh_binary`**（2026-12-12 第四次踩）：`cargo test -p cellrix-cli` 不重建 `mock-agent`，
     * 于是改完夹具跑测试用的还是旧二进制 —— 我的"夹具不自报身份"变异因此报绿。 */
    let agent = common::fresh_binary("mock-agent");
    let mut child = Command::new(bin)
        .args([
            "serve",
            "--mode",
            "stdio",
            "--exec",
            agent.to_string_lossy().as_ref(),
            "--bind",
            bind,
            "--refresh-ms",
            "500",
        ])
        .args(extra)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn serve");
    let mut line = String::new();
    let mut out = BufReader::new(child.stdout.take().expect("stdout"));
    out.read_line(&mut line).expect("read ready line");
    let port: u16 = line
        .rsplit_once(':')
        .and_then(|(_, rest)| rest.split('/').next())
        .and_then(|p| p.parse().ok())
        .unwrap_or_else(|| panic!("就绪行里没有端口：{line}"));
    (KillOnDrop(child), port, line)
}

/// 极简 HTTP GET（拿到整段响应）。`host` 可自定义——用于 Host 头判据。
fn get_with_host(port: u16, path: &str, host: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    s.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
    write!(s, "GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").unwrap();
    let mut raw = String::new();
    use std::io::Read;
    s.read_to_string(&mut raw).expect("read");
    raw
}

fn get(port: u16, path: &str) -> String {
    get_with_host(port, path, "127.0.0.1")
}

#[test]
fn a_non_loopback_bind_is_refused() {
    /* **不能用 `.output()`**（2026-12-12 实测）：若拒绝逻辑被删掉，服务会**一直跑**，
     * `.output()` 就永久阻塞（我的变异因此挂死 25 分钟）。改成"等一小会儿，没退出就判红并杀掉"。 */
    let bin = env!("CARGO_BIN_EXE_cellrix-cli");
    let mut child = KillOnDrop(Command::new(bin)
        .args(["serve", "--mode", "stdio", "--exec", "/bin/true", "--bind", "0.0.0.0:0"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn serve"));
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        match child.0.try_wait().expect("try_wait") {
            Some(_status) => break,
            None if std::time::Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            None => panic!("非回环地址必须被拒，但服务起来了（说明回环检查失效）"),
        }
    }
    let mut text = String::new();
    if let Some(mut o) = child.0.stdout.take() {
        use std::io::Read;
        let _ = o.read_to_string(&mut text);
    }
    if let Some(mut e) = child.0.stderr.take() {
        use std::io::Read;
        let mut s = String::new();
        let _ = e.read_to_string(&mut s);
        text.push_str(&s);
    }
    assert!(text.contains("只允许回环"), "拒绝要具名：{text}");
}

#[test]
fn the_state_route_serves_the_same_rows_as_the_grid_and_nothing_else() {
    let (child, port, ready) = spawn_serve("127.0.0.1:0");
    assert!(ready.contains("http://127.0.0.1:"), "就绪行要报地址：{ready}");

    let page = get(port, "/");
    assert!(page.starts_with("HTTP/1.1 200"), "页面必须 200：{}", &page[..60.min(page.len())]);
    assert!(page.contains("<title>Cellrix</title>"), "页面要自报当前工作台身份");
    assert!(page.contains("只读观察 + 动作桥"), "页面要自报只读观察与动作桥");
    /* P1–P4：旧的「半成品只读界面」已演进为对话工作台；输入框可编辑（不是 readonly）。 */
    assert!(
        page.contains("id=\"composer\"") && page.contains("id=\"messages\""),
        "页面要有当前对话工作台壳（消息流 + 输入卡）"
    );
    assert!(page.contains("/api/action"), "页面要有动作面");
    assert!(!page.contains("readonly"), "输入框必须可编辑（批 3）");
    assert!(
        page.contains("parameters:{message:text}"),
        "Web send 必须发送 manifest 声明的 message 参数（不是 text）"
    );
    assert!(!page.contains("parameters:{text}"), "旧 text 参数会把空消息转给 agent");
    /* I.84 之后：页面是**原生 Web 前端骨架**（时间轴 + 过程行 + 输入框），数据面 = `/api/state`；
     * 不再嵌 `/frame`（字符帧降级为"终端模式"）。 */
    assert!(page.contains("/api/state"), "页面必须从 /api/state 取结构化事实");
    assert!(page.contains("id=\"pill\""), "状态行要从 /api/state 取数（M2）");
    assert!(
        page.contains("messages.unprojected") || page.contains("尚未投影"),
        "对话为空时必须明说未投影（不伪造对话）"
    );
    assert!(!page.contains("<iframe"), "页面不得再嵌字符帧（那是模拟 TUI）");

    let state = get(port, "/state");
    /* **新鲜度可观测**（2026-12-13）：没有这个数，"页面卡"与"上游慢"分不开。 */
    let took = state
        .lines()
        .find(|l| l.starts_with("took_ms="))
        .unwrap_or_else(|| panic!("必须报 took_ms（一帧花了多久）：{state}"));
    let ms: u128 = took
        .trim_start_matches("took_ms=")
        .trim()
        .parse()
        .unwrap_or_else(|_| panic!("took_ms 必须是数字：{took}"));
    assert!(ms < 60_000, "took_ms 应当是毫秒数（实得 {ms}）：{state}");
    assert!(state.contains("status=ready"), "要带一行机器可读头：{state}");
    /* 读数原语与 TUI **同一批函数**：`mock-agent` 必须自报夹具身份（否则 `[src:…]` 会说 live）。 */
    assert!(
        state.contains("meta: fixture=true"),
        "夹具必须自报身份（这一格是状态栏必活类，读错=只能靠推断）：{state}"
    );
    assert!(
        state.contains("System State"),
        "投影行必须在（与 TUI 同一份 rows）：{state}"
    );

    /* ③ 同一份投影：mock-agent 快照的 `rows()` 会含这几个 panel 标签 */
    for want in ["Trajectory", "Send", "对话"] {
        assert!(state.contains(want), "/state 缺 {want}（说明没走同一份投影）：{state}");
    }

    /* ② 只读：其它路径 404，且**不存在**任何写入口 */
    let nope = get(port, "/action");
    assert!(nope.starts_with("HTTP/1.1 404"), "只允许 / 与 /state：{nope}");
    let post = {
        let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(s, "POST /action HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        let mut raw = String::new();
        use std::io::Read;
        s.read_to_string(&mut raw).unwrap_or(0);
        raw
    };
    assert!(
        !post.contains("HTTP/1.1 200"),
        "不得存在写入口（POST 不可能成功）：{post}"
    );

    drop(child);
}

/// **Host 只认本机**（2026-12-12）：只绑回环挡不住"别的域名解析到 127.0.0.1"——
/// 那种情况下浏览器会把 `/state` 当成发给那个域名的，跨站就读走了。
/// 这**不是鉴权**（没有凭据/身份），只是把这个端口钉死在 Host 上。
#[test]
fn a_foreign_host_header_is_refused() {
    let (child, port, _ready) = spawn_serve("127.0.0.1:0");

    let ours = get_with_host(port, "/state", "127.0.0.1");
    assert!(ours.starts_with("HTTP/1.1 200"), "本机 Host 必须放行：{}", &ours[..40.min(ours.len())]);

    let evil = get_with_host(port, "/state", "evil.example");
    assert!(
        !evil.starts_with("HTTP/1.1 200"),
        "非本机 Host 必须被拒（防「别的域名解析到回环」）：{}",
        &evil[..60.min(evil.len())]
    );
    assert!(evil.contains("403"), "拒绝要具名（403）：{}", &evil[..60.min(evil.len())]);
    drop(child);
}

#[test]
fn an_unreachable_agent_is_named_instead_of_faked() {
    let bin = env!("CARGO_BIN_EXE_cellrix-cli");
    /* **必须用 `KillOnDrop`**（2026-12-16 定位）：`std::process::Child` 的 `drop` **不杀进程** ⇒
     * 原来这里 `drop(child)` 之后留下一只 `serve --exec /bin/false` 孤儿（单线程也复现）。 */
    let mut child = KillOnDrop(Command::new(bin)
        .args(["serve", "--mode", "stdio", "--exec", "/bin/false", "--bind", "127.0.0.1:0"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn serve"));
    let mut line = String::new();
    let mut out = BufReader::new(child.0.stdout.take().expect("stdout"));
    out.read_line(&mut line).expect("ready line");
    let port: u16 = line
        .rsplit_once(':')
        .and_then(|(_, rest)| rest.split('/').next())
        .and_then(|p| p.parse().ok())
        .expect("就绪行里没有端口");

    let state = get(port, "/state");
    assert!(
        state.contains("UNREACHABLE"),
        "agent 连不上必须具名（不得显示伪造内容）：{state}"
    );
    drop(child);
}

/// **`--refresh-ms 0` 不能变成忙轮**（2026-12-12 实测）：页面 `setInterval(tick,0)` ⇒ 每个 tick
/// 都起一个 agent 进程，一个笔误能把机器打满。判据：下限 100ms，且**具名**说出被夹了。
#[test]
fn a_zero_refresh_interval_is_clamped_and_named() {
    let bin = env!("CARGO_BIN_EXE_cellrix-cli");
    let agent = common::fresh_binary("mock-agent");
    let mut child = KillOnDrop(
        Command::new(bin)
            .args([
                "serve", "--mode", "stdio", "--exec",
                agent.to_string_lossy().as_ref(),
                "--bind", "127.0.0.1:0", "--refresh-ms", "0",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn serve"),
    );
    let mut out = BufReader::new(child.0.stdout.take().expect("stdout"));
    let mut lines = String::new();
    for _ in 0..3 {
        let mut l = String::new();
        if out.read_line(&mut l).unwrap_or(0) == 0 {
            break;
        }
        lines.push_str(&l);
        if l.starts_with("[serve] 界面") {
            break;
        }
    }
    assert!(
        lines.contains("低于下限 100"),
        "夹紧必须具名（否则用户以为 0 生效了）：{lines}"
    );
    assert!(
        lines.contains("每 100ms 重取"),
        "就绪行要报出实际间隔：{lines}"
    );
    drop(child);
}

/// **`--bind` 不带端口**要给出可行动的提示，而不是一句 `invalid socket address`。
#[test]
fn a_bind_without_a_port_says_what_to_write() {
    let bin = env!("CARGO_BIN_EXE_cellrix-cli");
    let out = Command::new(bin)
        .args(["serve", "--mode", "stdio", "--exec", "/bin/true", "--bind", "127.0.0.1"])
        .output()
        .expect("run serve");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!out.status.success(), "缺端口必须失败：{text}");
    assert!(text.contains("host:port"), "失败信息要说出该怎么写：{text}");
}

/// **视口可配且如实报出**（2026-12-13）：`meta:` 里的 `w/h` 过去是写死的 100×30，
/// 而 TUI 状态栏用的是**真实终端尺寸** ⇒ 两个面的 `hidden/unbound` 可能不同值（已具名）。
/// 现在视口是参数，且**读数里报的就是实际用的那组**。
#[test]
fn the_viewport_is_a_parameter_and_is_reported_as_used() {
    let (child, port, _ready) = spawn_serve_with("127.0.0.1:0", &["--width", "40", "--height", "12"]);
    let state = get(port, "/state");
    assert!(
        state.contains("(w=40 h=12)"),
        "读数必须报出**实际用的**视口（不是写死的 100×30）：{state}"
    );
    /* **视口真的驱动读数**（2026-12-13）：窄高把断点压到 Tiny（隐 sidebar+trajectory），
     * 夹具里绑到这两个区的节点就变成"落空" ⇒ `unbound` 必须 > 0。
     * 反样本：两个视口给出同一组数 ⇒ 说明断点裁剪没接进来（I.49 那一格就是这么发现数不随视口变的）。 */
    let unbound_narrow = state
        .lines()
        .find_map(|l| l.split("unbound=").nth(1))
        .and_then(|r| r.split_whitespace().next())
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or_else(|| panic!("读数里必须有 unbound=：{state}"));
    assert!(
        unbound_narrow > 0,
        "窄视口必须让读数跟着变（断点裁剪进同一条路）：unbound={unbound_narrow}，全文：{state}"
    );
    /* **口径说明也要跟着视口变**（2026-12-13）：Tiny 档隐 `sidebar`+`trajectory` ⇒ `when_hidden=2`。
     * 这条钉的是"这个数由视口算出来"，不是"函数原样回传参数"。 */
    assert!(
        state.contains("when_hidden=2"),
        "窄视口的 when_hidden 必须由断点算出（Tiny ⇒ 2）：{state}"
    );
    drop(child);

    let (child2, port2, _r2) = spawn_serve("127.0.0.1:0");
    let dflt = get(port2, "/state");
    assert!(
        dflt.contains("(w=100 h=30)"),
        "默认值必须仍是 100×30（默认行为不变）：{dflt}"
    );
    assert!(
        dflt.contains("unbound=0"),
        "宽视口下夹具没有落空（与窄视口形成对照）：{dflt}"
    );
    assert!(
        dflt.contains("when_hidden=0"),
        "宽视口不裁剪任何区（与窄视口形成对照）：{dflt}"
    );
    drop(child2);
}

/// **清残留前置本身有判据**（2026-12-16 · YB：绿侧不算已证）：
/// 造一个**孤儿** serve 子进程（ppid == 1）⇒ `reap_orphan_serve()` 必须把它清掉。
/// **Mutation**: 把 `reap_orphan_serve` 里的 `kill` 那行注释掉 ⇒ 本判据红（孤儿仍在）。
#[test]
fn the_reaper_clears_orphan_serve_children() {
    let bin = env!("CARGO_BIN_EXE_cellrix-cli");
    // 让 sh 立刻退出 ⇒ 子进程被 reparent 成 ppid=1 的孤儿
    let _ = Command::new("/bin/sh")
        .args(["-c", &format!("{bin} serve --mode stdio --exec /bin/false --bind 127.0.0.1:0 >/dev/null 2>&1 &")])
        .status();
    std::thread::sleep(std::time::Duration::from_millis(600));
    let orphans = || -> Vec<String> {
        let pat = format!("{} serve", env!("CARGO_BIN_EXE_cellrix-cli"));
        let out = Command::new("pgrep").args(["-f", &pat]).output().expect("pgrep");
        String::from_utf8_lossy(&out.stdout).split_whitespace().filter(|pid| {
            let ppid = Command::new("ps").args(["-o", "ppid=", "-p", pid]).output().ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
            ppid == "1"
        }).map(|s| s.to_string()).collect()
    };
    /* 并行测试里刚造的孤儿可能被别的用例的 reap 先行清掉 ⇒ 最多补造 3 次（不是放水：见下 assert）。 */
    let mut before = orphans();
    for _ in 0..3 {
        if !before.is_empty() { break; }
        let _ = Command::new("/bin/sh")
            .args(["-c", &format!("{bin} serve --mode stdio --exec /bin/false --bind 127.0.0.1:0 >/dev/null 2>&1 &")])
            .status();
        std::thread::sleep(std::time::Duration::from_millis(400));
        before = orphans();
    }
    assert!(!before.is_empty(), "前置没造出孤儿（本判据就测不到东西）");
    reap_orphan_serve();
    std::thread::sleep(std::time::Duration::from_millis(200));
    let after = orphans();
    assert!(after.is_empty(), "reap 之后仍有孤儿：{after:?}（before={before:?}）");
}

/// **W1/W2 判据**：`/frame` 必须是 **TUI 的那一帧**（同一 `Renderer::render` 的无头输出），
/// 不是 `rows()` 文本的 `<pre>`：帧里有边框（`┌` / `│` / `└`）与面板标题。
/// Mutation: 把 `/frame` 换回 `state_body(...)`（rows 文本）⇒ 无边框 ⇒ 红。
#[test]
fn the_frame_route_serves_the_tui_frame_not_the_rows_text() {
    let (_child, port, _ready) = spawn_serve("127.0.0.1:0");
    let body = get(port, "/frame");
    assert!(body.contains("200 OK"), "应 200：{body}");
    // 逐格 span ⇒ 先剥标签再搜字（否则 "System State" 被标签切开搜不到）
    let text: String = { let mut out = String::new(); let mut in_tag = false; for c in body.chars() { match c { '<' => in_tag = true, '>' => in_tag = false, _ if !in_tag => out.push(c), _ => {} } } out };
    assert!(text.contains('┌') && text.contains('│') && text.contains('└'), "帧里必须有边框（rows 文本没有）：{}", &text[..text.len().min(300)]);
    assert!(text.contains("System State"), "帧里要有面板标题（剥标签后搜）：{}", &text[..text.len().min(300)]);
    // /state 仍是纯文本投影（对账用）
    let st = get(port, "/state");
    assert!(st.contains("status: ready"), "/state 仍是 rows() 文本：{st}");
}

/// **数据面判据**（2026-12-16 · I.84）：`/api/state` 是**结构化事实**（JSON），不是字符帧也不是行文本：
/// ① 有 `nodes[]`（每项带 id/label/type/content）；② 对话为空时**必须** `messages.unprojected == true`（不伪造）；
/// ③ 每个 action 的 `declared` 必须与 manifest 一致（同构三层那条：未声明的要能看出来）。
#[test]
fn api_state_is_structured_and_names_the_unprojected_conversation() {
    let (_child, port, _ready) = spawn_serve("127.0.0.1:0");
    let body = get(port, "/api/state");
    let json_part = body.split("\r\n\r\n").nth(1).unwrap_or(&body);
    let v: serde_json::Value = serde_json::from_str(json_part.trim()).expect("必须是 JSON");
    assert!(v["nodes"].as_array().map(|a| a.len() >= 3).unwrap_or(false), "要有 nodes[]：{v}");
    assert_eq!(v["messages"]["unprojected"], serde_json::json!(true), "对话为空必须具名 unprojected=true");
    assert!(v["messages"]["items"].as_array().expect("items").is_empty());
    assert_eq!(v["messages"]["has_more"], serde_json::json!(false), "没有水位时也要给出明确的 false");
    assert!(v["messages"]["as_of_seq"].is_null(), "没有对话字段时水位必须是 null，不能编 0");
    for a in v["actions"].as_array().expect("actions") {
        let id = a["action_id"].as_str().unwrap_or("");
        assert_eq!(a["declared"], serde_json::json!(!id.is_empty()), "declared 要与 manifest 一致：{a}");
    }
}

fn post_json(port: u16, path: &str, body: &str) -> (String, String) {
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connect");
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    use std::io::Write;
    s.write_all(req.as_bytes()).expect("write");
    let mut out = String::new();
    use std::io::Read;
    s.read_to_string(&mut out).expect("read");
    let head = out.lines().next().unwrap_or("").to_string();
    let body = out.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
    (head, body)
}

/// **批 3 判据 A**：`POST /api/action` 的**白名单**来自 `CapabilityManifest.actions` ——
/// 未声明的 `action_id` 必须 **403 具名**（且**不得**有任何转发副作用）。
/// /// Mutation: 去掉 `!manifest.actions.iter().any(...)` 判断（恒放行）⇒ 此判据必须转红。
#[test]
fn undeclared_action_is_refused_by_name() {
    let (_child, port, _ready) = spawn_serve("127.0.0.1:0");
    let (head, body) = post_json(port, "/api/action", r#"{"action_id":"nope_not_declared","parameters":{}}"#);
    assert!(head.contains("403"), "未声明 action 必须 403：{head}");
    let v: serde_json::Value = serde_json::from_str(&body).expect("JSON");
    assert_eq!(v["error"], serde_json::json!("undeclared_action"), "{v}");
    assert_eq!(v["action_id"], serde_json::json!("nope_not_declared"), "{v}");
}

/// **批 3 判据 B**：**已声明** action（`send_message`）⇒ 转发到既有动作桥，**agent 侧真收到并回话**——
/// 判的是 agent 自己给的 `ActionResponse`（外部读数），**不是 HTTP 200**。
/// `MOCK_EMIT=action` 让夹具改用动作响应（默认走事件流时会回具名的 Failure）。
/// /// Mutation: 把 `let (_manifest, _stream) = t.connect()` 改回 `let _ = t.connect()`（stream 被立即丢弃）
/// ⇒ 响应变成 `send_failed`，此判据必须转红。
#[test]
fn declared_action_reaches_the_agent_and_honours_its_reply() {
    reap_orphan_serve();
    let bin = env!("CARGO_BIN_EXE_cellrix-cli");
    let agent = common::fresh_binary("mock-agent");
    let mut child = KillOnDrop(Command::new(bin)
        .args(["serve", "--mode", "stdio", "--exec", agent.to_string_lossy().as_ref(), "--bind", "127.0.0.1:0", "--refresh-ms", "500"])
        .env("MOCK_EMIT", "action")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn serve"));
    let mut line = String::new();
    let mut out = BufReader::new(child.0.stdout.take().expect("stdout"));
    out.read_line(&mut line).expect("read ready line");
    let port: u16 = line
        .rsplit_once(':')
        .and_then(|(_, rest)| rest.split('/').next())
        .and_then(|p| p.parse().ok())
        .unwrap_or_else(|| panic!("就绪行里没有端口：{line}"));
    let (head, body) = post_json(port, "/api/action", r#"{"action_id":"send_message","parameters":{"message":"hi"}}"#);
    assert!(head.contains("200"), "{head}");
    let v: serde_json::Value = serde_json::from_str(&body).expect("JSON");
    assert_eq!(v["ok"], serde_json::json!(true), "已声明 action 应转发成功：{v}");
    assert_eq!(v["action_id"], serde_json::json!("send_message"), "{v}");
    let msg = v["message"].as_str().unwrap_or("");
    assert!(
        msg.contains("executed successfully"),
        "agent 侧必须真收到并回成功（不是 HTTP 200 自证）：{v}"
    );
    assert!(msg.contains("message=hi"), "agent 必须收到 message 参数（不是只收到一个空动作）：{v}");
}
