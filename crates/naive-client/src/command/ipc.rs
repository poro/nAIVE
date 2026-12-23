//! Shared command-stream protocol: newline-delimited JSON with a size cap.

use std::sync::mpsc;

use super::{CommandRequest, CommandResponse};

/// A pending command awaiting processing on the main thread.
pub struct PendingCommand {
    pub request: CommandRequest,
    pub responder: tokio::sync::oneshot::Sender<CommandResponse>,
}

pub(super) async fn handle_connection<S>(stream: S, cmd_tx: mpsc::SyncSender<PendingCommand>)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    use std::time::Duration;
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};

    let (reader, mut writer) = tokio::io::split(stream);
    let mut reader = BufReader::new(reader);
    const MAX_COMMAND_BYTES: usize = 1024 * 1024;
    loop {
        let mut line = Vec::new();
        let read = tokio::time::timeout(Duration::from_secs(10), async {
            (&mut reader)
                .take(MAX_COMMAND_BYTES as u64 + 1)
                .read_until(b'\n', &mut line)
                .await
        })
        .await;
        if !matches!(read, Ok(Ok(n)) if n > 0) {
            break;
        }
        if line.len() > MAX_COMMAND_BYTES || line.last() != Some(&b'\n') {
            let response = CommandResponse::error("Command exceeds 1 MiB or has no newline");
            let _ = send_response(&mut writer, &response).await;
            break;
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }

        let request: CommandRequest = match serde_json::from_slice(&line) {
            Ok(r) => r,
            Err(e) => {
                let resp = CommandResponse::error(format!("Invalid JSON: {}", e));
                if send_response(&mut writer, &resp).await.is_err() {
                    break;
                }
                continue;
            }
        };
        let response_timeout = match request.validate() {
            Ok(command) => command.response_timeout(),
            Err(error) => {
                if send_response(&mut writer, &CommandResponse::error(error))
                    .await
                    .is_err()
                {
                    break;
                }
                continue;
            }
        };

        let (resp_tx, resp_rx) = tokio::sync::oneshot::channel();
        let pending = PendingCommand {
            request,
            responder: resp_tx,
        };

        if let Err(error) = cmd_tx.try_send(pending) {
            let resp = CommandResponse::error(format!("Engine command queue unavailable: {error}"));
            let _ = send_response(&mut writer, &resp).await;
            break;
        }

        match tokio::time::timeout(response_timeout, resp_rx).await {
            Ok(Ok(response)) => {
                if send_response(&mut writer, &response).await.is_err() {
                    break;
                }
            }
            _ => {
                let resp = CommandResponse::error("Command timed out");
                if send_response(&mut writer, &resp).await.is_err() {
                    break;
                }
            }
        }
    }
}

async fn send_response(
    writer: &mut (impl tokio::io::AsyncWrite + Unpin),
    response: &CommandResponse,
) -> Result<(), ()> {
    use tokio::io::AsyncWriteExt;
    let json = serde_json::to_vec(response).map_err(|_| ())?;
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        writer.write_all(&json).await?;
        writer.write_all(b"\n").await
    })
    .await
    .map_err(|_| ())?
    .map_err(|_| ())
}
