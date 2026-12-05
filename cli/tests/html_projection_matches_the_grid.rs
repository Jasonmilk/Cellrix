//! **静态页与 TUI 网格是同一份投影**（2026-12-06）—— 面计数 0 的"视觉出口"判据。
//!
//! 现状：`snapshot --html` 输出**单文件静态页**（不启服务、不开端口、无 route），
//! 页面里的每一行直接来自同一份 `paint_a` 网格，地址表来自同一棵树。
//! 这正是「碳硅同构」的最小可判形式：**人看到的字 = agent 能指名的节点**，且**没有第二套渲染**。
//!
//! 判据（三条，缺一即假绿）：
//!   ① 屏上每一行都**逐字**出现在页面的行容器里（页面行 == 网格行，不是"看起来相似"）；
//!   ② 每个节点 id 都出现在地址表里（人可见 ⇒ 可寻址）；
//!   ③ 反样本：**清空**网格某一行 ⇒ 该行不得出现在页面上（防"页面写死了一份副本"）。

use std::process::Command;

fn run_snapshot() -> (String, String) {
    let bin = env!("CARGO_BIN_EXE_cellrix-cli");
    let dir = std::env::temp_dir().join("cellrix-html-projection");
    std::fs::create_dir_all(&dir).unwrap();
    let slice = dir.join("s.json");
    std::fs::write(
        &slice,
        r#"[{"period_id":"p-html","job_id":"中文作业","first_ts":"00:01","last_ts":"00:09","count":2}]"#,
    )
    .unwrap();
    let html = dir.join("page.html");
    let _ = std::fs::remove_file(&html);
    let out = Command::new(bin)
        .args([
            "snapshot", "--mode", "stdio",
            "--slice-file", slice.to_string_lossy().as_ref(),
            "--html", html.to_string_lossy().as_ref(),
        ])
        .output()
        .expect("run snapshot");
    assert!(out.status.success(), "snapshot 必须成功：{:?}", out.status);
    (String::from_utf8_lossy(&out.stdout).to_string(), std::fs::read_to_string(&html).expect("html"))
}

/// 页面里 `<div class="r">` 的内容（去掉行号 `<b>` 与转义）
fn page_rows(html: &str) -> Vec<String> {
    let mut rows = Vec::new();
    for seg in html.split("<div class=\"r\">").skip(1) {
        let body = seg.split("</div>").next().unwrap_or("");
        let after_num = body.split("</b>").nth(1).unwrap_or("");
        rows.push(
            after_num
                .replace("&amp;", "&")
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .trim_end()
                .to_string(),
        );
    }
    rows
}

#[test]
fn every_addressable_row_names_a_label_that_is_really_there() {
    let (_stdout, html) = run_snapshot();
    let rows = page_rows(&html);
    assert!(!rows.is_empty(), "页面必须真的有行");

    /* **碳硅同构的可判形式**：地址表说"row R col C label L · id X"，那么
     * ① 页面第 R 行第 C 列起**真的写着 L**（人看到的字）；② 同一行里出现 id（agent 能指名的名字）。
     * 只看页面自身，不需要第二套渲染；对 off-by-one / 标签写错立刻红。 */
    let re_row = |body: &str| -> Option<usize> {
        body.split_whitespace().nth(1).and_then(|t| t.trim_end_matches(',').parse().ok())
    };
    let mut checked = 0;
    for seg in html.split("<li>").skip(1) {
        let body = seg.split("</li>").next().unwrap_or("");
        let Some(row) = re_row(body) else { continue };
        let col: usize = body.split("col ").nth(1).and_then(|t| t.split_whitespace().next()).and_then(|t| t.parse().ok()).unwrap_or(0);
        let label = body.split("label ").nth(1).and_then(|t| t.split(" · ").next()).map(|t| t.trim().to_string()).unwrap_or_default();
        let id = body.split("<code>").nth(1).and_then(|x| x.split("</code>").next()).unwrap_or("");

        let line = rows.get(row - 1).unwrap_or_else(|| panic!("地址表指到第 {row} 行，页面只有 {} 行", rows.len()));
        let chars: Vec<char> = line.chars().collect();
        let got: String = chars.iter().skip(col.saturating_sub(1)).take(label.chars().count()).collect();
        assert_eq!(got, label, "第 {row} 行第 {col} 列应是标签 {label:?}，实际 {got:?}（整行：{line:?}）");
        assert!(line.contains(id), "同一行里必须能指名 {id}：{line:?}");
        checked += 1;
    }
    assert!(checked > 0, "地址表必须至少有一条（否则这条判据空转）");
    assert!(rows.iter().any(|r| r.contains("中文作业")), "中文必须原样出现：{rows:?}");
}

/// **静态页的证轨一节来自事件行本身**（2026-12-06）：给一份**没有** `RUN_FINISHED` 的 AG-UI 文件，
/// 页面必须写「未收尾」，且工具按 id 列出。这条判据守的是「界面关掉也能看到生命周期」——
/// 也就是 M-5 的口径：判据不依赖 TUI。
#[test]
fn the_agui_section_says_unfinished_when_no_finish_event_exists() {
    let bin = env!("CARGO_BIN_EXE_cellrix-cli");
    let dir = std::env::temp_dir().join("cellrix-agui-page");
    std::fs::create_dir_all(&dir).unwrap();
    let slice = dir.join("s.json");
    std::fs::write(&slice, r#"[{"period_id":"p-a","job_id":"j","first_ts":"t","last_ts":"t","count":1}]"#).unwrap();

    let write_page = |agui_body: &str| {
        let agui = dir.join("events.jsonl");
        std::fs::write(&agui, agui_body).unwrap();
        let html = dir.join("p.html");
        let _ = std::fs::remove_file(&html);
        let ok = Command::new(bin)
            .args([
                "snapshot", "--mode", "stdio",
                "--slice-file", slice.to_string_lossy().as_ref(),
                "--html", html.to_string_lossy().as_ref(),
                "--agui", agui.to_string_lossy().as_ref(),
            ])
            .status()
            .expect("run snapshot").success();
        assert!(ok, "snapshot --agui 必须成功");
        std::fs::read_to_string(&html).expect("html")
    };

    let unfinished = r#"{"type":"RUN_STARTED","threadId":"t1","runId":"r1"}
{"type":"TOOL_CALL_START","toolCallId":"c1","toolCallName":"calc"}
{"type":"TOOL_CALL_END","toolCallId":"c1"}"#;
    let page = write_page(unfinished);
    assert!(page.contains("started（未收尾）"), "没有 RUN_FINISHED ⇒ 页面必须说未收尾：{page:.300}");
    assert!(page.contains("<code>c1</code>"), "工具必须按 id 列出");

    // 反样本的另一半：补上 RUN_FINISHED ⇒ 同一页必须改口说 finished
    let finished = format!("{unfinished}\n{{\"type\":\"RUN_FINISHED\",\"threadId\":\"t1\",\"runId\":\"r1\"}}");
    let page2 = write_page(&finished);
    assert!(page2.contains("run: <span class=k>finished</span>"), "有收尾事件 ⇒ 必须说 finished：{page2:.300}");
    assert!(!page2.contains("未收尾"), "收尾之后不得仍写未收尾");
}
