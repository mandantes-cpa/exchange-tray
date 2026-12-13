//! One append-only line per unusual event, so a problem leaves a trace.
//!
//! The app runs with no console and `panic = "abort"`, so without this a bad
//! state would simply make the widget disappear.

use std::io::Write;

use crate::config::Config;

const LIMIT: u64 = 128 * 1024;

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn path() -> std::path::PathBuf {
    Config::local_dir().join("exchange-tray.log")
}

pub fn note(text: &str) {
    let path = path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // Bounded without a rotating logger: one eventful week is a few KB.
    if std::fs::metadata(&path).map(|m| m.len() > LIMIT).unwrap_or(false) {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(
            file,
            "{} {text}",
            crate::display::fmt_utc(now_unix())
        );
    }
}
