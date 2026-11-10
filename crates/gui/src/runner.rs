//! Background serial runner for the GUI.
//!
//! Same connection policy as the CLI (crates/cli/src/main.rs): scan candidates,
//! skip busy ports, remember the chosen port in .last_com, and after the first
//! successful connection only wait for that same port to come back.
//! Results are reported to the UI thread as [`Event`]s.

use auto_serial_core::linesplit::LineSplitter;
use auto_serial_core::logfile::prepare_log_path;
use auto_serial_core::scan::{get_candidate_devices, get_config_path, try_open_port};
use serialport::SerialPort;
use std::fs::{self, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const POLL_INTERVAL: Duration = Duration::from_millis(200);

/// Write side of the connected port, shared with the UI for key input.
/// `None` while not connected.
pub type SharedWriter = Arc<Mutex<Option<Box<dyn SerialPort>>>>;

pub struct PortStatus {
    pub port_name: String,
    pub description: String,
    pub available: bool,
}

pub enum Event {
    /// Candidate list after one scan pass
    PortList(Vec<PortStatus>),
    NoDevice,
    AllBusy,
    Waiting(String),
    Connected {
        port: String,
        log_path: PathBuf,
        log_error: Option<String>,
    },
    /// Complete lines (without \r\n)
    Lines(Vec<String>),
    /// Text without a newline yet, e.g. a shell prompt
    Partial(String),
    Disconnected(String),
}

/// Start the runner thread. It stops when the UI drops the receiver.
pub fn spawn(locked_port: Option<String>, tx: Sender<Event>, writer: SharedWriter) {
    thread::spawn(move || run(locked_port, tx, writer));
}

fn run(mut locked_port: Option<String>, tx: Sender<Event>, writer: SharedWriter) {
    loop {
        let mut notified = false;

        let (port, port_name) = loop {
            if let Some(ref target) = locked_port {
                if !notified {
                    if tx.send(Event::Waiting(target.clone())).is_err() {
                        return;
                    }
                    notified = true;
                }

                let port_exists = serialport::available_ports()
                    .map(|ports| ports.into_iter().any(|p| p.port_name.eq_ignore_ascii_case(target)))
                    .unwrap_or(false);

                if port_exists {
                    if let Ok(p) = try_open_port(target) {
                        break (p, target.clone());
                    }
                }
            } else {
                let candidates = get_candidate_devices();
                if candidates.is_empty() {
                    if !notified {
                        if tx.send(Event::NoDevice).is_err() {
                            return;
                        }
                        notified = true;
                    }
                } else {
                    let mut list = Vec::new();
                    let mut chosen = None;
                    for dev in candidates {
                        let open_res = try_open_port(&dev.port_name);
                        let available = open_res.is_ok();
                        if chosen.is_none() {
                            if let Ok(p) = open_res {
                                chosen = Some((p, dev.port_name.clone()));
                            }
                        }
                        list.push(PortStatus {
                            port_name: dev.port_name,
                            description: dev.description,
                            available,
                        });
                    }
                    if tx.send(Event::PortList(list)).is_err() {
                        return;
                    }

                    if let Some((port, name)) = chosen {
                        let _ = fs::write(get_config_path(), &name);
                        locked_port = Some(name.clone());
                        break (port, name);
                    } else {
                        if tx.send(Event::AllBusy).is_err() {
                            return;
                        }
                        thread::sleep(Duration::from_secs(2));
                        continue;
                    }
                }
            }

            thread::sleep(POLL_INTERVAL);
        };

        let alive = run_session(port, &port_name, &tx, &writer);
        *writer.lock().unwrap() = None;
        if !alive {
            return;
        }
        if tx.send(Event::Disconnected(port_name)).is_err() {
            return;
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// Read until the port fails. Returns false if the UI has gone away.
fn run_session(
    mut port: Box<dyn SerialPort>,
    port_name: &str,
    tx: &Sender<Event>,
    writer: &SharedWriter,
) -> bool {
    let log_path = prepare_log_path(port_name);
    let (mut file_logger, log_error) = match OpenOptions::new().create(true).append(true).open(&log_path) {
        Ok(file) => (Some(BufWriter::new(file)), None),
        Err(e) => (None, Some(e.to_string())),
    };
    // Absolute path for the status bar (canonicalize would add a \\?\ prefix on Windows)
    let log_path = std::env::current_dir().map(|d| d.join(&log_path)).unwrap_or(log_path);

    if tx
        .send(Event::Connected { port: port_name.to_string(), log_path, log_error })
        .is_err()
    {
        return false;
    }

    // Key input from the UI goes through a cloned handle
    *writer.lock().unwrap() = port.try_clone().ok();

    let mut buf = [0u8; 1024];
    let mut splitter = LineSplitter::new();

    loop {
        match port.read(&mut buf) {
            Ok(n) if n > 0 => {
                let mut lines = Vec::new();
                splitter.push(&buf[..n], |raw_line| {
                    // Write raw line (without ANSI escape codes) to file, same as the CLI
                    if let Some(ref mut writer) = file_logger {
                        let _ = writeln!(writer, "{}", raw_line);
                    }
                    lines.push(raw_line.to_string());
                });
                if let Some(ref mut writer) = file_logger {
                    let _ = writer.flush();
                }
                if !lines.is_empty() && tx.send(Event::Lines(lines)).is_err() {
                    return false;
                }
            }
            Ok(_) => {}
            Err(ref e) if e.kind() == io::ErrorKind::TimedOut => {
                if let Some(raw) = splitter.take_partial() {
                    if let Some(ref mut writer) = file_logger {
                        let _ = write!(writer, "{}", raw);
                        let _ = writer.flush();
                    }
                    if tx.send(Event::Partial(raw)).is_err() {
                        return false;
                    }
                }
            }
            Err(_) => break, // Board disconnected or communication error
        }
    }

    if let Some(raw) = splitter.finish() {
        if let Some(ref mut writer) = file_logger {
            let _ = writeln!(writer, "{}", raw);
            let _ = writer.flush();
        }
        if tx.send(Event::Lines(vec![raw])).is_err() {
            return false;
        }
    }
    true
}
