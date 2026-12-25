//! Lightweight single-instance IPC guard for `zenko-desktop`.
//! Prevents duplicate system-tray icons and duplicate windows when the user clicks the
//! desktop launcher while Zenko is already running hidden in the system tray.

use std::path::PathBuf;

#[cfg(unix)]
const CMD_SHOW: &[u8] = b"SHOW\n";

#[cfg(unix)]
fn socket_path() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    let user_tag = std::env::var("USER")
        .ok()
        .filter(|u| !u.is_empty() && u.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
        .unwrap_or_else(|| "local".to_string());
    base.join(format!("zenko-desktop-{user_tag}.sock"))
}

/// Owned single-instance listener guard; automatically removes the Unix socket on exit.
pub struct SingleInstanceGuard {
    #[cfg(unix)]
    path: PathBuf,
    #[cfg(unix)]
    listener: std::os::unix::net::UnixListener,
}

impl SingleInstanceGuard {
    /// Attempt to claim single-instance ownership.
    /// Returns `Ok(None)` if an existing `zenko-desktop` instance is already alive (having
    /// signaled it to raise & focus its window), or `Ok(Some(guard))` if this process is primary.
    pub fn acquire_or_signal_existing() -> Option<Self> {
        #[cfg(unix)]
        {
            use std::io::Write;
            use std::os::unix::net::{UnixListener, UnixStream};
            use std::time::Duration;

            let path = socket_path();
            if let Ok(mut stream) = UnixStream::connect(&path) {
                let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));
                let _ = stream.write_all(CMD_SHOW);
                let _ = stream.flush();
                return None;
            }

            // Stale socket from a previous crash — clean up before binding fresh.
            let _ = std::fs::remove_file(&path);
            let listener = UnixListener::bind(&path).ok()?;
            let _ = listener.set_nonblocking(true);
            Some(Self { path, listener })
        }

        #[cfg(not(unix))]
        {
            Some(Self {})
        }
    }

    /// Spawn a zero-polling async listener on `rt` that invokes `on_show` whenever a
    /// secondary launch asks to reveal the running window.
    pub fn spawn_wakeup_listener<F>(
        self,
        rt: &tokio::runtime::Handle,
        on_show: F,
    ) -> SocketCleanupGuard
    where
        F: Fn() + Send + Sync + 'static,
    {
        #[cfg(unix)]
        {
            let cleanup_path = self.path.clone();
            let std_listener = self.listener;
            rt.spawn(async move {
                let Ok(listener) = tokio::net::UnixListener::from_std(std_listener) else {
                    return;
                };
                loop {
                    match listener.accept().await {
                        Ok((mut stream, _)) => {
                            use tokio::io::AsyncReadExt;
                            let mut buf = [0u8; 32];
                            let n = stream.read(&mut buf).await.unwrap_or(0);
                            if n == 0 || buf[..n].starts_with(b"SHOW") {
                                on_show();
                            }
                        }
                        Err(_) => {
                            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
                        }
                    }
                }
            });
            SocketCleanupGuard { path: cleanup_path }
        }

        #[cfg(not(unix))]
        {
            let _ = (rt, on_show);
            SocketCleanupGuard {}
        }
    }
}

/// Removes the single-instance Unix socket cleanly when the primary desktop instance exits.
pub struct SocketCleanupGuard {
    #[cfg(unix)]
    path: PathBuf,
}

impl Drop for SocketCleanupGuard {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}
