//! The Windows command pipe: a named pipe served by a tokio runtime on a
//! background thread, forwarding requests to the main thread.

use std::sync::mpsc;

use tokio::net::windows::named_pipe::{NamedPipeServer, PipeMode, ServerOptions};

use super::ipc::handle_connection;
pub use super::ipc::PendingCommand;
use super::pipe_security::PipeSecurity;

/// Command pipe server. Runs a tokio runtime on a background thread, accepts
/// connections on a named pipe, and forwards commands to the main thread.
pub struct CommandServer {
    cmd_rx: mpsc::Receiver<PendingCommand>,
    pub socket_path: String,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl CommandServer {
    pub fn start(socket_path: &str) -> Result<Self, String> {
        validate_pipe_path(socket_path)?;
        let (cmd_tx, cmd_rx) = mpsc::sync_channel(64);
        let (shutdown_tx, mut shutdown_rx) = tokio::sync::oneshot::channel();
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let path = socket_path.to_string();
        let thread = std::thread::spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    let _ = ready_tx.send(Err(format!("Cannot create command runtime: {e}")));
                    return;
                }
            };
            rt.block_on(async move {
                let mut security = match PipeSecurity::current_user() {
                    Ok(security) => security,
                    Err(error) => {
                        let _ = ready_tx.send(Err(error));
                        return;
                    }
                };
                // Named pipes must be created on the runtime that will poll them.
                let first = match create_pipe(&path, true, &mut security) {
                    Ok(server) => server,
                    Err(error) => {
                        let _ = ready_tx.send(Err(error));
                        return;
                    }
                };
                let _ = ready_tx.send(Ok(()));
                tracing::info!("Command pipe listening on {}", path);
                let slots = std::sync::Arc::new(tokio::sync::Semaphore::new(16));
                let mut server = first;
                loop {
                    let connected = tokio::select! {
                        _ = &mut shutdown_rx => break,
                        connected = server.connect() => connected,
                    };
                    match connected {
                        Ok(()) => {
                            let connected = server;
                            match create_pipe(&path, false, &mut security) {
                                Ok(next) => server = next,
                                Err(error) => {
                                    tracing::error!(
                                        "Failed to replace command pipe instance: {error}"
                                    );
                                    break;
                                }
                            }
                            let Ok(slot) = slots.clone().try_acquire_owned() else {
                                continue;
                            };
                            let tx = cmd_tx.clone();
                            tokio::spawn(async move {
                                let _slot = slot;
                                handle_connection(connected, tx).await;
                            });
                        }
                        Err(e) => {
                            tracing::warn!("Command pipe accept error: {}", e);
                            match create_pipe(&path, false, &mut security) {
                                Ok(next) => server = next,
                                Err(error) => {
                                    tracing::error!("Failed to recreate command pipe: {error}");
                                    break;
                                }
                            }
                        }
                    }
                }
            });
        });

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                cmd_rx,
                socket_path: socket_path.to_string(),
                shutdown: Some(shutdown_tx),
                thread: Some(thread),
            }),
            Ok(Err(error)) => {
                let _ = thread.join();
                Err(error)
            }
            Err(_) => {
                let _ = thread.join();
                Err("Command pipe thread exited before it started".into())
            }
        }
    }

    /// Poll for pending commands (non-blocking).
    pub fn poll(&self) -> Vec<PendingCommand> {
        let mut cmds = Vec::new();
        while let Ok(cmd) = self.cmd_rx.try_recv() {
            if !cmd.responder.is_closed() {
                cmds.push(cmd);
            }
        }
        cmds
    }
}

impl Drop for CommandServer {
    fn drop(&mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn validate_pipe_path(socket_path: &str) -> Result<(), String> {
    let lowered = socket_path.to_ascii_lowercase();
    if lowered.starts_with(r"\\.\pipe\") && socket_path.len() > r"\\.\pipe\".len() {
        Ok(())
    } else {
        Err(format!(
            "Windows command endpoint must be a local named pipe like \\\\.\\pipe\\naive-runtime, got {socket_path}"
        ))
    }
}

fn create_pipe(
    path: &str,
    first: bool,
    security: &mut PipeSecurity,
) -> Result<NamedPipeServer, String> {
    let mut options = ServerOptions::new();
    options
        .pipe_mode(PipeMode::Byte)
        .first_pipe_instance(first)
        .reject_remote_clients(true)
        .max_instances(16);
    unsafe { options.create_with_security_attributes_raw(path, security.attributes_ptr()) }.map_err(
        |e| {
            if first {
                format!(
                    "Cannot bind command pipe {path}: {e}. Another engine may already be listening; stop it or use a unique --socket path."
                )
            } else {
                format!("Cannot create command pipe instance {path}: {e}")
            }
        },
    )
}
