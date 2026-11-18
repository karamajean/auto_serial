//! Background serial runner for the GUI.
//!
//! Same connection policy as the CLI (crates/cli/src/main.rs): scan candidates,
//! skip busy ports, remember the chosen port in .last_com, and after the first
//! successful connection only wait for that same port to come back.
//! Results are reported to the UI thread as [`Event`]s.
//!
//! The UI can restart the runner with other settings (port / baud) or stop it.
//! Each run has a generation number: events from an older run are ignored by
//! the UI, and a new run first waits for the old one to release the port.

use auto_serial_core::linesplit::LineSplitter;
use auto_serial_core::logfile::prepare_log_path;
use auto_serial_core::scan::{get_candidate_devices, get_config_path, try_open_port_at};
use auto_serial_core::timestamp;
use serialport::{SerialPort, SerialPortType};
use std::fs::{self, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const POLL_INTERVAL: Duration = Duration::from_millis(200);
const PORT_SCAN_INTERVAL: Duration = Duration::from_secs(1);
/// Read timeout while connected; also the delay before a prompt without
/// newline is shown
const READ_TIMEOUT: Duration = Duration::from_millis(5);

/// Write side of the connected port, shared with the UI for key input.
/// Tagged with the run generation; `None` while not connected.
pub type SharedWriter = Arc<Mutex<Option<(u64, Box<dyn SerialPort>)>>>;

/// Messages to the UI thread
pub enum Msg {
    /// An event from the runner with this generation
    Runner(u64, Event),
    /// Ports currently present on the system (port name, description)
    Ports(Vec<(String, String)>),
}

/// Connection settings chosen in the toolbar
#[derive(Clone)]
pub struct Settings {
    /// `None` = auto scan (CLI policy), `Some` = only this port
    pub port: Option<String>,
    pub baud: u32,
}

/// Handle of a running runner thread
pub struct RunnerHandle {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl RunnerHandle {
    /// Ask the runner to stop; it exits within about one read timeout
    pub fn stop(self) -> JoinHandle<()> {
        self.stop.store(true, Ordering::Relaxed);
        self.thread
    }
}

/// Sends events of one run; fails once the run is stopped or the UI is gone
struct Ctx {
    gen: u64,
    baud: u32,
    stop: Arc<AtomicBool>,
    tx: Sender<Msg>,
}

impl Ctx {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// Returns false when the runner should exit
    fn send(&self, ev: Event) -> bool {
        !self.stopped() && self.tx.send(Msg::Runner(self.gen, ev)).is_ok()
    }

    /// Sleep in short steps so a stop request is noticed quickly.
    /// Returns false when stopped.
    fn nap(&self, dur: Duration) -> bool {
        let step = Duration::from_millis(50);
        let mut left = dur;
        while !left.is_zero() {
            if self.stopped() {
                return false;
            }
            let d = left.min(step);
            thread::sleep(d);
            left -= d;
        }
        !self.stopped()
    }
}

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
    /// The selected port is present but cannot be opened (e.g. in use)
    OpenFailed {
        port: String,
        reason: String,
    },
    Connected {
        port: String,
        baud: u32,
        log_path: PathBuf,
        log_error: Option<String>,
    },
    /// Complete lines (without \r\n) and when they were received
    /// (`timestamp::now_ms`)
    Lines(u32, Vec<String>),
    /// Text without a newline yet, e.g. a shell prompt
    Partial(u32, String),
    Disconnected(String),
}

/// Start a runner with generation `gen`. When `previous` is given, the new run
/// first waits for that thread to finish so the port is released.
pub fn spawn(
    gen: u64,
    settings: Settings,
    previous: Option<JoinHandle<()>>,
    tx: Sender<Msg>,
    writer: SharedWriter,
) -> RunnerHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let ctx = Ctx { gen, baud: settings.baud, stop: stop.clone(), tx };
    let thread = thread::spawn(move || {
        if let Some(prev) = previous {
            let _ = prev.join();
        }
        run(settings.port, &ctx, &writer);
        // Clear the key-input handle only if it still belongs to this run
        let mut w = writer.lock().unwrap();
        if w.as_ref().is_some_and(|(g, _)| *g == gen) {
            *w = None;
        }
    });
    RunnerHandle { stop, thread }
}

/// Watch the system port list and report it whenever it changes
pub fn spawn_port_scanner(tx: Sender<Msg>) {
    thread::spawn(move || {
        let mut last = None;
        loop {
            let ports = list_ports();
            if last.as_ref() != Some(&ports) {
                if tx.send(Msg::Ports(ports.clone())).is_err() {
                    return;
                }
                last = Some(ports);
            }
            thread::sleep(PORT_SCAN_INTERVAL);
        }
    });
}

/// All serial ports (not only the auto-scan candidates), sorted by number
fn list_ports() -> Vec<(String, String)> {
    let mut ports: Vec<(String, String)> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .map(|p| {
            let desc = match p.port_type {
                SerialPortType::UsbPort(usb) => usb
                    .product
                    .or(usb.manufacturer)
                    .unwrap_or_else(|| format!("USB VID:PID {:04X}:{:04X}", usb.vid, usb.pid)),
                SerialPortType::BluetoothPort => "Bluetooth".into(),
                _ => String::new(),
            };
            (p.port_name, desc)
        })
        .collect();
    ports.sort_by_key(|(name, _)| port_number(name));
    ports
}

fn port_number(name: &str) -> (u32, String) {
    let digits: String = name.chars().filter(|c| c.is_ascii_digit()).collect();
    (digits.parse().unwrap_or(u32::MAX), name.to_string())
}

