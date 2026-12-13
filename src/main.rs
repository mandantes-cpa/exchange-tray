#![windows_subsystem = "windows"]

mod config;
mod display;
mod link;
mod log;
mod state;
mod store;
mod symbols;
mod widget;
mod win32;
mod win;

use std::sync::Arc;

/// Read back out of the built exe by installer/build.ps1, which refuses to
/// package a binary that came from another version of Cargo.toml: a stale
/// `target/release` copy is how the 0.2.0 window once shipped under a 0.1.0
/// number. Kept in the binary even though nothing in the program reads it,
/// because the packager is its only reader.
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
        log::note(text);
    }

    // The last rate and the currency list from the previous run, so the readout
    // is filled before the connection is even made.
    let (codes, _codes_at) = store::load_codes();
    let shared = Arc::new(state::Shared::cold_start(
        cfg.clone(),
        notice,
        store::load_quote(),
        codes,
    ));

    let net = link::start(Arc::clone(&shared));

    unsafe {
        win::run(cfg, shared, net);
    }
}
