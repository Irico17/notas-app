//! Single instance: the first process holds a lock file and listens on a loopback port;
//! later launches send it "show" and exit.

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

use crate::bus::{self, AppEvent};
use crate::prefs::config_dir;

/// Holds the lock for the life of the process.
pub struct Primary {
    _lock: Option<File>,
}

/// `Some` when this process is the first instance; `None` after notifying the running one.
pub fn acquire() -> Option<Primary> {
    let dir = config_dir();
    let _ = std::fs::create_dir_all(&dir);
    let lock_path = dir.join("instance.lock");
    let file = match OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
    {
        Ok(f) => f,
        Err(e) => {
            log::warn!("instance lock unavailable ({e}); running anyway");
            return Some(Primary { _lock: None });
        }
    };
    match file.try_lock() {
        Ok(()) => {
            listen();
            Some(Primary { _lock: Some(file) })
        }
        Err(_) => {
            notify_running("show");
            None
        }
    }
}

fn token() -> String {
    let mut b = [0u8; 16];
    let _ = getrandom::fill(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn listen() {
    let Ok(listener) = TcpListener::bind(("127.0.0.1", 0)) else {
        log::warn!("single-instance listener could not bind");
        return;
    };
    let Ok(addr) = listener.local_addr() else {
        return;
    };
    let tok = token();
    let info = serde_json::json!({ "port": addr.port(), "token": tok, "pid": std::process::id() });
    if let Err(e) = notas_core::atomic_write(
        &config_dir().join("instance.json"),
        info.to_string().as_bytes(),
    ) {
        log::warn!("writing instance.json: {e}");
    }
    let _ = std::thread::Builder::new()
        .name("notas-instance".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut line = String::new();
                if BufReader::new(&stream).read_line(&mut line).is_err() {
                    continue;
                }
                match line.trim().strip_prefix(&format!("{tok} ")) {
                    Some("show") => {
                        log::info!("second instance asked to show the window");
                        bus::send(AppEvent::SecondInstance);
                    }
                    Some("quit") => {
                        log::info!("asked to quit from the command line");
                        bus::send(AppEvent::Quit);
                    }
                    _ => {}
                }
            }
        });
}

/// Sends `command` (`show` or `quit`) to the running instance, if any.
pub fn notify_running(command: &str) {
    let Ok(text) = std::fs::read_to_string(config_dir().join("instance.json")) else {
        return;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return;
    };
    let (Some(port), Some(tok)) = (v["port"].as_u64(), v["token"].as_str()) else {
        return;
    };
    let addr = SocketAddr::from(([127, 0, 0, 1], port as u16));
    if let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_secs(2)) {
        let _ = writeln!(s, "{tok} {command}");
    }
}
