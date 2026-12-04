//! `audit` 失败时，信息必须**指向下一步**（2026-12-04）。
//!
//! 现场：只打印 `audit fetch failed: …`，读的人知道失败、不知道 Tuck 该从哪起；
//! 而「怎么起」今天刚写进 helix-mind 的正本。这里只钉两件事：
//!   ① 非零退出码（失败不许装成成功）；② 信息里有那个**指路指针**（不复制命令，避免与真本分叉）。

use std::process::Command;

#[test]
fn a_failed_audit_exits_nonzero_and_names_where_the_recipe_lives() {
    let bin = env!("CARGO_BIN_EXE_cellrix-cli");
    let out = Command::new(bin)
        .args([
            "audit",
            "--tuck-endpoint",
            "http://127.0.0.1:60199", // 故意不可达
            "--tuck-key",
            "whatever",
        ])
        .output()
        .expect("run cellrix-cli");

    assert!(!out.status.success(), "取审计失败必须非零退出，实得 {:?}", out.status);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("helixECO/ECOSYSTEM.md"),
        "失败信息必须指到启动正本（否则下一个人还得自己摸）：{err}"
    );
    assert!(
        err.contains("canon/ports.json"),
        "失败信息必须指到端口 SSOT：{err}"
    );
    assert!(
        !err.contains("--transport grpc --grpc-port"),
        "信息里不得复制具体命令 —— 正本改了这里就会分叉：{err}"
    );
}
