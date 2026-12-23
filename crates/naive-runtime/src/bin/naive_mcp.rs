//! MCP (Model Context Protocol) server binary for nAIVE engine.
//!
//! Bridges JSON-RPC 2.0 over stdin/stdout to the engine's local command
//! endpoint: a Unix domain socket on Unix, a named pipe on Windows.
//! Usage: naive_mcp [socket_path]
//! Default: `/tmp/naive-runtime.sock` on Unix, `\\.\pipe\naive-runtime` on Windows.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use naive_core::command::{Command, CommandRequest, CommandResponse, DEFAULT_COMMAND_ENDPOINT};
use serde_json::{json, Value};

const DEFAULT_SOCKET: &str = DEFAULT_COMMAND_ENDPOINT;
const PROTOCOL_VERSION: &str = "2024-11-05";

struct TestRequestGuard(Arc<AtomicBool>);

impl Drop for TestRequestGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn main() {
    let socket_path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| DEFAULT_SOCKET.into());

    let stdin = io::stdin();
    let mut test_job: Option<std::thread::JoinHandle<()>> = None;
    let test_running = Arc::new(AtomicBool::new(false));

    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) if !l.trim().is_empty() => l,
            Ok(_) => continue,
            Err(_) => break,
        };

        let request: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(_) => continue,
        };

        let method = request["method"].as_str().unwrap_or("");
        let id = request.get("id").cloned();

        // Notifications have no id and get no response
        if id.is_none() {
            continue;
        }

        if test_job.is_some() && !test_running.load(Ordering::Acquire) {
            let _ = test_job.take().unwrap().join();
        }
        if method == "tools/call" && request["params"]["name"] == "naive_run_tests" {
            if test_job.is_some() {
                write_response(&tool_error(
                    id,
                    "A test suite is already running; retry after it finishes",
                ));
                continue;
            }
            let worker_id = id.clone();
            let worker_socket = socket_path.clone();
            let worker_running = test_running.clone();
            test_running.store(true, Ordering::Release);
            match std::thread::Builder::new()
                .name("naive-mcp-tests".into())
                .spawn(move || {
                    let running = TestRequestGuard(worker_running);
                    let response = std::panic::catch_unwind(|| {
                        handle_tools_call(worker_id.clone(), &request, &worker_socket)
                    })
                    .unwrap_or_else(|_| tool_error(worker_id, "Test request failed"));
                    // Admission must reopen before the client can receive this
                    // reply and immediately submit another test request.
                    drop(running);
                    write_response(&response);
                }) {
                Ok(job) => test_job = Some(job),
                Err(error) => {
                    test_running.store(false, Ordering::Release);
                    write_response(&tool_error(
                        id,
                        &format!("Could not start test request: {error}"),
                    ));
                }
            }
            continue;
        }

        let response = match method {
            "initialize" => handle_initialize(id),
            "tools/list" => handle_tools_list(id),
            "tools/call" => handle_tools_call(id, &request, &socket_path),
            _ => json_rpc_error(id, -32601, &format!("Method not found: {}", method)),
        };

        write_response(&response);
    }
    // A client may close stdin after one request and still expect its reply.
    if let Some(job) = test_job {
        let _ = job.join();
    }
}

fn write_response(response: &Value) {
    let json = serde_json::to_string(response).unwrap_or_default();
    // Hold the process-wide stdout lock through the complete response so the
    // test thread cannot interleave bytes with ordinary command responses.
    let stdout = io::stdout();
    let mut stdout = stdout.lock();
    let _ = writeln!(stdout, "{json}");
    let _ = stdout.flush();
}

fn tool_error(id: Option<Value>, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": {
            "content": [{"type": "text", "text": format!("Error: {message}")}],
            "isError": true
        }
    })
}

fn handle_initialize(id: Option<Value>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": {
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "naive-mcp", "version": "0.1.0" }
        }
    })
}

fn handle_tools_list(id: Option<Value>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": { "tools": tool_definitions() }
    })
}

