//! `file_path` 配了就得**真的有文件日志**（2026-12-04）。
//!
//! 现场：`init_logging` 建好文件层后**没有挂上去**，只打一句「当前版本仅支持 stdout 或文件二选一」，
//! 于是配了 `file_path` 却**一个字节都不写**，而编译器那条 `unused variable: file_layer` 被当成噪音读过去了。
//! 这条测试是独立进程（`cargo test` 每个 test 二进制一份），所以全局 subscriber 只装一次，不会互相打架。

use cellrix_transport::config::{LogConfig, LogFormat};
use cellrix_transport::logging::init_logging;
use std::io::Write;

#[test]
fn a_configured_log_file_receives_the_lines() {
    let dir = std::env::temp_dir().join("cellrix-log-file-test");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("out.log");
    let _ = std::fs::remove_file(&path);

    let cfg = LogConfig {
        // 关掉 stdout：只留文件 ⇒ 若文件层没挂上，这里就什么都写不出来
        stdout: false,
        file_path: Some(path.to_string_lossy().to_string()),
        format: LogFormat::Compact,
        ..LogConfig::default()
    };
    let _guard = init_logging(&cfg).expect("init logging");

    tracing::warn!(target: "cellrix_test", marker = "LOG-FILE-MARKER", "hello from the test");
    // 文件层用 Mutex<File>，写完即刷；给文件系统一点时间
    for _ in 0..50 {
        if let Ok(s) = std::fs::read_to_string(&path) {
            if s.contains("LOG-FILE-MARKER") {
                return;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let got = std::fs::read_to_string(&path).unwrap_or_default();
    let mut stderr = std::io::stderr();
    let _ = writeln!(stderr, "文件内容：{got:?}");
    panic!("配了 file_path 却没有任何日志落盘（旧实现就是这样：层建了没挂）");
}
