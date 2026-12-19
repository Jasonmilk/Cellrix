use async_trait::async_trait;
use tokio_stream::Stream;
use std::pin::Pin;

use cellrix_protocol::{CapabilityManifest, ActionRequest, ActionResponse, AgentEvent};
pub use crate::error::TransportError;

/// Stream of agent events.
pub type TransportStream = Pin<Box<dyn Stream<Item = Result<AgentEvent, TransportError>> + Send>>;

/// The core transport trait for Cellrix (CIB v0.1.0 compliant).
#[async_trait]
pub trait CapTransport: Send + Sync {
    async fn connect(&mut self) -> Result<(CapabilityManifest, TransportStream), TransportError>;
    async fn send_action(&mut self, request: ActionRequest) -> Result<ActionResponse, TransportError>;
    /// Begin an action without waiting for its response. The UI loop can then keep
    /// processing agent events and poll `try_take_action_response` itself.
    async fn start_action(&mut self, request: ActionRequest) -> Result<(), TransportError> {
        let _ = request;
        Err(TransportError::NotImplemented("start_action not implemented".into()))
    }
    fn try_take_action_response(&mut self) -> Option<Result<ActionResponse, TransportError>> { None }
    fn supports_pending_action(&self) -> bool { false }
}
