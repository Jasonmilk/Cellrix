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
