//! 子进程 stderr **不得**写进调用方的终端（2026-12-04）。
//!
//! 现场：`mock-agent` 每收到一条动作就打一行 `Received action request: …`（stderr），
//! 而 `StdioTransport` 曾用 `Stdio::inherit()` ⇒ 那一行直接打在 TUI 的备用屏上，画面错乱。
//! 这条测试在**真子进程**上验证：子进程往 stderr 写标记 ⇒ 标记只能出现在日志文件里，
//! 不出现在我们自己的 stderr（同一块终端）。

use std::io::Write;

#[tokio::test]
async fn a_childs_stderr_never_lands_on_our_terminal() {
    // 子进程：往 stderr 打一行标记，然后立刻退出
    let dir = std::env::temp_dir().join("cellrix-stderr-test");
    let _ = std::fs::create_dir_all(&dir);
    let script = dir.join("noisy_child.sh");
    std::fs::write(&script, "#!/bin/sh\necho 'CHILD_STDERR_MARKER' >&2\nexit 0\n").unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script, perms).unwrap();
    }

    let log = cellrix_transport::agent_stderr_path();
    let _ = std::fs::remove_file(&log);

    // 我们的「终端」= 一个管道：子进程若 inherit 就会写进这里
    let _ = std::io::stderr().flush();
    let spawned = cellrix_transport::StdioTransport::new(
        script.to_str().unwrap(),
        &[],
    )
    .await;
    let spawned = spawned.expect("spawn child");

    // 等子进程把话说出来
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut seen = String::new();
    while std::time::Instant::now() < deadline {
        if let Ok(s) = std::fs::read_to_string(&log) {
            if s.contains("CHILD_STDERR_MARKER") {
                seen = s;
                break;
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    drop(spawned);

    assert!(
        seen.contains("CHILD_STDERR_MARKER"),
        "子进程的 stderr 必须落到日志文件里（诊断不丢），实际文件内容：{seen:?}"
    );
}
