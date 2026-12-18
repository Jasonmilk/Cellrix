// ADR-0014 cockpit TUI component library — the web panel (cellrix-web, G2)
// landed first; the TUI cockpit entry (cli `run --anaphase-endpoint`) will
// consume these widgets progressively. Until then the components are a
// reserved library: dead-code and unused-import lints are expected and
// annotated here instead of deleting working widgets (extreme reuse, no
// premature entity removal). They dissolve naturally as the TUI cockpit
// wires up.
#![allow(dead_code)]
#![allow(unused_imports)]
//! # cellrix-ui — TUI renderer for Cellrix

use cellrix_layout::LayoutError;
use cellrix_transport::TransportError;
use thiserror::Error;

pub mod app;
mod grid;
pub mod keymap;
pub mod blocks;
pub mod lifecycle;
pub mod stream_ids;
pub mod presentation;
mod renderer;
pub mod widgets;
mod theme;
mod selection;
mod energy;

pub use app::App;
pub use keymap::KeyMap;
pub use grid::{grid_hash, paint_a, paint_b, paint_a_with_clock, rows, Grid};
pub use renderer::Renderer;
pub use theme::Theme;
pub use selection::SelectionManager;
pub use energy::EnergyMode;

// Re-export FocusManager from layout so UI can use it
pub use cellrix_layout::FocusManager;

/// **无头画一帧**（W1 · 2026-12-16 · 为 WebUI 同构）：与 TUI **同一个** `Renderer::render`、同一个布局/主题，
/// 画进 `ratatui::TestBackend`，返回 `(字符, 前景色 rgb)` 网格。WebUI 的 `/frame` 直接消费它 ⇒
/// 「一个核心、两个绘制者」不再是口号：TUI 与 WebUI 的每一格（字符 + 颜色）逐格相同。
fn widget_chat<'a>(history: &'a [app::state::ChatEntry], marks: &'a [&'a str]) -> widgets::ChatUiState<'a> {
    widgets::ChatUiState {
        history, unprojected: marks, buffer: "", last_response: None, input_active: false, scroll: 0, scroll_max: None,
        thinking: "", thinking_expanded: false, thinking_scroll: 0, thinking_max_rows: 6, think_summary_chars: 96,
        input_only: false, fold_completed_turns: true,
    }
}

pub fn render_frame(
    snap: &cellrix_protocol::SemanticSnapshot,
    manifest: Option<&cellrix_protocol::CapabilityManifest>,
    w: u16,
    h: u16,
) -> Vec<Vec<(char, (u8, u8, u8))>> {
    let backend = ratatui::backend::TestBackend::new(w, h);
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    let focus = FocusManager::default();
    let mut r = Renderer::new();
    /* **对齐 TUI 的调用层**（2026-12-16 修：上一版只画了 2 个面板 + 底部截断）：
     * · 高度要**先扣掉状态栏那一行**（TUI 传的是 main_area，不是全屏）；
     * · 必须传 `chat_state`（对话/输入面板靠它），否则那几个面板不画。 */
    let main_h = h.saturating_sub(1);
    /* **断点裁剪与 TUI 同源**（2026-12-16 · 自适应）：用 `presentation::breakpoint` + `effective_hidden`
     * 算出本尺寸该隐藏的区，再 `adapt_manifest` —— 与 `App` 的 draw 用同一个函数，不另算一份。 */
    let bp = crate::presentation::breakpoint(w, main_h);
    let hidden: Vec<&'static str> = crate::presentation::effective_hidden(bp, false).to_vec();
    let adapted: Option<cellrix_protocol::CapabilityManifest> = manifest.map(|m| crate::presentation::adapt_manifest(m, &hidden));
    let manifest = adapted.as_ref().or(manifest);
    let empty: Vec<app::state::ChatEntry> = Vec::new();
    let marks: Vec<&'static str> = Vec::new();
    let chat = widget_chat(&empty, &marks);
    terminal
        .draw(|f| {
            let _ = r.render(f, snap, manifest, (w, main_h), &focus, Default::default(), None, None, false, Some(&chat));
        })
        .expect("draw");
    let buf = terminal.backend().buffer();
    let width = buf.area.width as usize;
    (0..buf.area.height as usize)
        .map(|y| {
            (0..width)
                .map(|x| {
                    let c = &buf.content()[y * width + x];
                    let fg = match c.style().fg {
                        Some(ratatui::style::Color::Rgb(r, g, b)) => (r, g, b),
                        Some(ratatui::style::Color::Reset) | None => (207, 227, 255),
                        Some(ratatui::style::Color::Gray) => (160, 160, 160),
                        Some(ratatui::style::Color::DarkGray) => (100, 100, 100),
                        Some(ratatui::style::Color::Red) => (224, 108, 117),
                        Some(ratatui::style::Color::Green) => (152, 195, 121),
                        Some(ratatui::style::Color::Yellow) => (229, 192, 123),
                        Some(ratatui::style::Color::Blue) => (97, 175, 239),
                        Some(ratatui::style::Color::Cyan) => (86, 182, 194),
                        Some(ratatui::style::Color::Magenta) => (198, 120, 221),
                        Some(ratatui::style::Color::White) => (255, 255, 255),
                        _ => (207, 227, 255),
                    };
                    (c.symbol().chars().next().unwrap_or(' '), fg)
                })
                .collect()
        })
        .collect()
}

/// Common UI error type.
#[derive(Debug, Error)]
pub enum UiError {
    #[error("Normal exit")]
    NormalExit,

    #[error("Layout error: {0}")]
    Layout(#[from] LayoutError),

    #[error("Transport error: {0}")]
    TransportError(#[from] TransportError),

    #[error("Request timeout")]
    RequestTimeout,

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Application error: {0}")]
    Other(String),
}
