//! What the app knows, shared between the window and the connection thread.
//!
//! One mutex holds the rate, the currency list and the state of the link; one
//! counter says when any of it changed, so an idle tick of the window can tell
//! that there is nothing to redraw without comparing strings.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use crate::config::Config;
use crate::display::{self, Display};

/// The currencies the menu offers before the rest: the pair in use, then the
/// ones most people watching a rate reach for.
pub const MAJORS: &[&str] = &[
    "USD", "EUR", "GBP", "JPY", "PHP", "AUD", "CAD", "CHF", "CNY", "INR", "SGD", "HKD",
];

/// One rate as the feed reported it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Quote {
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    pub rate: f64,
    /// When Wise made the quote, in Unix seconds.
    #[serde(default)]
    pub stamp: u64,
    /// The rate before this one, so the arrow has a direction.
    #[serde(default)]
    pub prev: Option<f64>,
}

/// Where the link to the feed stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Link {
    /// No feed address is set, so there is nothing to connect to.
    Idle,
    Connecting,
    Live,
    /// Disconnected, waiting to try again.
    Waiting,
}

impl Link {
    pub fn status(self) -> &'static str {
        match self {
            Link::Idle => "no feed address set",
            Link::Connecting => "connecting",
            Link::Live => "live",
            Link::Waiting => "not connected",
        }
    }
}

struct Inner {
    quote: Option<Quote>,
    codes: Vec<String>,
    link: Link,
    /// The last thing that went wrong, shown after the tooltip's own text.
    error: Option<String>,
    /// When the last message from the feed arrived.
    seen: u64,
    /// When the feed's monitor last said it ran a check, 0 when it never has.
    checked: u64,
    /// Something to tell the user that no reconnect will fix, e.g. an
    /// unreadable config.toml.
    notice: Option<String>,
}

pub struct Shared {
    inner: Mutex<Inner>,
    /// Bumped on every state change so the window knows to repaint.
    pub version: AtomicU64,
    cfg: Mutex<Config>,
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// How long the last number may stand after the connection goes before it is marked.
const MAX_SILENCE: u64 = 600;

/// How long the feed may go without a check before the rate is marked.
///
/// The cron runs once a minute, so three silent minutes mean the monitor stopped,
/// not that the market is quiet.
const CHECK_SILENCE: u64 = 180;

impl Shared {
    pub fn cold_start(
        cfg: Config,
        notice: Option<String>,
        quote: Option<Quote>,
        codes: Vec<String>,
    ) -> Shared {
        Shared {
            inner: Mutex::new(Inner {
                quote,
                codes,
                link: Link::Idle,
                error: None,
                // Nothing has been heard yet, so a cached rate is unconfirmed
                // until the first message arrives.
                seen: 0,
                checked: 0,
                notice,
            }),
            version: AtomicU64::new(0),
            cfg: Mutex::new(cfg),
        }
    }

    pub fn config(&self) -> Config {
        self.cfg.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Keep the window pointed at the pair currently on screen.
    pub fn set_config(&self, cfg: Config) {
        *self.cfg.lock().unwrap_or_else(|e| e.into_inner()) = cfg;
        self.bump();
    }

    /// A new rate, or the same one confirmed by a fresh connection.
    pub fn set_quote(&self, quote: Quote) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.quote = Some(quote);
        guard.seen = now_unix();
        guard.error = None;
        drop(guard);
        self.bump();
    }

    pub fn set_codes(&self, codes: Vec<String>) {
        if codes.is_empty() {
            return;
        }
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).codes = codes;
        self.bump();
    }