fn handle_tools_call(id: Option<Value>, request: &Value, socket_path: &str) -> Value {
    let params = &request["params"];
    let tool_name = params["name"].as_str().unwrap_or("");
    let args = &params["arguments"];

    if tool_name == "naive_beautify_scene" {
        return handle_beautify(id, args, socket_path);
    }
    let cmd_request = match CommandRequest::from_tool(tool_name, args) {
        Ok(request) => request,
        Err(error) => return json_rpc_error(id, -32602, &error),
    };

    match send_command(socket_path, &cmd_request) {
        Ok(response) => {
            let is_error = response.status != "ok";
            let text = serde_json::to_string_pretty(&response).unwrap_or_default();
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "content": [{"type": "text", "text": text}],
                    "isError": is_error
                }
            })
        }
        Err(e) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "content": [{"type": "text", "text": format!("Error: {}", e)}],
                "isError": true
            }
        }),
    }
}

fn send_command(socket_path: &str, command: &CommandRequest) -> Result<CommandResponse, String> {
    let response_timeout = command.validate()?.response_timeout();
    let mut stream = connect_command_endpoint(socket_path, response_timeout)?;

    let cmd_json = serde_json::to_string(command).map_err(|e| format!("serialize: {}", e))?;

    stream
        .write_all(cmd_json.as_bytes())
        .map_err(|e| format!("write: {}", e))?;
    stream
        .write_all(b"\n")
        .map_err(|e| format!("write newline: {}", e))?;
    stream.flush().map_err(|e| format!("flush: {}", e))?;

    let mut reader = BufReader::new(&mut stream);
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .map_err(|e| format!("read: {}", e))?;

    serde_json::from_str(&line).map_err(|e| format!("parse response: {}", e))
}

trait CommandStream: Read + Write {}
impl<T: Read + Write> CommandStream for T {}

#[cfg(unix)]
fn connect_command_endpoint(
    socket_path: &str,
    response_timeout: Duration,
) -> Result<Box<dyn CommandStream>, String> {
    let stream = std::os::unix::net::UnixStream::connect(socket_path)
        .map_err(|e| format!("Cannot connect to {}: {}", socket_path, e))?;
    stream
        .set_read_timeout(Some(response_timeout))
        .map_err(|e| format!("set_read_timeout: {}", e))?;
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .map_err(|e| format!("set_write_timeout: {}", e))?;
    Ok(Box::new(stream))
}

#[cfg(windows)]
fn connect_command_endpoint(
    socket_path: &str,
    response_timeout: Duration,
) -> Result<Box<dyn CommandStream>, String> {
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    let file = loop {
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(socket_path)
        {
            Ok(file) => break file,
            Err(error)
                if error.kind() == io::ErrorKind::NotFound || error.raw_os_error() == Some(231) =>
            {
                // 231 is ERROR_PIPE_BUSY: the server has not yet created the
                // next instance. Retry briefly, matching a Unix connect wait.
                if std::time::Instant::now() >= deadline {
                    return Err(format!("Cannot connect to {}: {}", socket_path, error));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(error) => {
                return Err(format!("Cannot connect to {}: {}", socket_path, error));
            }
        }
    };
    Ok(Box::new(TimeoutFile {
        file,
        timeout: response_timeout,
    }))
}

/// Named pipes opened as files have no socket timeouts, so reads wait on a
/// worker thread and fail when the engine does not answer in time.
#[cfg(windows)]
struct TimeoutFile {
    file: std::fs::File,
    timeout: Duration,
}

#[cfg(windows)]
impl Read for TimeoutFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut file = self.file.try_clone()?;
        let mut tmp = vec![0u8; buf.len()];
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = file.read(&mut tmp).map(|n| (n, tmp));
            let _ = tx.send(result);
        });
        match rx.recv_timeout(self.timeout) {
            Ok(Ok((n, tmp))) => {
                buf[..n].copy_from_slice(&tmp[..n]);
                Ok(n)
            }
            Ok(Err(error)) => Err(error),
            Err(_) => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "command pipe read timed out",
            )),
        }
    }
}

#[cfg(windows)]
impl Write for TimeoutFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.file.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

fn json_rpc_error(id: Option<Value>, code: i32, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message }
    })
}

