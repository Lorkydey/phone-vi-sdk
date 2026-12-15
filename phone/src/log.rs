//! Minimal append-only file logger for `MangoPhone.dll`.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Appends one timestamped diagnostic line to `data_dir/logs/host.log`.
pub fn log_line(data_dir: &Path, message: &str) {
    let log_path = data_dir.join("logs").join("host.log");
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log_path) {
        let _ = writeln!(file, "[{ts}] {message}");
    }
}
