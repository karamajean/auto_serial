mod highlighter;
mod theme;

use auto_serial_core::backspace::Backspace;
use auto_serial_core::linesplit::LineSplitter;
use auto_serial_core::logfile::prepare_log_path;
use auto_serial_core::scan::{get_candidate_devices, get_config_path, try_open_port};
use crossterm::cursor::MoveTo;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::style::Stylize;
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, Clear, ClearType, SetTitle};
use crossterm::ExecutableCommand;
use serialport::SerialPort;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, BufWriter, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use theme::Theme;

const POLL_INTERVAL: Duration = Duration::from_millis(200);
/// Terminal title while not connected; " - COMx" is appended once connected
const BASE_TITLE: &str = concat!("AutoSerial v", env!("CARGO_PKG_VERSION"));

// RAII guard to safely restore terminal mode on drop
struct RawModeGuard;

impl RawModeGuard {
    fn new() -> io::Result<Self> {
        enable_raw_mode()?;
        Ok(Self)
    }
}

impl Drop for RawModeGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
    }
}

fn drain_input_events() {
    while event::poll(Duration::from_millis(0)).unwrap_or(false) {
        let _ = event::read();
    }
}

fn run_session(
    mut port: Box<dyn SerialPort>,
    port_name: &str,
    app_running: Arc<AtomicBool>,
    theme: Theme,
    backspace: Backspace,
) {
    // Windows serial handles are synchronous: a pending read blocks a write on
    // the cloned handle until it times out. Keep the read timeout short so key
    // input is not stalled by up to 50 ms per key.
    let _ = port.set_timeout(Duration::from_millis(5));

    let mut reader_port = match port.try_clone() {
        Ok(p) => p,
        Err(e) => {
            println!("[!] Failed to clone serial port handle: {}", e);
            return;
        }
    };

    let log_path = prepare_log_path(port_name);

    let mut file_logger = match OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
    {
        Ok(file) => {
            println!(
                "{} 日誌已同步寫入: {}\n",
                "✔".with(theme.available).bold(),
                log_path.display().to_string().with(theme.prompt)
            );
            Some(BufWriter::new(file))
        }
        Err(e) => {
            eprintln!("[!] 無法建立日誌檔案 {}: {}", log_path.display(), e);
            None
        }
    };

    let session_active = Arc::new(AtomicBool::new(true));
    let reader_session = Arc::clone(&session_active);

    // Background thread: read serial stream, line-buffer, highlight for stdout and write clean text to file
    let read_handle = thread::spawn(move || {
        let mut buf = [0u8; 1024];
        let mut splitter = LineSplitter::new();
        let mut stdout = io::stdout();

        while reader_session.load(Ordering::Relaxed) {
            // Only read when data is pending, so a blocked read never holds the
            // port's synchronous-I/O lock against the key-input writes
            let res = match reader_port.bytes_to_read() {
                Ok(0) => {
                    thread::sleep(Duration::from_millis(2));
                    Err(io::Error::from(io::ErrorKind::TimedOut))
                }
                Ok(_) => reader_port.read(&mut buf),
                Err(e) => Err(io::Error::from(e)),
            };
            match res {
                Ok(n) if n > 0 => {
                    splitter.push(&buf[..n], |raw_line| {
                        let colored = highlighter::highlight_line(raw_line, &theme);
                        // In terminal raw mode, explicit \r\n is required to prevent staircasing
                        let _ = write!(stdout, "{}\r\n", colored);

                        // Write raw line (without ANSI escape codes) to file
                        if let Some(ref mut writer) = file_logger {
                            let _ = writeln!(writer, "{}", raw_line);
                        }
                    });
                    let _ = stdout.flush();
                    if let Some(ref mut writer) = file_logger {
                        let _ = writer.flush();
                    }
                }
                Ok(_) => {}
                Err(ref e) if e.kind() == io::ErrorKind::TimedOut => {
                    // Flush trailing prompt text if no newlines received
                    if let Some(raw) = splitter.take_partial() {
                        let colored = highlighter::highlight_line(&raw, &theme);
                        let _ = write!(stdout, "{}", colored);
                        let _ = stdout.flush();

                        if let Some(ref mut writer) = file_logger {
                            let _ = write!(writer, "{}", raw);
                            let _ = writer.flush();
                        }
                    }
                }
                Err(_) => {
                    // Board disconnected or communication error
                    break;
                }
            }
        }

        // Flush any remaining text before terminating session
        if let Some(raw) = splitter.finish() {
            let colored = highlighter::highlight_line(&raw, &theme);
            let _ = write!(stdout, "{}\r\n", colored);
            let _ = stdout.flush();

            if let Some(ref mut writer) = file_logger {
                let _ = writeln!(writer, "{}", raw);
                let _ = writer.flush();
            }
        }

        reader_session.store(false, Ordering::Relaxed);
    });

    // Enter terminal raw mode and discard pending input buffer
    let guard = RawModeGuard::new();
    drain_input_events();

    // Foreground loop: capture raw key events and send to serial
    while session_active.load(Ordering::Relaxed) {
        if event::poll(Duration::from_millis(50)).unwrap_or(false) {
            if let Ok(Event::Key(key)) = event::read() {
                if key.kind == KeyEventKind::Press {
                    match key.code {
                        // Ctrl+C: Exit application (\x03 or Ctrl+C)
                        KeyCode::Char('c' | 'C') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                            app_running.store(false, Ordering::SeqCst);
                            session_active.store(false, Ordering::Relaxed);
                            break;
                        }
                        KeyCode::Char('\x03') => {
                            app_running.store(false, Ordering::SeqCst);
                            session_active.store(false, Ordering::Relaxed);
                            break;
                        }
                        // Ctrl+L: Clear terminal screen and scrollback buffer (\x0c or Ctrl+L)
                        KeyCode::Char('l' | 'L') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                            let mut stdout = io::stdout();
                            let _ = stdout.execute(Clear(ClearType::Purge));
                            let _ = stdout.execute(Clear(ClearType::All));
                            let _ = stdout.execute(MoveTo(0, 0));
                            let _ = stdout.write_all(b"\x1b[3J\x1b[2J\x1b[H");
                            let _ = stdout.flush();
                        }
                        KeyCode::Char('\x0c') => {
                            let mut stdout = io::stdout();
                            let _ = stdout.execute(Clear(ClearType::Purge));
                            let _ = stdout.execute(Clear(ClearType::All));
                            let _ = stdout.execute(MoveTo(0, 0));
                            let _ = stdout.write_all(b"\x1b[3J\x1b[2J\x1b[H");
                            let _ = stdout.flush();
                        }
                        KeyCode::Char(c) => {
                            let mut b = [0u8; 4];
                            let s = c.encode_utf8(&mut b);
                            if port.write_all(s.as_bytes()).is_err() {
                                break;
                            }
                        }
                        KeyCode::Enter => {
                            if port.write_all(b"\r").is_err() {
                                break;
                            }
                        }
                        KeyCode::Backspace => {
                            if port.write_all(&[backspace.byte()]).is_err() {
                                break;
                            }
                        }
                        KeyCode::Tab => {
                            if port.write_all(b"\t").is_err() {
                                break;
                            }
                        }
                        KeyCode::Esc => {
                            if port.write_all(b"\x1b").is_err() {
                                break;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    session_active.store(false, Ordering::Relaxed);
    drop(guard); // Restore raw mode before printing disconnection logs
    let _ = read_handle.join();
}

fn main() {
    let theme = theme::THEME_CATPPUCCIN;
    let _ = io::stdout().execute(SetTitle(BASE_TITLE));
    // `--backspace=8` / `--backspace=127` picks the Backspace byte (default 0x7f);
    // the first other argument is the port
    let mut backspace = Backspace::default();
    let mut locked_port: Option<String> = None;
    for arg in env::args().skip(1) {
        if let Some(v) = arg.strip_prefix("--backspace=") {
            match Backspace::parse(v) {
                Some(b) => backspace = b,
                None => {
                    eprintln!("--backspace 只接受 127 或 8，收到: {}", v);
                    return;
                }
            }
        } else if locked_port.is_none() {
            locked_port = Some(arg);
        }
    }
    let app_running = Arc::new(AtomicBool::new(true));

    while app_running.load(Ordering::SeqCst) {
        let mut notified = false;
        let mut open_error: Option<String> = None;

        let (opened_port, port_name) = loop {
            if !app_running.load(Ordering::SeqCst) {
                println!("\n{}", "已停止。".with(theme.text_dim));
                return;
            }

            if let Some(ref target) = locked_port {
                if !notified {
                    println!(
                        "{} 正在等待 {} 上線並連線...",
                        "◌".with(theme.prompt),
                        target.as_str().with(theme.hw_pin).bold()
                    );
                    notified = true;
                }

                // Check if target port exists in available ports
                let port_exists = serialport::available_ports()
                    .map(|ports| ports.into_iter().any(|p| p.port_name.eq_ignore_ascii_case(target)))
                    .unwrap_or(false);

                if port_exists {
                    match try_open_port(target) {
                        Ok(p) => break (p, target.clone()),
                        Err(e) => {
                            // Present but cannot be opened: say why, once per reason
                            // The OS message ends with a period ("存取被拒。")
                            let reason =
                                e.to_string().trim().trim_end_matches(['.', '。']).to_string();
                            if open_error.as_deref() != Some(reason.as_str()) {
                                println!(
                                    "{} 無法開啟 {}: {}，持續重試中...",
                                    "⚠".with(theme.metric_warn),
                                    target.as_str().with(theme.hw_pin).bold(),
                                    reason
                                );
                                open_error = Some(reason);
                            }
                        }
                    }
                }
            } else {
                let candidates = get_candidate_devices();
                if candidates.is_empty() {
                    if !notified {
                        println!(
                            "{} 未偵測到相容的序列埠裝置，持續搜尋中...",
                            "◌".with(theme.prompt)
                        );
                        notified = true;
                    }
                } else {
                    println!("{}", "─".repeat(50).with(theme.border));
                    println!(
                        " {} {}",
                        "◆".with(theme.title),
                        "偵測到以下符合條件的裝置清單：".with(theme.title).bold()
                    );
                    let mut chosen = None;

                    for (idx, dev) in candidates.iter().enumerate() {
                        let open_res = try_open_port(&dev.port_name);
                        let is_free = open_res.is_ok();
                        let status_str = if is_free {
                            " [可連線] ".on(theme.available).black().bold().to_string()
                        } else {
                            " [已被佔用 / 存取被拒] ".on(theme.busy).black().bold().to_string()
                        };
                        println!(
                            "  [{}] {} ({}) {}",
                            (idx + 1).to_string().with(theme.hex_header).bold(),
                            dev.port_name.as_str().with(theme.hw_pin).bold(),
                            dev.description.as_str().with(theme.metric_label),
                            status_str
                        );

                        if is_free && chosen.is_none() {
                            chosen = Some((open_res.unwrap(), dev.clone()));
                        }
                    }
                    println!("{}", "─".repeat(50).with(theme.border));

                    if let Some((port, dev)) = chosen {
                        println!(
                            "{} 自動鎖定並連線至可用裝置: {} ({})",
                            "✔".with(theme.available).bold(),
                            dev.port_name.as_str().with(theme.hw_pin).bold(),
                            dev.description.as_str().with(theme.metric_label)
                        );
                        let _ = fs::write(get_config_path(), &dev.port_name);
                        locked_port = Some(dev.port_name.clone());
                        break (port, dev.port_name);
                    } else {
                        println!(
                            "{} 所有符合條件的裝置皆已被佔用，2 秒後重新掃描...\n",
                            "⚠".with(theme.metric_warn)
                        );
                        thread::sleep(Duration::from_secs(2));
                        continue;
                    }
                }
            }

            thread::sleep(POLL_INTERVAL);
        };

        let _ = io::stdout().execute(SetTitle(format!("{} - {}", BASE_TITLE, port_name)));
        println!(
            "{} 已成功連線至 {}，開始接收 Log（{} 清除畫面，{} 退出）...",
            "●".with(theme.available),
            port_name.as_str().with(theme.hw_pin).bold(),
            "Ctrl+L".with(theme.title).bold(),
            "Ctrl+C".with(theme.title).bold()
        );

        run_session(opened_port, &port_name, Arc::clone(&app_running), theme, backspace);

        if app_running.load(Ordering::SeqCst) {
            println!(
                "\n{} 偵測到 {} 斷線（板子重上電中），將僅重連此埠號...\n",
                "[!]".with(theme.metric_warn).bold(),
                port_name.as_str().with(theme.hw_pin).bold()
            );
            thread::sleep(POLL_INTERVAL);
        }
    }

    let _ = io::stdout().execute(SetTitle(BASE_TITLE));
    println!("\n{}", "已停止。".with(theme.text_dim));
}
