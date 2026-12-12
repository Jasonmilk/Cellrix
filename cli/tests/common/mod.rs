//! 集成测试的共享工具（**不是**测试目标：cargo 不会把子目录当测试二进制）。
//!
//! ## 为什么需要它：`cargo test -p cellrix-cli` **不会重建兄弟包的二进制**
//!
//! 这个坑在 2026-12-11 一天里咬了**三次**：
//! 1. `chat_geometry_agrees_in_the_fixture` —— 改完夹具跑用例，跑的仍是旧 `mock-agent` ⇒ 变异假绿；
//! 2. `fallback_keeps_the_record_panel` —— 同上，`live-agent`；
//! 3. `condition_hidden_reaches_screen` —— 同上，且这次是"条件成立"的正向用例直接失败。
//!
//! 三次都是同一个形状：**用例驱动的二进制比源码旧**，于是"我改的东西没生效"被读成"判据没用"。
//! 所以收成一个函数：**不存在 或 源码比二进制新 ⇒ 编一次**；编不出来就 panic（不许静默通过）。

use std::path::{Path, PathBuf};

/// 取一个兄弟包的可执行文件，保证它不比源码旧。
///
/// `pkg` 既是包名也是二进制名（`mock-agent` / `live-agent`），源码固定在该包的 `src/main.rs`。
pub fn fresh_binary(pkg: &str) -> PathBuf {
    let bin = Path::new(env!("CARGO_BIN_EXE_cellrix-cli")).with_file_name(pkg);
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../{pkg}/src/main.rs"));
    let stale = match (std::fs::metadata(&bin), std::fs::metadata(&src)) {
        (Ok(b), Ok(s)) => match (s.modified(), b.modified()) {
            (Ok(sm), Ok(bm)) => sm > bm,
            _ => true,
        },
        _ => true,
    };
    if stale {
        let ok = std::process::Command::new(env!("CARGO"))
            .args(["build", "-q", "-p", pkg])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        assert!(ok, "无法构建 {pkg} ⇒ 本用例**未执行**（不许静默通过）");
    }
    bin
}
