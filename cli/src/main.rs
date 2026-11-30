use clap::{Parser, Subcommand};
use std::collections::HashMap;
use cellrix_protocol::{ActionRequest, ViewHash};
use cellrix_layout::{LayoutEngine, LayoutRequest, FocusManager, LayoutConfig};
use cellrix_transport::{CapTransport, StdioTransport, UdsTransport, UdsRole, AgentEvent};
use cellrix_ui::App;
use std::path::PathBuf;
use tokio_stream::StreamExt;

#[derive(Parser)]
#[command(name = "cellrix-cli")]
#[command(about = "Debug tool for Cellrix pipeline", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run the full interactive Terminal UI (TUI) with Agent loop
    Run {
        #[arg(short, long)]
        mode: TransportMode,
        #[arg(long, help = "Command to execute for stdio mode")]
        exec: Option<String>,
        #[arg(long, help = "UDS socket path")]
        socket: Option<PathBuf>,
        #[arg(long, help = "Anaphase snapshot endpoint (e.g. http://127.0.0.1:28330) to enable the cockpit")]
        anaphase_endpoint: Option<String>,
        #[arg(long, help = "Tuck governance gateway base (e.g. http://127.0.0.1:60052) to enable the ProveTrack imprint panel")]
        tuck_endpoint: Option<String>,
        #[arg(long, help = "Tuck identity credential (Bearer) for /v1/audit — never the upstream secret")]
        tuck_key: Option<String>,
        #[arg(long, default_value_t = 200, help = "ProveTrack poll window: newest N chain entries per fetch (CLI contract default)")]
        tuck_limit: usize,
    },
    /// One-shot: fetch the Tuck audit imprint once, print JSON to stdout, exit.
    /// Reuses the existing `GET /v1/audit` client; no TUI, no polling thread.
    Audit {
        #[arg(long, help = "Tuck governance gateway base (e.g. http://127.0.0.1:60052)")]
        tuck_endpoint: String,
        #[arg(long, default_value = "", help = "Bearer credential for /v1/audit")]
        tuck_key: String,
        #[arg(long, default_value_t = 200, help = "Newest N chain entries")]
        limit: usize,
    },
    /// Test manifest fetch (via connect)
    Manifest {
        #[arg(short, long)]
        mode: TransportMode,
        #[arg(long, help = "Command to execute for stdio mode")]
        exec: Option<String>,
        #[arg(long, help = "UDS socket path")]
        socket: Option<PathBuf>,
    },
    /// Test snapshot fetch and layout (via connect)
    Snapshot {
        #[arg(short, long)]
        mode: TransportMode,
        #[arg(long, help = "Command to execute for stdio mode")]
        exec: Option<String>,
        #[arg(long, help = "UDS socket path")]
        socket: Option<PathBuf>,
        #[arg(long, default_value = "80", help = "Terminal width for layout")]
        width: u16,
        #[arg(long, default_value = "24", help = "Terminal height for layout")]
        height: u16,
    },
    /// Test action sending (via connect then send_action)
    Action {
        #[arg(short, long)]
        mode: TransportMode,
        #[arg(long, help = "Command to execute for stdio mode")]
        exec: Option<String>,
        #[arg(long, help = "UDS socket path")]
        socket: Option<PathBuf>,
        #[arg(long, help = "Action ID")]
        action_id: String,
        #[arg(long, help = "Parameters as JSON string")]
        params: String,
        #[arg(long, help = "Optional view hash (hex)")]
        view_hash: Option<String>,
    },
}

