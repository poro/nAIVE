//! The Unix command socket: a Unix domain socket served by a tokio runtime
//! on a background thread, forwarding requests to the main thread.

use std::sync::mpsc;

use super::ipc::handle_connection;
pub use super::ipc::PendingCommand;

/// Command socket server. Runs a tokio runtime on a background thread,
/// accepts connections on a Unix domain socket, and forwards commands
/// to the main thread via a channel.
pub struct CommandServer {
    cmd_rx: mpsc::Receiver<PendingCommand>,
    pub socket_path: String,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
    socket_identity: (u64, u64),
}

impl CommandServer {
    pub fn start(socket_path: &str) -> Result<Self, String> {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let listener = bind_socket(socket_path)?;
        std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| format!("Cannot secure command socket: {e}"))?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let metadata = std::fs::symlink_metadata(socket_path).map_err(|e| e.to_string())?;
        let socket_identity = (metadata.dev(), metadata.ino());
        let uid = current_uid();
        let (cmd_tx, cmd_rx) = mpsc::sync_channel(64);
        let (shutdown_tx, mut shutdown_rx) = tokio::sync::oneshot::channel();
        let path = socket_path.to_string();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("Cannot create command runtime: {e}"))?;
        let thread = std::thread::spawn(move || {
            rt.block_on(async move {
                let listener = match tokio::net::UnixListener::from_std(listener) {
                    Ok(l) => l,
                    Err(e) => {
                        tracing::error!("Failed to bind command socket at {}: {}", path, e);
                        return;
                    }
                };
                tracing::info!("Command socket listening on {}", path);
                let slots = std::sync::Arc::new(tokio::sync::Semaphore::new(16));
                loop {
                    let accepted = tokio::select! {
                        _ = &mut shutdown_rx => break,
                        accepted = listener.accept() => accepted,
                    };
                    match accepted {
                        Ok((stream, _addr)) => {
                            // File permissions are explicit, and peer credentials
                            // independently enforce same-user access, even during bind.
                            if stream
                                .peer_cred()
                                .map(|peer| peer.uid() != uid)
                                .unwrap_or(true)
                            {
                                continue;
                            }
                            let Ok(slot) = slots.clone().try_acquire_owned() else {
                                continue;
                            };
                            let tx = cmd_tx.clone();
                            tokio::spawn(async move {
                                let _slot = slot;
                                handle_connection(stream, tx).await;
                            });
                        }
                        Err(e) => {
                            tracing::warn!("Command socket accept error: {}", e);
                        }
                    }
                }
            });
        });

        Ok(Self {
            cmd_rx,
            socket_path: socket_path.to_string(),
            shutdown: Some(shutdown_tx),
            thread: Some(thread),
            socket_identity,
        })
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
        use std::os::unix::fs::MetadataExt;
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        if let Ok(metadata) = std::fs::symlink_metadata(&self.socket_path) {
            if (metadata.dev(), metadata.ino()) == self.socket_identity {
                let _ = std::fs::remove_file(&self.socket_path);
            }
        }
    }
}

/// Bind the command socket. An existing path is replaced only when it is a
/// socket owned by this user that nothing is listening on, which is what a
/// crashed, killed or interrupted engine leaves behind. A live engine, a
/// symlink, another user's socket or any other file is never touched.
fn bind_socket(socket_path: &str) -> Result<std::os::unix::net::UnixListener, String> {
    use std::io::ErrorKind;
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    use std::os::unix::net::{UnixListener, UnixStream};

    let bind_error = |e: std::io::Error| format!("Cannot bind command socket {socket_path}: {e}");
    let error = match UnixListener::bind(socket_path) {
        Ok(listener) => return Ok(listener),
        Err(error) if error.kind() == ErrorKind::AddrInUse => error,
        Err(error) => return Err(bind_error(error)),
    };
    let metadata = std::fs::symlink_metadata(socket_path).map_err(|_| bind_error(error))?;
    if !metadata.file_type().is_socket() || metadata.uid() != current_uid() {
        return Err(format!(
            "Cannot bind command socket {socket_path}: the path exists and is not a socket owned by this user. Use a unique --socket path."
        ));
    }
    match UnixStream::connect(socket_path) {
        Ok(_) => Err(format!(
            "Another engine is already listening on {socket_path}. Stop it or use a unique --socket path."
        )),
        Err(connect) if connect.kind() == ErrorKind::ConnectionRefused => {
            // Re-check the identity so a socket that a new engine created in
            // the meantime is not removed.
            let current = std::fs::symlink_metadata(socket_path).map_err(bind_error)?;
            if (current.dev(), current.ino()) != (metadata.dev(), metadata.ino()) {
                return Err(format!(
                    "Command socket {socket_path} changed while checking it. Try again or use a unique --socket path."
                ));
            }
            std::fs::remove_file(socket_path)
                .map_err(|e| format!("Cannot remove stale command socket {socket_path}: {e}"))?;
            tracing::info!("Removed stale command socket {}", socket_path);
            UnixListener::bind(socket_path).map_err(bind_error)
        }
        Err(connect) => Err(format!(
            "Cannot bind command socket {socket_path}: it exists and could not be checked ({connect}). Use a unique --socket path."
        )),
    }
}

pub(super) fn current_uid() -> u32 {
    // SAFETY: geteuid has no arguments and cannot invalidate Rust memory.
    unsafe { libc::geteuid() }
}
