//! Owner-only UNIX Domain Socket NDJSON IPC server & single-instance forwarder
//! for standalone desktop `zenko-browser` and live Zenko Agent attachment.
//! Zero extra crates, zero open TCP ports, zero busy-polling.

use crate::protocol::{RpcRequest, RpcResponse};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use zenko_core::{ZBROWSER_IPC_CONNECT_TIMEOUT_MS, ZBROWSER_IPC_DISPATCH_ID_BASE};

type ClientWriter = Arc<Mutex<UnixStream>>;

struct PendingRoute {
    orig_id: u64,
    client_id: u64,
    writer: ClientWriter,
}

static STDOUT_ENABLED: AtomicBool = AtomicBool::new(true);
static STDOUT_LOCK: Mutex<()> = Mutex::new(());
static NEXT_DISPATCH_ID: AtomicU64 = AtomicU64::new(ZBROWSER_IPC_DISPATCH_ID_BASE);
static NEXT_CLIENT_ID: AtomicU64 = AtomicU64::new(1);
static RESPONSE_ROUTES: OnceLock<Mutex<HashMap<u64, PendingRoute>>> = OnceLock::new();
static EVENT_SINKS: OnceLock<Mutex<Vec<(u64, ClientWriter)>>> = OnceLock::new();
static BOUND_SOCKET: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

fn routes_map() -> &'static Mutex<HashMap<u64, PendingRoute>> {
    RESPONSE_ROUTES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn event_sinks() -> &'static Mutex<Vec<(u64, ClientWriter)>> {
    EVENT_SINKS.get_or_init(|| Mutex::new(Vec::new()))
}

fn bound_socket_slot() -> &'static Mutex<Option<PathBuf>> {
    BOUND_SOCKET.get_or_init(|| Mutex::new(None))
}

/// Controls whether stdout receives NDJSON RPC responses/events (`true` in sidecar mode,
/// `false` in standalone desktop mode so launching from a terminal stays clean).
pub fn set_stdout_rpc_enabled(enabled: bool) {
    STDOUT_ENABLED.store(enabled, Ordering::Relaxed);
}

fn write_line_to_stream(writer: &ClientWriter, line: &str) -> bool {
    let Ok(mut stream) = writer.lock() else {
        return false;
    };
    if writeln!(stream, "{line}").is_err() {
        return false;
    }
    stream.flush().is_ok()
}

pub fn send_stdout_line(val: &Value) {
    if !STDOUT_ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let Ok(_guard) = STDOUT_LOCK.lock() else {
        return;
    };
    let mut out = io::stdout().lock();
    if let Ok(line) = serde_json::to_string(val) {
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
}

/// Broadcasts an asynchronous browser event (`human_takeover_toggled`, `vault_login_saved`,
/// `web_process_terminated`) to stdout (if sidecar) AND every attached UNIX socket client.
pub fn broadcast_event(val: Value) {
    send_stdout_line(&val);
    let Ok(line) = serde_json::to_string(&val) else {
        return;
    };
    let Ok(mut sinks) = event_sinks().lock() else {
        return;
    };
    sinks.retain(|(_, w)| write_line_to_stream(w, &line));
}

/// Routes an `RpcResponse` back to the exact UNIX socket client that issued it, or to stdout
/// for stdin-originated requests.
pub fn send_rpc_response(mut resp: RpcResponse) {
    let routed = routes_map()
        .lock()
        .ok()
        .and_then(|mut map| map.remove(&resp.id));
    if let Some(route) = routed {
        resp.id = route.orig_id;
        if let Ok(line) = serde_json::to_string(&resp) {
            let _ = write_line_to_stream(&route.writer, &line);
        }
        return;
    }
    if let Ok(val) = serde_json::to_value(&resp) {
        send_stdout_line(&val);
    }
}

/// Returns `true` if `req_id` originated from an attached UNIX socket client rather than stdin.
pub fn is_socket_request_id(req_id: u64) -> bool {
    req_id >= ZBROWSER_IPC_DISPATCH_ID_BASE
}

/// Unlinks the UNIX socket on clean shutdown (only if this process bound it).
pub fn cleanup_bound_socket() {
    if let Ok(mut slot) = bound_socket_slot().lock()
        && let Some(path) = slot.take()
    {
        let _ = std::fs::remove_file(path);
    }
}

/// Attempts to forward URLs / focus to an already-running standalone `zenko-browser` instance
/// listening on `socket_path`. Returns `Ok(true)` if forwarded cleanly, `Ok(false)` if no live
/// instance is listening.
pub fn try_forward_to_existing_instance(socket_path: &Path, urls: &[String]) -> io::Result<bool> {
    let stream = match UnixStream::connect(socket_path) {
        Ok(s) => s,
        Err(_) => return Ok(false),
    };
    let timeout = Duration::from_millis(ZBROWSER_IPC_CONNECT_TIMEOUT_MS.max(500));
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let mut reader = BufReader::new(stream.try_clone()?);
    let mut writer = stream;

    // Consume initial `ready` handshake line.
    let mut handshake = String::new();
    if reader.read_line(&mut handshake)? == 0 {
        return Ok(false);
    }
    let Ok(hs_val) = serde_json::from_str::<Value>(&handshake) else {
        return Ok(false);
    };
    if hs_val.get("ready").and_then(Value::as_bool) != Some(true) {
        return Ok(false);
    }

    let mut req_id = 1u64;
    for raw_url in urls {
        let trimmed = raw_url.trim();
        if trimmed.is_empty() {
            continue;
        }
        let frame = json!({
            "id": req_id,
            "method": "open_url",
            "params": { "url": trimmed },
        });
        req_id += 1;
        writeln!(writer, "{frame}")?;
        writer.flush()?;
        let _ = read_reply_for_id(&mut reader, req_id - 1);
    }

    let focus_frame = json!({
        "id": req_id,
        "method": "focus_window",
        "params": {},
    });
    writeln!(writer, "{focus_frame}")?;
    writer.flush()?;
    let _ = read_reply_for_id(&mut reader, req_id);
    Ok(true)
}

fn read_reply_for_id(reader: &mut BufReader<UnixStream>, want_id: u64) -> Option<Value> {
    for _ in 0..8 {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => return None,
            Ok(_) => {
                if let Ok(val) = serde_json::from_str::<Value>(&line)
                    && val.get("id").and_then(Value::as_u64) == Some(want_id)
                {
                    return Some(val);
                }
            }
        }
    }
    None
}

