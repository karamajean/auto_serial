use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, SetTitle};
use crossterm::ExecutableCommand;
use serialport::{SerialPort, SerialPortType};
use std::fs;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

const BAUD: u32 = 115_200;
const POLL_INTERVAL: Duration = Duration::from_millis(200);
const CHIP_KEYWORDS: &[&str] = &["cp210", "ftdi", "ch340", "uart"];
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

// Locate .last_com adjacent to current binary
fn get_config_path() -> PathBuf {
    std::env::current_exe()
        .map(|p| p.with_file_name(".last_com"))
        .unwrap_or_else(|_| PathBuf::from(".last_com"))
}

// Check if port matches candidate criteria
fn is_candidate(port_name: &str, port_type: &SerialPortType) -> bool {
    let lower_name = port_name.to_lowercase();
    if EXCLUDE_KEYWORDS.iter().any(|k| lower_name.contains(k)) {
        return false;
    }

    match port_type {
        SerialPortType::UsbPort(info) => {
            let desc = format!(
                "{} {}",
                info.manufacturer.as_deref().unwrap_or(""),
                info.product.as_deref().unwrap_or("")
            )
            .to_lowercase();

            if EXCLUDE_KEYWORDS.iter().any(|k| desc.contains(k)) {
                return false;
            }

            info.vid != 0 || CHIP_KEYWORDS.iter().any(|k| desc.contains(k))
        }
        _ => false,
    }
}

// Scan ports with preference for last connected port
fn find_port() -> Option<String> {
    let ports = serialport::available_ports().ok()?;
    let candidates: Vec<String> = ports
        .into_iter()
        .filter(|p| is_candidate(&p.port_name, &p.port_type))
        .map(|p| p.port_name)
        .collect();

    if candidates.is_empty() {
        return None;
    }

    let cfg = get_config_path();
    if let Ok(last) = fs::read_to_string(&cfg) {
        let trimmed = last.trim();
        if candidates.iter().any(|c| c == trimmed) {
            return Some(trimmed.to_string());
        }
    }

    candidates.first().cloned()
}

fn drain_input_events() {
    while event::poll(Duration::from_millis(0)).unwrap_or(false) {
        let _ = event::read();
    }
}

fn run_session(mut port: Box<dyn SerialPort>, app_running: Arc<AtomicBool>) {
    let mut reader_port = match port.try_clone() {
        Ok(p) => p,
        Err(e) => {
            println!("[!] Failed to clone serial port handle: {}", e);
            return;
        }
    };

    let session_active = Arc::new(AtomicBool::new(true));
    let reader_session = Arc::clone(&session_active);

    // Background thread: read serial stream and output to stdout with incremental UTF-8 parsing
    let read_handle = thread::spawn(move || {
        let mut buf = [0u8; 1024];
        let mut leftover = Vec::new();
        let mut stdout = io::stdout();

        while reader_session.load(Ordering::Relaxed) {
            match reader_port.read(&mut buf) {
                Ok(n) if n > 0 => {
                    leftover.extend_from_slice(&buf[..n]);
                    match std::str::from_utf8(&leftover) {
                        Ok(valid_str) => {
                            print!("{}", valid_str);
                            let _ = stdout.flush();
                            leftover.clear();
                        }
                        Err(e) => {
                            let valid_up_to = e.valid_up_to();
                            if valid_up_to > 0 {
                                if let Ok(valid_str) =
                                    std::str::from_utf8(&leftover[..valid_up_to])
                                {
                                    print!("{}", valid_str);
                                    let _ = stdout.flush();
                                }
                            }
                            if let Some(err_len) = e.error_len() {
                                // Discard broken byte sequence
                                leftover.drain(..valid_up_to + err_len);
                            } else {
                                // Retain incomplete trailing bytes for next chunk
                                leftover.drain(..valid_up_to);
                            }
                        }
                    }
                }
                Ok(_) => {}
                Err(ref e) if e.kind() == io::ErrorKind::TimedOut => {}
                Err(_) => {
                    // Board disconnected or communication error
                    break;
                }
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
                        KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                            app_running.store(false, Ordering::SeqCst);
                            session_active.store(false, Ordering::Relaxed);
                            break;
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
                        _ => {} // Skip arrow / functional keys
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
    let _ = io::stdout().execute(SetTitle("EVB Serial Log"));
    let app_running = Arc::new(AtomicBool::new(true));

    while app_running.load(Ordering::SeqCst) {
        println!("正在搜尋可用 COM 埠...");
        let port_name = loop {
            if !app_running.load(Ordering::SeqCst) {
                println!("\n已停止。");
                return;
            }
            if let Some(p) = find_port() {
                break p;
            }
            thread::sleep(POLL_INTERVAL);
        };

        println!("鎖定 COM 埠: {}，準備連線...", port_name);
        let _ = fs::write(get_config_path(), &port_name);

        match serialport::new(&port_name, BAUD)
            .timeout(Duration::from_millis(50))
            .open()
        {
            Ok(port) => {
                println!(
                    "已成功連線至 {}，開始接收 Log（鍵盤按鍵會直接送到板子，Ctrl+C 退出）...\n",
                    port_name
                );
                run_session(port, Arc::clone(&app_running));
                if app_running.load(Ordering::SeqCst) {
                    println!(
                        "\n[!] 偵測到 {} 斷線（板子重上電中），正在重新搜尋埠號...\n",
                        port_name
                    );
                    thread::sleep(POLL_INTERVAL);
                }
            }
            Err(e) => {
                println!("[!] 無法開啟 {}：{}\n    1 秒後重試...", port_name, e);
                thread::sleep(Duration::from_secs(1));
            }
        }
    }

    println!("\n已停止。");
}