#[derive(clap::ValueEnum, Clone, Debug)]
enum TransportMode {
    Stdio,
    Uds,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::Audit { tuck_endpoint, tuck_key, limit } => {
            // 一次性出口：复用既有客户端与既有 GET /v1/audit 边，只加 stdout 出口。
            use cellrix_transport::tuck_audit_client::{AuditQuery, TuckAuditClient, TuckAuditFetcher};
            let client = TuckAuditClient::new(tuck_endpoint, tuck_key);
            let q = AuditQuery { trace_id: None, kind: None, action: None, limit: Some(limit) };
            let got = client.fetch(&q).await
                .map_err(|e| anyhow::anyhow!("audit fetch failed: {e:?}"))?;
            println!("{}", serde_json::to_string(&got)?);
        }
        Command::Run { mode, exec, socket, anaphase_endpoint, tuck_endpoint, tuck_key, tuck_limit } => {
            let transport = create_transport(mode, exec, socket, UdsRole::Server).await?;
            let mut app = App::new(transport).await?;
            // Candidate G: attach the cockpit poller when an endpoint is given.
            if let Some(ep) = anaphase_endpoint.as_deref().filter(|s| !s.is_empty()) {
                app.attach_cockpit(
                    std::sync::Arc::new(cellrix_transport::anaphase_client::HttpAnaphaseClient::new(ep)),
                    std::time::Duration::from_secs(2),
                );
            }
            // ProveTrack: attach the audit poller when the gateway is given.
            // The key has no default — the gateway is fail-closed; without
            // a credential the panel simply shows the gateway error.
            if let Some(ep) = tuck_endpoint.as_deref().filter(|s| !s.is_empty()) {
                let key = tuck_key.clone().unwrap_or_default();
                let client = std::sync::Arc::new(
                    cellrix_transport::tuck_audit_client::TuckAuditClient::new(ep, key),
                );
                app.attach_prove_track(client, std::time::Duration::from_secs(3), tuck_limit);
            }
            if let Err(e) = app.run().await {
                match e {
                    cellrix_ui::UiError::NormalExit => {
                    }
                    other => return Err(other.into()),
                }
            }
        }
        Command::Manifest { mode, exec, socket } => {
            let mut transport = create_transport(mode, exec, socket, UdsRole::Client).await?;
            let (manifest, _stream) = transport.connect().await?;
            println!("{:#?}", manifest);
        }
        Command::Snapshot { mode, exec, socket, width, height } => {
            let mut transport = create_transport(mode, exec, socket, UdsRole::Client).await?;
            let (_manifest, mut stream) = transport.connect().await?;

            let snapshot = loop {
                match stream.next().await {
                    Some(Ok(AgentEvent::Snapshot(snap))) => break snap,
                    Some(Ok(_)) => continue,
                    Some(Err(e)) => anyhow::bail!("Stream error: {}", e),
                    None => anyhow::bail!("Stream ended before snapshot"),
                }
            };

            println!("=== Snapshot ===");
            println!("Status: {}", snapshot.status());
            println!("Epoch: {}", snapshot.epoch_time());
            println!("Nodes: {}", snapshot.semantic_tree().len());

            // Run layout engine with explicit Config Injection to prevent hardcoding
            let mut layout_engine = LayoutEngine::new();
            let req = LayoutRequest {
                snapshot: snapshot.clone(),
                manifest: None,
                terminal_width: width,
                terminal_height: height,
                zen_focus_node_id: None,
                active_overrides: HashMap::new(),
                config: LayoutConfig::default(), // Config injected natively!
            };
            let layout_output = layout_engine.compute(&req)?;
            println!("\n=== Layout ===");
            for (node_id, rect) in &layout_output.node_rects {
                println!("  {} -> x={}, y={}, w={}, h={}", node_id, rect.x, rect.y, rect.width, rect.height);
            }
            println!("\nSlot active nodes:");
            for (slot_id, active) in &layout_output.active_node_per_slot {
                println!("  {}: {}", slot_id, active);
            }

            let mut focus = FocusManager::new();
            let node_ids: Vec<String> = snapshot.semantic_tree().iter().map(|n| n.id().to_string()).collect();
            focus.rebuild(node_ids, None);
            if let Some(focused) = focus.current_focus() {
                println!("\nFocus: {}", focused);
            }
        }
        Command::Action { mode, exec, socket, action_id, params, view_hash } => {
            let mut transport = create_transport(mode, exec, socket, UdsRole::Client).await?;
            let (_manifest, _stream) = transport.connect().await?;

            let params_value: serde_json::Value = serde_json::from_str(&params)?;
            let view_hash_bytes = if let Some(hash_hex) = view_hash {
                let bytes = hex::decode(&hash_hex)
                    .map_err(|e| anyhow::anyhow!("Invalid hex for view_hash: {}", e))?;
                if bytes.len() != 32 {
                    anyhow::bail!("view_hash must be 32 bytes");
                }
                let mut arr = [0u8; 32];
                arr.copy_from_slice(&bytes);
                Some(ViewHash(arr))
            } else {
                None
            };
            let action = ActionRequest {
                action_id,
                parameters: params_value,
                view_hash: view_hash_bytes,
            };
            let response = transport.send_action(action).await?;
            println!("{:#?}", response);
        }
    }
    Ok(())
}

async fn create_transport(
    mode: TransportMode,
    exec: Option<String>,
    socket: Option<PathBuf>,
    role: UdsRole,
) -> Result<Box<dyn CapTransport>, anyhow::Error> {
    match mode {
        TransportMode::Stdio => {
            let cmdline = exec.ok_or_else(|| anyhow::anyhow!("--exec required for stdio mode"))?;
            // Split the exec line shell-style so `--exec "agent --flag"` works
            // (the program path may carry its own args; transport-level flags
            // are appended by the launcher, never by the user).
            let words = shell_words::split(&cmdline)
                .map_err(|e| anyhow::anyhow!("invalid --exec: {e}"))?;
            let (cmd, args) = words
                .split_first()
                .ok_or_else(|| anyhow::anyhow!("--exec is empty"))?;
            let mut args: Vec<String> = args.to_vec();
            args.extend(vec!["--mode".into(), "stdio".into()]);
            let transport = StdioTransport::new(cmd, &args).await?;
            Ok(Box::new(transport))
        }
        TransportMode::Uds => {
            let path = socket.ok_or_else(|| anyhow::anyhow!("--socket required for uds mode"))?;
            let transport = match role {
                UdsRole::Server => UdsTransport::new_server(path).await?,
                UdsRole::Client => {
                    UdsTransport::new_client(path).await?
                }
            };
            Ok(Box::new(transport))
        }
    }
}