/// Binds an owner-only (`0600`) UNIX domain socket at `socket_path` and spawns a background
/// acceptor thread that feeds NDJSON `RpcRequest` frames into GTK's idle dispatch callback.
///
/// Returns `Ok(true)` if bound, `Ok(false)` if another live instance already owns the socket.
pub fn start_ipc_socket_server<F>(
    socket_path: &Path,
    ready_payload: Value,
    dispatch_rpc: F,
) -> Result<bool, String>
where
    F: Fn(RpcRequest) + Send + Sync + 'static,
{
    if socket_path.exists() {
        if UnixStream::connect(socket_path).is_ok() {
            return Ok(false);
        }
        let _ = std::fs::remove_file(socket_path);
    }
    if let Some(parent) = socket_path.parent() {
        let _ = std::fs::create_dir_all(parent);
        let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
    }

    let listener = UnixListener::bind(socket_path)
        .map_err(|e| format!("failed to bind IPC socket {}: {e}", socket_path.display()))?;
    let _ = std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o600));
    if let Ok(mut slot) = bound_socket_slot().lock() {
        *slot = Some(socket_path.to_path_buf());
    }

    let dispatch = Arc::new(dispatch_rpc);
    let ready_line = serde_json::to_string(&ready_payload).unwrap_or_else(|_| "{}".into());

    std::thread::Builder::new()
        .name("zenko-browser-ipc".into())
        .spawn(move || {
            for incoming in listener.incoming() {
                let Ok(stream) = incoming else {
                    break;
                };
                let Ok(read_stream) = stream.try_clone() else {
                    continue;
                };
                let writer = Arc::new(Mutex::new(stream));
                if !write_line_to_stream(&writer, &ready_line) {
                    continue;
                }
                let client_id = NEXT_CLIENT_ID.fetch_add(1, Ordering::Relaxed);
                if let Ok(mut sinks) = event_sinks().lock() {
                    sinks.push((client_id, writer.clone()));
                }
                let dispatch_client = dispatch.clone();
                let _ = std::thread::Builder::new()
                    .name(format!("zenko-ipc-c{client_id}"))
                    .spawn(move || {
                        let reader = BufReader::new(read_stream);
                        for line_res in reader.lines() {
                            let Ok(line) = line_res else {
                                break;
                            };
                            let trimmed = line.trim();
                            if trimmed.is_empty() {
                                continue;
                            }
                            match serde_json::from_str::<RpcRequest>(trimmed) {
                                Ok(mut req) => {
                                    let dispatch_id =
                                        NEXT_DISPATCH_ID.fetch_add(1, Ordering::Relaxed);
                                    let orig_id = req.id;
                                    if let Ok(mut map) = routes_map().lock() {
                                        map.insert(
                                            dispatch_id,
                                            PendingRoute {
                                                orig_id,
                                                client_id,
                                                writer: writer.clone(),
                                            },
                                        );
                                    }
                                    req.id = dispatch_id;
                                    dispatch_client(req);
                                }
                                Err(e) => {
                                    let err_resp =
                                        RpcResponse::err(0, format!("invalid RPC JSON: {e}"));
                                    if let Ok(err_line) = serde_json::to_string(&err_resp) {
                                        let _ = write_line_to_stream(&writer, &err_line);
                                    }
                                }
                            }
                        }
                        if let Ok(mut sinks) = event_sinks().lock() {
                            sinks.retain(|(id, _)| *id != client_id);
                        }
                        if let Ok(mut map) = routes_map().lock() {
                            map.retain(|_, route| route.client_id != client_id);
                        }
                    });
            }
        })
        .map_err(|e| format!("failed to spawn IPC acceptor thread: {e}"))?;

    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unix_ipc_server_enforces_0600_permissions_routes_replies_and_forwards_tabs() {
        let tmp = std::env::temp_dir().join(format!(
            "zenko_webkit_ipc_test_{}_{}",
            std::process::id(),
            zenko_core::new_id()
        ));
        std::fs::create_dir_all(&tmp).expect("mkdir");
        let sock = tmp.join("zenko-browser.sock");
        let seen_methods = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_clone = seen_methods.clone();

        let bound = start_ipc_socket_server(
            &sock,
            json!({ "ready": true, "backend": "webkit2gtk", "standalone": true }),
            move |req| {
                if let Ok(mut v) = seen_clone.lock() {
                    v.push(req.method.clone());
                }
                send_rpc_response(RpcResponse::ok(req.id, json!({ "echo": req.method })));
            },
        )
        .expect("bind");
        assert!(bound);

        let mode = std::fs::metadata(&sock)
            .expect("meta")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "IPC socket must be owner-only 0600");

        let forwarded = try_forward_to_existing_instance(
            &sock,
            &["https://example.com".to_string()],
        )
        .expect("forward");
        assert!(forwarded);

        let methods = seen_methods.lock().expect("lock").clone();
        assert_eq!(methods, vec!["open_url".to_string(), "focus_window".to_string()]);

        cleanup_bound_socket();
        assert!(!sock.exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
