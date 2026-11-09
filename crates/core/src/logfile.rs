use chrono::Local;
use std::fs;
use std::path::PathBuf;

/// Build `logs/serial_{port}_{YYYYMMDD_HHMMSS}_pid{PID}.log` (relative to the
/// current working directory) and make sure the `logs` directory exists.
pub fn prepare_log_path(port_name: &str) -> PathBuf {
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
    log_dir.join(&log_filename)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_port_name() {
        let name = prepare_log_path("/dev/ttyUSB0")
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert!(name.starts_with("serial__dev_ttyUSB0_"));
        assert!(name.ends_with(&format!("_pid{}.log", std::process::id())));
    }
}