fn run(mut locked_port: Option<String>, ctx: &Ctx, writer: &SharedWriter) {
    loop {
        let mut notified = false;
        // Why the locked port is not connected yet: `None` = not present,
        // `Some(reason)` = present but the open failed
        let mut wait_state: Option<String> = None;

        // Last candidate list reported (port, available); while every port
        // stays busy the scan repeats every 2 s and must not flood the log
        let mut last_list: Vec<(String, bool)> = Vec::new();

        let (port, port_name) = loop {
            if ctx.stopped() {
                return;
            }
            if let Some(ref target) = locked_port {
                let port_exists = serialport::available_ports()
                    .map(|ports| ports.into_iter().any(|p| p.port_name.eq_ignore_ascii_case(target)))
                    .unwrap_or(false);

                let state = if port_exists {
                    match try_open_port_at(target, ctx.baud) {
                        Ok(p) => break (p, target.clone()),
                        // The OS message ends with a period ("存取被拒。")
                        Err(e) => Some(
                            e.to_string().trim().trim_end_matches(['.', '。']).to_string(),
                        ),
                    }
                } else {
                    None
                };

                // Report once, and again whenever the reason changes
                if !notified || state != wait_state {
                    let ev = match &state {
                        None => Event::Waiting(target.clone()),
                        Some(reason) => Event::OpenFailed {
                            port: target.clone(),
                            reason: reason.clone(),
                        },
                    };
                    if !ctx.send(ev) {
                        return;
                    }
                    notified = true;
                    wait_state = state;
                }
            } else {
                let candidates = get_candidate_devices();
                if candidates.is_empty() {
                    last_list.clear();
                    if !notified {
                        if !ctx.send(Event::NoDevice) {
                            return;
                        }
                        notified = true;
                    }
                } else {
                    let mut list = Vec::new();
                    let mut chosen = None;
                    for dev in candidates {
                        let open_res = try_open_port_at(&dev.port_name, ctx.baud);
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
                    let key: Vec<(String, bool)> =
                        list.iter().map(|p| (p.port_name.clone(), p.available)).collect();
                    if key != last_list {
                        if !ctx.send(Event::PortList(list)) {
                            return;
                        }
                        last_list = key;
                    }

                    if let Some((port, name)) = chosen {
                        let _ = fs::write(get_config_path(), &name);
                        locked_port = Some(name.clone());
                        break (port, name);
                    } else {
                        if !ctx.send(Event::AllBusy) || !ctx.nap(Duration::from_secs(2)) {
                            return;
                        }
                        continue;
                    }
                }
            }

            if !ctx.nap(POLL_INTERVAL) {
                return;
            }
        };

        let alive = run_session(port, &port_name, ctx, writer);
        {
            let mut w = writer.lock().unwrap();
            if w.as_ref().is_some_and(|(g, _)| *g == ctx.gen) {
                *w = None;
            }
        }
        if !alive {
            return;
        }
        if !ctx.send(Event::Disconnected(port_name)) || !ctx.nap(POLL_INTERVAL) {
            return;
        }
    }
}

/// Read until the port fails. Returns false if the run was stopped or the UI
/// has gone away.
fn run_session(
    mut port: Box<dyn SerialPort>,
    port_name: &str,
    ctx: &Ctx,
    writer: &SharedWriter,
) -> bool {
    let log_path = prepare_log_path(port_name);
    let (mut file_logger, log_error) = match OpenOptions::new().create(true).append(true).open(&log_path) {
        Ok(file) => (Some(BufWriter::new(file)), None),
        Err(e) => (None, Some(e.to_string())),
    };
    // Absolute path for the status bar (canonicalize would add a \\?\ prefix on Windows)
    let log_path = std::env::current_dir().map(|d| d.join(&log_path)).unwrap_or(log_path);

    if !ctx.send(Event::Connected {
        port: port_name.to_string(),
        baud: ctx.baud,
        log_path,
        log_error,
    }) {
        return false;
    }

    // Windows serial handles are synchronous: a pending read blocks a write on
    // the cloned handle until it times out. Keep the read timeout short so key
    // input (written on the UI thread) is not stalled by up to 50 ms per key.
    let _ = port.set_timeout(READ_TIMEOUT);

    // Key input from the UI goes through a cloned handle
    *writer.lock().unwrap() = port.try_clone().ok().map(|p| (ctx.gen, p));

    let mut buf = [0u8; 1024];
    let mut splitter = LineSplitter::new();
    // When the latest bytes arrived; one timestamp per read
    let mut last_rx = timestamp::now_ms();

    loop {
        if ctx.stopped() {
            // Keep the unfinished line in the log file
            if let (Some(raw), Some(w)) = (splitter.finish(), file_logger.as_mut()) {
                let _ = writeln!(w, "{}", raw);
                let _ = w.flush();
            }
            return false;
        }
        // Only read when data is pending, so a blocked read never holds the
        // port's synchronous-I/O lock against the key-input writes
        let res = match port.bytes_to_read() {
            Ok(0) => {
                thread::sleep(Duration::from_millis(2));
                Err(io::Error::from(io::ErrorKind::TimedOut))
            }
            Ok(_) => port.read(&mut buf),
            Err(e) => Err(io::Error::from(e)),
        };
        match res {
            Ok(n) if n > 0 => {
                last_rx = timestamp::now_ms();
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
                if !lines.is_empty() && !ctx.send(Event::Lines(last_rx, lines)) {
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
                    if !ctx.send(Event::Partial(last_rx, raw)) {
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
        if !ctx.send(Event::Lines(last_rx, vec![raw])) {
            return false;
        }
    }
    true
}
