use std::sync::mpsc::Sender;

#[cfg(unix)]
mod imp {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;

    pub fn socket_path() -> PathBuf {
        let dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        dir.join("rustmius-ipc.sock")
    }

    pub fn try_forward_uri(uri: &str) -> bool {
        let path = socket_path();
        let Ok(mut stream) = UnixStream::connect(&path) else {
            return false;
        };
        let line = format!("{uri}\n");
        stream.write_all(line.as_bytes()).is_ok()
    }

    pub fn start_listener(tx: Sender<String>, on_uri: impl Fn() + Send + 'static) {
        let path = socket_path();
        let _ = std::fs::remove_file(&path);
        let listener = match UnixListener::bind(&path) {
            Ok(l) => l,
            Err(e) => {
                tracing::warn!("failed to bind IPC socket {path:?}: {e}");
                return;
            }
        };
        std::thread::spawn(move || {
            for incoming in listener.incoming() {
                let Ok(stream) = incoming else {
                    continue;
                };
                let reader = BufReader::new(stream);
                for line in reader.lines().map_while(Result::ok) {
                    let trimmed = line.trim();
                    if !trimmed.is_empty() {
                        if tx.send(trimmed.to_owned()).is_err() {
                            return;
                        }
                        on_uri();
                    }
                }
            }
        });
    }
}

#[cfg(not(unix))]
mod imp {
    use super::*;

    pub fn try_forward_uri(_uri: &str) -> bool {
        false
    }

    pub fn start_listener(_tx: Sender<String>, _on_uri: impl Fn() + Send + 'static) {}
}

pub use imp::{start_listener, try_forward_uri};
