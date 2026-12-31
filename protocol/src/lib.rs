// RiskLevel is deliberately defined in three domains (PFP physical risk,
// Anaphase cognitive risk, Tuck audit risk) with different variants —
// same name, different semantics. Glob re-exports make the name ambiguous
// at the crate root; consumers must qualify the path explicitly
// (e.g. `cellrix_protocol::tuck_audit::RiskLevel`), which is enforced by
// the crate-level annotation below (deterministic paths over glob
// convenience).
#![allow(ambiguous_glob_reexports)]
//! # cellrix-protocol — Physical Bindings for the CommonIntents Protocol Stack
//!
//! This crate provides core data structures and interfaces aligned with the BIND-19 (CIB19) standard:
//! - INTENT-7 (CIN7) specifications: `CapabilityManifest`, `SemanticSnapshot`
//! - CAPABILITY-13 (CIC13) specifications: `ActionRequest`, `ActionResponse`
//! - View hashing interfaces (actual implementation deferred to upper layers)
//! - Fault-tolerant parser: isolated node corruption does not invalidate the entire snapshot
//! - Universal grid system decoupled from UI renderers (`LayoutRect` with u16 precision)

mod manifest;
mod snapshot;
mod action;
mod approval;
mod bridge;
mod bypass;
mod intent;
mod interaction_mode;
pub mod mode_event;
/// CPPC v2.2.0 接口 1 的第一格（PhysicalIntent + apply() 唯一入口）。
pub mod physical_intent;
mod bypass_macro;
mod view_hash;
mod parser;
mod coords;
mod agent_event;
pub mod pfp;
pub mod sap;
pub mod prove_track;
pub mod tuck_audit;
pub mod helix_mind;
pub mod anaphase;
pub mod tentacle;

pub mod stream_ids;
pub use manifest::*;
pub use snapshot::*;
pub use action::*;
pub use approval::*;
pub use bridge::{BridgeDecl, ProjectEntry, ProjectRegistry};
pub use bypass::*;
/// P0c：宏在外部 crate 展开时用的公开入口（模块本身保持私有）。
pub fn bypass_record() -> usize { bypass::record() }
pub use intent::IntentApplier;
pub use interaction_mode::InteractionMode;
pub use view_hash::*;
pub use parser::*;
pub use coords::*;
pub use agent_event::AgentEvent;
pub use pfp::*;
pub use sap::*;
pub use tuck_audit::*;
pub use helix_mind::*;
pub use anaphase::*;
pub use tentacle::*;

/// Unified error types for this crate.
#[derive(Debug, thiserror::Error)]
pub enum ProtocolError {
    #[error("JSON parsing failed: {0}")]
    JsonParse(#[from] serde_json::Error),

    #[error("Node parsing failed, downgraded to Unknown: {0}")]
    NodeFallback(String),

    #[error("Missing required field: {0}")]
    MissingField(&'static str),

    #[error("View hash calculation failed: {0}")]
    HashError(String),
}