    pub fn set_link(&self, link: Link) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.link == link {
            return;
        }
        guard.link = link;
        // A new connection starts the check timer again: the first check of a
        // fresh link is due within a minute, and an old timestamp would mark the
        // number stale the moment it reconnects.
        if link == Link::Live && guard.checked != 0 {
            guard.checked = now_unix();
        }
        drop(guard);
        self.bump();
    }

    /// The feed's monitor ran a check. No version bump: the window asks
    /// `is_stale` on every two-second tick, and a message a minute is not a repaint.
    pub fn note_check(&self, at: u64) {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).checked = at;
    }

    pub fn set_error(&self, error: Option<String>) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        // A retry that fails the same way says nothing new: no repaint, no
        // tooltip rewrite, no Shell_NotifyIcon call once a minute.
        if guard.error == error {
            return;
        }
        guard.error = error;
        drop(guard);
        self.bump();
    }

    /// Back from sleep or a lock: the connection is about to be remade.
    ///
    /// The number was current when the screen went off, and the reconnect takes
    /// a moment. Restarting both timers here stops the readout turning grey in
    /// the second before the first message of the new link arrives, which would
    /// be a flicker rather than a fact. A feed that never sends `checked` stays
    /// untouched, as everywhere else.
    pub fn restart_checks(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let now = now_unix();
        if guard.checked != 0 {
            guard.checked = now;
        }
        guard.seen = now;
        drop(guard);
        self.bump();
    }

    /// The pair changed: the previous rate belongs to the old pair and says
    /// nothing about the new one.
    pub fn forget_prev(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(quote) = guard.quote.as_mut() {
            quote.prev = None;
        }
        drop(guard);
        self.bump();
    }

    fn bump(&self) {
        self.version.fetch_add(1, Ordering::Relaxed);
    }

    pub fn link(&self) -> Link {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).link
    }

    /// The currency list: the pair in use and the majors at the top, then
    /// everything Wise trades, alphabetically.
    pub fn codes(&self) -> Vec<String> {
        let cfg = self.config();
        let mut head: Vec<String> = Vec::with_capacity(2 + MAJORS.len());
        for code in std::iter::once(cfg.from.clone())
            .chain(std::iter::once(cfg.to.clone()))
            .chain(MAJORS.iter().map(|code| (*code).to_string()))
        {
            if !head.contains(&code) {
                head.push(code);
            }
        }
        let mut rest = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .codes
            .clone();
        rest.sort();
        rest.retain(|code| !head.contains(code));
        head.extend(rest);
        head
    }

    /// Whether there is a rate for the pair on screen.
    pub fn has_rate(&self) -> bool {
        let cfg = self.config();
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .quote
            .as_ref()
            .is_some_and(|quote| quote.from == cfg.from && quote.to == cfg.to)
    }

    /// The quote for the pair on screen, with the rate before it.
    fn quote_for(&self, cfg: &Config) -> (Option<f64>, Option<f64>, Option<u64>) {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        match guard.quote.as_ref() {
            Some(quote) if quote.from == cfg.from && quote.to == cfg.to => {
                (Some(quote.rate), quote.prev, Some(quote.stamp))
            }
            _ => (None, None, None),
        }
    }

    /// Whether the rate on screen counts as stale right now.
    ///
    /// The window asks this on every tick, so it is deliberately the cheap half
    /// of `describe`: no formatting, no allocation, and the same rule, so the two
    /// cannot disagree about the stale mark.
    pub fn is_stale(&self) -> bool {
        let cfg = self.config();
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let now = now_unix();
        let Some(quote) = guard.quote.as_ref() else {
            return true;
        };
        if quote.from != cfg.from || quote.to != cfg.to {
            return true;
        }
        stale_reason(quote, guard.link, guard.seen, guard.checked, now).is_some()
    }

    /// Seconds since the rate on screen last changed.
    pub fn age_secs(&self) -> u64 {
        let cfg = self.config();
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        match guard.quote.as_ref() {
            Some(quote) if quote.from == cfg.from && quote.to == cfg.to => {
                now_unix().saturating_sub(quote.stamp)
            }
            _ => 0,
        }
    }

    pub fn describe(&self, cfg: &Config) -> Display {
        let (value, previous, stamp) = self.quote_for(cfg);
        let (link, seen, checked, error, notice) = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            (
                guard.link,
                guard.seen,
                guard.checked,
                guard.error.clone(),
                guard.notice.clone(),
            )
        };
        let now = now_unix();
        let stale = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            match guard.quote.as_ref() {
                Some(quote) if quote.from == cfg.from && quote.to == cfg.to => {
                    stale_reason(quote, link, seen, checked, now)
                }
                _ => Some("no rate yet"),
            }
        };

        let line = display::line(
            &cfg.from,
            &cfg.to,
            value,
            previous,
            cfg.decimals,
            cfg.show_pair,
            cfg.symbols,
            cfg.show_trend,
            stale.is_some(),
        );
        // The notice goes first: the tooltip is cut at 250 characters and the
        // tail is what gets lost.
        let full_error = match (notice, error) {
            (Some(text), Some(why)) => Some(format!("{text} · {why}")),
            (Some(text), None) => Some(text),
            (None, Some(why)) => Some(why),
            (None, None) => None,
        };
        let tooltip = display::tooltip(
            &cfg.from,
            &cfg.to,
            value,
            cfg.decimals,
            stamp,
            link.status(),
            stale,
            full_error.as_deref(),
            now,
        );
        Display { line, tooltip }
    }

    /// The readout as `cfg` would draw it, for the settings window's preview.
    ///
    /// A pair with no rate yet borrows the last rate on screen, or a plain
    /// sample when there is none, so a change of label or decimals is visible
    /// before it is saved. No stale mark: the preview shows the shape only.
    /// The arrow only shows when the rate moves, so when the toggle is on and
    /// there is no move to show, the preview uses an upward sample arrow.
    pub fn preview(&self, cfg: &Config) -> String {
        let (value, previous, _stamp) = self.quote_for(cfg);
        let rate = value.or_else(|| {
            self.inner
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .quote
                .as_ref()
                .map(|quote| quote.rate)
        });
        let mut line = display::line(
            &cfg.from,
            &cfg.to,
            rate.or(Some(1.0)),
            previous,
            cfg.decimals,
            cfg.show_pair,
            cfg.symbols,
            cfg.show_trend,
            false,
        );
        if cfg.show_trend && !line.ends_with('\u{2197}') && !line.ends_with('\u{2198}') {
            line.push_str(" \u{2197}");
        }
        line
    }
}

