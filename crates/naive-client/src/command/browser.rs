//! The browser has no command socket yet. These stand in for the native
//! types so the engine's dispatch code is the same on both; nothing is ever
//! received, so no command reaches the engine.

use super::{CommandRequest, CommandResponse};

/// Where a command's response goes.
pub struct Responder(());

impl Responder {
    pub fn send(self, _response: CommandResponse) -> Result<(), CommandResponse> {
        Ok(())
    }

    pub fn is_closed(&self) -> bool {
        true
    }
}

/// A pending command awaiting processing on the main thread.
pub struct PendingCommand {
    pub request: CommandRequest,
    pub responder: Responder,
}

/// Stands in for the native command socket; it cannot be started.
pub struct CommandServer {
    pub socket_path: String,
}

impl CommandServer {
    pub fn start(_socket_path: &str) -> Result<Self, String> {
        Err("the command socket is not available in the browser".into())
    }

    pub fn poll(&self) -> Vec<PendingCommand> {
        Vec::new()
    }
}
