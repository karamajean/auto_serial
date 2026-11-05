mod highlighter;
mod theme;

use chrono::Local;
use crossterm::cursor::MoveTo;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::style::Stylize;
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, Clear, ClearType, SetTitle};
use crossterm::ExecutableCommand;
use serialport::{SerialPort, SerialPortType};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, BufWriter, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use theme::Theme;

const BAUD: u32 = 115_200;
const POLL_INTERVAL: Duration = Duration::from_millis(200);
const CHIP_KEYWORDS: &[&str] = &["cp210", "ftdi", "ch340", "uart", "pl2303", "prolific"];
const EXCLUDE_KEYWORDS: &[&str] = &["bluetooth", "藍牙"];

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

#[derive(Clone, Debug)]
struct CandidateDevice {
    port_name: String,
    description: String,
}

// Locate .last_com adjacent to current binary
fn get_config_path() -> PathBuf {
    std::env::current_exe()
        .map(|p| p.with_file_name(".last_com"))
        .unwrap_or_else(|_| PathBuf::from(".last_com"))
}

// Check if port matches candidate criteria and extract readable description
fn parse_candidate(info: &serialport::SerialPortInfo) -> Option<CandidateDevice> {
    let lower_name = info.port_name.to_lowercase();
    if EXCLUDE_KEYWORDS.iter().any(|k| lower_name.contains(k)) {
        return None;
    }

    match &info.port_type {
        SerialPortType::UsbPort(usb) => {
            let mfg = usb.manufacturer.as_deref().unwrap_or("").trim();
            let prod = usb.product.as_deref().unwrap_or("").trim();
            let desc = match (mfg.is_empty(), prod.is_empty()) {
                (false, false) => format!("{} - {}", mfg, prod),
                (false, true) => mfg.to_string(),
                (true, false) => prod.to_string(),
                (true, true) => format!("USB VID:PID {:04X}:{:04X}", usb.vid, usb.pid),
            };

            let lower_desc = desc.to_lowercase();
            if EXCLUDE_KEYWORDS.iter().any(|k| lower_desc.contains(k)) {
                return None;
            }

            if usb.vid != 0 || CHIP_KEYWORDS.iter().any(|k| lower_desc.contains(k)) {
                Some(CandidateDevice {
                    port_name: info.port_name.clone(),
                    description: desc,
                })
            } else {
                None
            }
        }
        _ => None,
    }
}

// Get candidate devices with last used port prioritized at the front
fn get_candidate_devices() -> Vec<CandidateDevice> {
    let Ok(ports) = serialport::available_ports() else {
        return Vec::new();
    };

    let mut candidates: Vec<CandidateDevice> = ports
        .iter()
        .filter_map(parse_candidate)
        .collect();

    let cfg = get_config_path();
    if let Ok(last) = fs::read_to_string(&cfg) {
        let trimmed = last.trim();
        if let Some(pos) = candidates
            .iter()
            .position(|c| c.port_name.eq_ignore_ascii_case(trimmed))
        {
            let last_dev = candidates.remove(pos);
            candidates.insert(0, last_dev);
        }
    }

    candidates
}