/// Why a rate should be marked as stale, if it should be.
///
/// Silence is not staleness. A weekend rate can hold still for two days, and the
/// feed answers that with silence because there is nothing to send. So the age of
/// the quote says nothing about whether the number is current: only the state of
/// the connection does, and the feed's own word that it is still checking. The
/// tooltip still names the quote's own time, so an old stamp can be read where it
/// matters.
fn stale_reason(
    _quote: &Quote,
    link: Link,
    seen: u64,
    checked: u64,
    now: u64,
) -> Option<&'static str> {
    if link == Link::Live {
        // Connected and quiet is normal. Connected with no check for three
        // minutes means the monitor stopped, and its silence now proves nothing.
        // `checked` is 0 when the feed never sends a check at all: a Worker older
        // than this app must not look broken.
        if checked != 0 && now.saturating_sub(checked) > CHECK_SILENCE {
            return Some("the feed has not checked for three minutes");
        }
        return None;
    }
    if now.saturating_sub(seen) > MAX_SILENCE {
        return Some("not connected to the feed");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quote(rate: f64, stamp: u64) -> Quote {
        Quote {
            from: "USD".to_string(),
            to: "PHP".to_string(),
            rate,
            stamp,
            prev: None,
        }
    }

    fn shared(quote: Option<Quote>) -> Shared {
        Shared::cold_start(Config::default(), None, quote, Vec::new())
    }

    #[test]
    fn a_rate_from_another_pair_is_not_shown_for_this_one() {
        let shared = shared(Some(Quote {
            from: "EUR".to_string(),
            to: "USD".to_string(),
            ..quote(1.1, now_unix())
        }));
        let shown = shared.describe(&Config::default());
        assert_eq!(shown.line, "—");
        assert!(shared.is_stale());
    }

    #[test]
    fn a_fresh_rate_is_shown_and_is_not_marked() {
        let shared = shared(Some(quote(64.09, now_unix())));
        shared.set_link(Link::Live);
        let shown = shared.describe(&Config::default());
        assert_eq!(shown.line, "USD/PHP 64.0900");
        assert!(!shared.is_stale(), "{}", shown.tooltip);
        assert!(shown.tooltip.contains("· live"), "{}", shown.tooltip);
    }

    #[test]
    fn silence_while_connected_is_not_staleness() {
        // A flat market: no message for an hour, but the link is up.
        let shared = shared(Some(quote(64.09, now_unix() - 3600)));
        shared.set_link(Link::Live);
        assert!(!shared.is_stale());
    }

    /// A cached rate from a previous run counts as unconfirmed until the feed
    /// speaks, so a machine that starts with no network shows the mark.
    #[test]
    fn a_cached_rate_is_marked_until_the_feed_speaks() {
        let shared = shared(Some(quote(64.09, now_unix() - 3600)));
        shared.set_link(Link::Waiting);
        let shown = shared.describe(&Config::default());
        assert!(shown.line.ends_with('·'), "{}", shown.line);
        assert!(shown.tooltip.contains("STALE"), "{}", shown.tooltip);

        // The first message from the feed clears it.
        shared.set_link(Link::Live);
        assert!(!shared.is_stale());
    }

    /// The bug this rule exists for: a rate that held still all weekend is not
    /// out of date just because nobody has said anything for two days.
    #[test]
    fn a_rate_two_days_old_is_not_marked_while_the_feed_is_connected() {
        let shared = shared(Some(quote(64.09, now_unix() - 48 * 3600)));
        shared.set_link(Link::Live);
        let shown = shared.describe(&Config::default());
        assert!(!shared.is_stale(), "{}", shown.tooltip);
        assert_eq!(shown.line, "USD/PHP 64.0900");
        // The quote's own time is still in the tooltip, where it can be read.
        assert!(shown.tooltip.contains("as of "), "{}", shown.tooltip);
    }

    #[test]
    fn a_live_link_goes_stale_when_the_feed_stops_checking() {
        let shared = shared(Some(quote(64.09, now_unix())));
        shared.set_link(Link::Live);
        shared.note_check(now_unix() - 181);

        assert!(shared.is_stale());
        let shown = shared.describe(&Config::default());
        assert!(shown.line.ends_with('·'), "{}", shown.line);
        assert!(
            shown.tooltip.contains("the feed has not checked for three minutes"),
            "{}",
            shown.tooltip
        );
    }

    #[test]
    fn a_running_monitor_keeps_the_rate_live() {
        let shared = shared(Some(quote(64.09, now_unix())));
        shared.set_link(Link::Live);
        shared.note_check(now_unix());
        assert!(!shared.is_stale());
    }

    #[test]
    fn a_reconnect_restarts_the_check_timer() {
        let shared = shared(Some(quote(64.09, now_unix())));
        shared.set_link(Link::Live);
        shared.note_check(now_unix() - 1000);
        assert!(shared.is_stale());

        shared.set_link(Link::Waiting);
        shared.set_link(Link::Live);
        assert!(
            !shared.is_stale(),
            "the first check of a new link is due within a minute"
        );
    }

    #[test]
    fn a_feed_that_never_sends_a_check_is_not_marked() {
        // A Worker older than this app sends no checks; that is not a fault.
        let shared = shared(Some(quote(64.09, now_unix())));
        shared.set_link(Link::Live);
        assert!(!shared.is_stale());
    }

    #[test]
    fn a_link_that_just_went_down_does_not_mark_the_rate_yet() {
        let shared = shared(None);
        shared.set_quote(quote(64.09, now_unix()));
        shared.set_link(Link::Live);
        shared.set_link(Link::Waiting);
        assert!(
            !shared.is_stale(),
            "a reconnect in the first seconds is not a stale number"
        );
    }

    #[test]
    fn the_menu_puts_the_pair_first_and_never_repeats_a_code() {
        let shared = Shared::cold_start(
            Config::default(),
            None,
            None,
            vec!["PHP".to_string(), "EUR".to_string(), "AUD".to_string(), "USD".to_string()],
        );
        let codes = shared.codes();
        assert_eq!(&codes[..2], &["USD", "PHP"]);
        assert_eq!(codes.iter().filter(|code| *code == "USD").count(), 1);
        assert!(codes.contains(&"AUD".to_string()));
    }

    /// Back from a long sleep: the old timestamps would mark the number in the
    /// moment before the first message of the new link arrived.
    #[test]
    fn a_resume_does_not_mark_a_number_that_was_current_before_the_sleep() {
        let shared = shared(Some(quote(64.09, now_unix() - 8 * 3600)));
        shared.set_link(Link::Live);
        shared.note_check(now_unix() - 8 * 3600);
        assert!(shared.is_stale(), "eight hours of silence is a stop");

        shared.restart_checks();
        assert!(
            !shared.is_stale(),
            "the first check of the new link is due within a minute"
        );
    }

    #[test]
    fn the_tooltip_names_the_feed_error_and_drops_it_when_it_clears() {
        let shared = shared(Some(quote(64.09, now_unix())));
        shared.set_link(Link::Live);
        shared.note_check(now_unix());
        shared.set_error(Some("Wise answered HTTP 429".to_string()));
        let shown = shared.describe(&Config::default());
        assert!(
            shown.tooltip.contains("live · Wise answered HTTP 429"),
            "{}",
            shown.tooltip
        );

        shared.set_error(None);
        assert!(
            !shared.describe(&Config::default()).tooltip.contains("429"),
            "a working check clears the old reason"
        );
    }

    #[test]
    fn the_same_error_twice_does_not_repaint() {
        let shared = shared(None);
        shared.set_error(Some("no answer from the feed".to_string()));
        let before = shared.version.load(Ordering::Relaxed);
        shared.set_error(Some("no answer from the feed".to_string()));
        assert_eq!(shared.version.load(Ordering::Relaxed), before);
        shared.set_error(Some("cannot connect".to_string()));
        assert_eq!(shared.version.load(Ordering::Relaxed), before + 1);
    }

    #[test]
    fn the_preview_shows_the_label_and_decimals_chosen() {
        let shared = shared(None);
        let mut cfg = Config::default();
        // The arrow toggle is on by default, so a sample arrow shows the shape.
        assert_eq!(shared.preview(&cfg), "USD/PHP 1.0000 ↗");

        cfg.show_trend = false;
        assert_eq!(shared.preview(&cfg), "USD/PHP 1.0000");

        cfg.decimals = 2;
        assert_eq!(shared.preview(&cfg), "USD/PHP 1.00", "the sample takes the decimals");

        cfg.set_label(crate::config::Label::Code);
        assert_eq!(shared.preview(&cfg), "PHP 1.00");

        cfg.set_label(crate::config::Label::Signs);
        assert_eq!(shared.preview(&cfg), "$/₱ 1.00");
    }

    #[test]
    fn the_preview_uses_the_real_arrow_when_the_rate_moved() {
        let mut down = quote(64.05, now_unix());
        down.prev = Some(64.09);
        let shared = shared(Some(down));
        let mut cfg = Config::default();
        cfg.decimals = 2;
        assert_eq!(shared.preview(&cfg), "USD/PHP 64.05 ↘");
        cfg.show_trend = false;
        assert_eq!(shared.preview(&cfg), "USD/PHP 64.05");
    }

    #[test]
    fn a_new_rate_bumps_the_version_once() {
        let shared = shared(None);
        let before = shared.version.load(Ordering::Relaxed);
        shared.set_quote(quote(64.09, now_unix()));
        assert_eq!(shared.version.load(Ordering::Relaxed), before + 1);
    }
}
