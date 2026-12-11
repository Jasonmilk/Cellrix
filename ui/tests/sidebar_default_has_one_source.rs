//! **侧栏默认值只有一个源，夹具跟着它走**（2026-12-11 · 交付纪律 ③）。
//!
//! 由来：侧栏默认值属**待 owner 裁**（B1 余项）。裁剪前先把这个坑封住——
//! 过去 `App::new` 写 `unwrap_or(true)`、`render_on_demand_tests.rs` 的夹具写
//! `sidebar_visible: true`，两处各一个字面量。默认值一改，夹具**不会报错**，
//! 它会静静地测另一件事（"夹具跟不上"就是这么产生的，不是谁忘了改）。
//!
//! 做法：**用结构消灭**，不追判据——默认值的字面量只留一处（`DEFAULT_SIDEBAR_VISIBLE`），
//! 夹具引用它。下面两条判据只兜"有人把字面量写回去"。
//!
//! 两向：
//!  - 解析：`None` ⇒ 默认值；`"0"` ⇒ 关；其余 ⇒ 开（纯函数，不改进程环境）；
//!  - 结构：夹具里**不得**再出现侧栏可见性的字面量（否则默认值一改就分叉）。

use cellrix_ui::app::{sidebar_visible_from_env, DEFAULT_SIDEBAR_VISIBLE};

#[test]
fn the_default_is_the_one_constant() {
    assert_eq!(
        sidebar_visible_from_env(None),
        DEFAULT_SIDEBAR_VISIBLE,
        "没有环境变量 ⇒ 必须落在常量上（常量是唯一源，值由 owner 裁）"
    );
}

#[test]
fn only_a_literal_zero_turns_the_sidebar_off() {
    assert!(!sidebar_visible_from_env(Some("0")), "显式 0 ⇒ 关");
    /* 反向：这是**关**的判据的边界——除 "0" 之外都不得被读成关。 */
    for raw in ["1", "true", "", "00", "false"] {
        assert!(
            sidebar_visible_from_env(Some(raw)),
            "{raw:?} 不是 \"0\" ⇒ 必须仍为开（过度解读环境变量会让侧栏莫名消失）"
        );
    }
}

#[test]
fn the_fixture_cannot_silently_disagree_with_the_default() {
    let ui = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture = std::fs::read_to_string(ui.join("src/app/render_on_demand_tests.rs"))
        .expect("read render_on_demand_tests.rs");
    assert!(
        fixture.contains("super::DEFAULT_SIDEBAR_VISIBLE"),
        "夹具必须引用默认值的唯一源"
    );
    for literal in ["sidebar_visible: true", "sidebar_visible: false"] {
        assert!(
            !fixture.contains(literal),
            "夹具里不得再写侧栏字面量 `{literal}`：默认值一改，夹具会静静地测另一件事"
        );
    }
}