fn handle_beautify(id: Option<Value>, args: &Value, socket_path: &str) -> Value {
    // Step 1: Get scene YAML from the running engine
    let scene_yaml = match send_command(socket_path, &Command::GetSceneYaml {}.into()) {
        Ok(response) => {
            if let Some(yaml) = response
                .data
                .as_ref()
                .and_then(|data| data["yaml"].as_str())
            {
                yaml.to_string()
            } else {
                return json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{"type": "text", "text": "Error: Could not get scene YAML from engine"}],
                        "isError": true
                    }
                });
            }
        }
        Err(e) => {
            return json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "content": [{"type": "text", "text": format!("Error connecting to engine: {}", e)}],
                    "isError": true
                }
            });
        }
    };

    // Step 2: Parse the scene
    let scene: naive_client::scene::SceneFile = match naive_client::scene::parse_scene(&scene_yaml)
    {
        Ok(s) => s,
        Err(e) => {
            return json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "content": [{"type": "text", "text": format!("Error parsing scene: {}", e)}],
                    "isError": true
                }
            });
        }
    };

    // Step 3: Build beautify config
    let project_root = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let mut config = naive_client::beautify::config_from_env();
    if let Some(style) = args.get("style").and_then(|v| v.as_str()) {
        config.style_prompt = Some(style.to_string());
    }
    if let Some(output) = args.get("output").and_then(|v| v.as_str()) {
        config.output_ply = output.to_string();
    }

    let export_only = args
        .get("export_only")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    if export_only {
        // Just export the GLB
        match naive_client::beautify::export_scene_to_glb(&project_root, &scene) {
            Ok(glb_data) => {
                let exported = (|| -> Result<std::path::PathBuf, String> {
                    let glb_path = naive_client::project_path::resolve(
                        &project_root,
                        "assets/splats/beautify_export.glb",
                    )?;
                    if let Some(parent) = glb_path.parent() {
                        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                    std::fs::write(&glb_path, &glb_data).map_err(|e| e.to_string())?;
                    Ok(glb_path)
                })();
                let glb_path = match exported {
                    Ok(path) => path,
                    Err(error) => {
                        return json!({"jsonrpc": "2.0", "id": id, "result": {
                            "content": [{"type":"text", "text":format!("Export failed: {error}")}],
                            "isError":true
                        }})
                    }
                };
                return json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{
                            "type": "text",
                            "text": format!("Exported scene geometry to GLB ({} bytes) at {}", glb_data.len(), glb_path.display())
                        }]
                    }
                });
            }
            Err(e) => {
                return json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{"type": "text", "text": format!("Export failed: {}", e)}],
                        "isError": true
                    }
                });
            }
        }
    }

    // Step 4: Run full beautification pipeline
    match naive_client::beautify::beautify_scene(&project_root, &scene, &config) {
        Ok(result) => {
            let msg = format!(
                "Beautification complete!\nPLY saved to: {}\nBackend: {}\nSplat count: {}",
                result.ply_path.display(),
                result.backend_name,
                result
                    .splat_count
                    .map(|c| c.to_string())
                    .unwrap_or("unknown".to_string())
            );
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "content": [{"type": "text", "text": msg}]
                }
            })
        }
        Err(e) => {
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "content": [{"type": "text", "text": format!("Beautification failed: {}", e)}],
                    "isError": true
                }
            })
        }
    }
}

fn tool_definitions() -> Vec<Value> {
    let mut definitions = naive_core::command::tool_definitions();
    definitions.push(        json!({
            "name": "naive_beautify_scene",
            "description": "Beautify the current scene: export geometry to GLB, send to World Labs/Marble/local GPU for Gaussian Splat generation, and import the result. The original meshes remain for physics; the splat provides photorealistic visuals.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "style": {"type": "string", "description": "Style prompt (e.g., 'photorealistic', 'stylized anime', 'watercolor'). Default: 'photorealistic'"},
                    "output": {"type": "string", "description": "Output PLY path relative to project root. Default: 'assets/splats/beautified.ply'"},
                    "export_only": {"type": "boolean", "description": "If true, only export the GLB without sending to backend. Useful for manual upload."}
                },
                "required": []
            }
        }));
    definitions
}
