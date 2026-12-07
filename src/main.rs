#![windows_subsystem = "windows"]

mod config;
mod fetch;
mod log;
mod rates;
mod symbols;
mod token;
mod widget;
mod win32;
mod win;
mod worker;

use std::sync::{mpsc, Arc};
use std::time::Duration;

/// Read back out of the built exe by installer/build.ps1, which refuses to package a
/// binary that came from another version of Cargo.toml: a stale `target/release` copy
/// is how the 0.2.0 window once shipped under a 0.1.0 number. Kept in the binary even
/// though nothing in the program reads it, because the packager is its only reader.
#[used]
static BUILD_STAMP: &[u8] = concat!("ExchangeTray-Version:", env!("CARGO_PKG_VERSION")).as_bytes();

fn main() {
    // With `panic = "abort"` a bad state would otherwise leave no trace at all.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::note(&format!("panic: {info}"));
        default_hook(info);
    }));

    unsafe {
        if win::handoff_to_existing() {
            return;
        }
    }

    let (cfg, notice) = config::Config::load_or_create();
    if let Some(text) = notice.as_deref() {
        // Each notice names config.toml itself, so the path is not repeated.
        log::note(text);
    }
    cfg.migrate_plaintext_token();

    let shared = Arc::new(worker::Shared::cold_start(cfg.clone(), notice));
    let (tx, rx) = mpsc::channel();
    let interval = Duration::from_secs(cfg.refresh_minutes.clamp(5, 24 * 60) * 60);
    worker::spawn(Arc::clone(&shared), rx, interval);

    unsafe {
        win::run(cfg, shared, tx);
    }
}
