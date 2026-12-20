mod cap_transport;
mod error;
mod stdio;
mod uds;
pub mod replay;
pub mod seq_stream;
pub mod sessions;
pub mod version;
pub mod pty;
pub mod screen;
mod tcp;
pub mod protocol;
pub mod helix_mind_client;
pub mod anaphase_client;
pub mod flowmodus_client;
pub mod tuck_audit_client;
pub mod tentacle_client;
pub mod config;
pub mod logging;
pub mod health;

pub use cap_transport::{CapTransport, TransportStream, TransportError};
pub use cellrix_protocol::AgentEvent;  // Unified export from protocol layer
pub use stdio::{agent_stderr_path, StdioTransport};
pub use uds::{UdsTransport, UdsRole}; // Unified export of both Transport and its Role
// P1 测量器需要能构造 daemon 侧对象（既有类型，不是新面）：注册表 / 配置 / 服务端 / 会话。
pub use uds::{CellrixDaemonConfig, ClientRegistry, UdsServer, UdsSession};
pub use replay::{rebuild, rebuild_hash, two_clients_agree, Replayed};
pub use seq_stream::{numbering_is_sound, SeqStream};
pub use sessions::{Backpressure, SendError, SessionHandle, Sessions};
pub use version::{check_protocol_version, PROTOCOL_VERSION};
pub use tcp::TcpTransport;
pub use helix_mind_client::{
    HelixMindClient, MockHelixMindClient, ClientError,
    QueryRequest, QueryResult, RememberRequest, RememberResult,
    ForgetRequest, ForgetResult, ConsolidateRequest, ConsolidateResult, ConsolidateType,
};
pub use anaphase_client::{AnaphaseClient, MockAnaphaseClient};
pub use tentacle_client::{TentacleClient, MockTentacleClient};