fn try_open_port(port_name: &str) -> io::Result<Box<dyn SerialPort>> {
    serialport::new(port_name, BAUD)
        .timeout(Duration::from_millis(50))
        .open()
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))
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
) {
    let mut reader_port = match port.try_clone() {
        Ok(p) => p,
        Err(e) => {
            println!("[!] Failed to clone serial port handle: {}", e);
            return;
        }
    };

    // Sanitize port name to prevent Windows reserved name collisions (e.g. COM3) and illegal chars
    let safe_port = port_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect::<String>();

    let now_str = Local::now().format("%Y%m%d_%H%M%S");
    let pid = std::process::id();
    let log_dir = PathBuf::from("logs");
    let _ = fs::create_dir_all(&log_dir);

    // Prefix with serial_ to ensure Windows doesn't treat COMx as a reserved device
    let log_filename = format!("serial_{}_{}_pid{}.log", safe_port, now_str, pid);
    let log_path = log_dir.join(&log_filename);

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
        let mut leftover = Vec::new();
        let mut line_buffer = String::new();
        let mut stdout = io::stdout();

        let flush_complete_lines = |lines: &mut String, out: &mut io::Stdout, logger: &mut Option<BufWriter<fs::File>>| {
            while let Some(pos) = lines.find('\n') {
                let raw_line = lines[..pos].trim_end_matches('\r');
                let colored = highlighter::highlight_line(raw_line, &theme);
                // In terminal raw mode, explicit \r\n is required to prevent staircasing
                let _ = write!(out, "{}\r\n", colored);

                // Write raw line (without ANSI escape codes) to file
                if let Some(ref mut writer) = logger {
                    let _ = writeln!(writer, "{}", raw_line);
                }
                lines.drain(..=pos);
            }
            let _ = out.flush();
            if let Some(ref mut writer) = logger {
                let _ = writer.flush();
            }
        };

        while reader_session.load(Ordering::Relaxed) {
            match reader_port.read(&mut buf) {
                Ok(n) if n > 0 => {
                    leftover.extend_from_slice(&buf[..n]);
                    match std::str::from_utf8(&leftover) {
                        Ok(valid_str) => {
                            line_buffer.push_str(valid_str);
                            flush_complete_lines(&mut line_buffer, &mut stdout, &mut file_logger);
                            leftover.clear();
                        }
                        Err(e) => {
                            let valid_up_to = e.valid_up_to();
                            if valid_up_to > 0 {
                                if let Ok(valid_str) =
                                    std::str::from_utf8(&leftover[..valid_up_to])
                                {
                                    line_buffer.push_str(valid_str);
                                    flush_complete_lines(&mut line_buffer, &mut stdout, &mut file_logger);
                                }
                            }
                            if let Some(err_len) = e.error_len() {
                                leftover.drain(..valid_up_to + err_len);
                            } else {
                                leftover.drain(..valid_up_to);
                            }
                        }
                    }
                }
                Ok(_) => {}
                Err(ref e) if e.kind() == io::ErrorKind::TimedOut => {
                    // Flush trailing prompt text if no newlines received
                    if !line_buffer.is_empty() && !line_buffer.ends_with('\n') {
                        let raw = line_buffer.trim_end_matches('\r');
                        let colored = highlighter::highlight_line(raw, &theme);
                        let _ = write!(stdout, "{}", colored);
                        let _ = stdout.flush();

                        if let Some(ref mut writer) = file_logger {
                            let _ = write!(writer, "{}", raw);
                            let _ = writer.flush();
                        }
                        line_buffer.clear();
                    }
                }
                Err(_) => {
                    // Board disconnected or communication error
                    break;
                }
            }
        }

        // Flush any remaining text before terminating session
        if !line_buffer.is_empty() {
            let raw = line_buffer.trim_end_matches('\r');
            let colored = highlighter::highlight_line(raw, &theme);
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
                            if port.write_all(b"\x08").is_err() {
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
    let _ = io::stdout().execute(SetTitle("EVB Serial Log"));
    let mut locked_port: Option<String> = env::args().nth(1);
    let app_running = Arc::new(AtomicBool::new(true));

    while app_running.load(Ordering::SeqCst) {
        let mut notified = false;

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
                    if let Ok(p) = try_open_port(target) {
                        break (p, target.clone());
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

        let _ = io::stdout().execute(SetTitle(format!("EVB Serial Log - {}", port_name)));
        println!(
            "{} 已成功連線至 {}，開始接收 Log（{} 清除畫面，{} 退出）...",
            "●".with(theme.available),
            port_name.as_str().with(theme.hw_pin).bold(),
            "Ctrl+L".with(theme.title).bold(),
            "Ctrl+C".with(theme.title).bold()
        );

        run_session(opened_port, &port_name, Arc::clone(&app_running), theme);

        if app_running.load(Ordering::SeqCst) {
            println!(
                "\n{} 偵測到 {} 斷線（板子重上電中），將僅重連此埠號...\n",
                "[!]".with(theme.metric_warn).bold(),
                port_name.as_str().with(theme.hw_pin).bold()
            );
            thread::sleep(POLL_INTERVAL);
        }
    }

    let _ = io::stdout().execute(SetTitle("EVB Serial Log"));
    println!("\n{}", "已停止。".with(theme.text_dim));
}
