use serialport::{SerialPort, SerialPortType};
use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

pub const BAUD: u32 = 115_200;
const CHIP_KEYWORDS: &[&str] = &["cp210", "ftdi", "ch340", "uart", "pl2303", "prolific"];
const EXCLUDE_KEYWORDS: &[&str] = &["bluetooth", "藍牙"];

#[derive(Clone, Debug)]
pub struct CandidateDevice {
    pub port_name: String,
    pub description: String,
}

// Locate .last_com adjacent to current binary
pub fn get_config_path() -> PathBuf {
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
pub fn get_candidate_devices() -> Vec<CandidateDevice> {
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

pub fn try_open_port(port_name: &str) -> io::Result<Box<dyn SerialPort>> {
    try_open_port_at(port_name, BAUD)
}

/// Same as [`try_open_port`] with a caller-chosen baud rate (GUI)
pub fn try_open_port_at(port_name: &str, baud: u32) -> io::Result<Box<dyn SerialPort>> {
    serialport::new(port_name, baud)
        .timeout(Duration::from_millis(50))
        .open()
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))
}
