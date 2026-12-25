#![windows_subsystem = "windows"]

mod config;
mod currencies;
mod display;
mod link;
mod log;
mod state;
mod store;
mod symbols;
mod ui;
mod update;
mod widget;
mod win32;
mod win;

use std::sync::Arc;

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

    let (cfg, notice, first_run) = config::Config::load_or_create();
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
        win::run(cfg, shared, net, first_run);
    }
}
