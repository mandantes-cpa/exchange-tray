use crate::config::Config;
use crate::fetch::{self, Failure};
use crate::log;
use crate::rates::{self, Snapshot};
use crate::token;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

pub const ECB_HOST: &str = "www.ecb.europa.eu";
pub const ECB_PATH: &str = "/stats/eurofxref/eurofxref-daily.xml";
const WISE_API_HOST: &str = "api.wise.com";
const WISE_WEB_HOST: &str = "wise.com";
const WISE_CURRENCIES_PATH: &str = "/v1/currencies";

/// What the menu offers before the full list: the pair in use, then the
/// currencies most people watching a rate reach for.
const MAJORS: &[&str] = &[
    "USD", "EUR", "GBP", "JPY", "PHP", "AUD", "CAD", "CHF", "CNY", "INR", "SGD", "HKD",
];
/// Wise's list changes rarely; a stale week is not worth a daily request.
const CODE_TTL: u64 = 7 * 24 * 3600;
const RETRY_START: Duration = Duration::from_secs(300);
const RETRY_MAX: Duration = Duration::from_secs(1800);
/// How long after its stamp a new Wise quote is on the feed.
const WISE_AFTER_STAMP: u64 = 3;
/// The shortest wait: never ask twice in a burst for one stamp.
const WISE_MIN_WAIT: u64 = 5;

/// The ECB puts its reference file out once per working day, a little before
/// 16:00 central European time. Asking again before then cannot make the number
/// fresher, so this source is not put on the Wise timer at all.
const ECB_PUBLICATION_SECS: u64 = 16 * 3600 + 5 * 60;

pub fn provider_name(cfg: &Config) -> &'static str {
    if is_feed(cfg) {
        "Feed"
    } else if is_wise(cfg) {
        "Wise"
    } else {
        "ECB"
    }
}

fn is_wise(cfg: &Config) -> bool {
    cfg.source.eq_ignore_ascii_case("wise")
}

/// The app's own feed: a Worker the user deployed, which answers `304` while the
/// rate has not moved. The feed decides when the number on screen changes.
fn is_feed(cfg: &Config) -> bool {
    cfg.source.eq_ignore_ascii_case("feed")
}

/// What the number actually is, for the tooltip.
fn source_label(cfg: &Config) -> &'static str {
    if is_feed(cfg) {
        "your feed"
    } else if is_wise(cfg) {
        "Wise mid-market"
    } else {
        "ECB"
    }
}

/// The source name stored with a tag. Only a tag from the same source is worth
/// sending back: another source would not know what it means.
const FEED_TAG_SOURCE: &str = "feed";

pub enum Msg {
    Refresh,
}

pub struct Inner {
    pub snap: Option<Snapshot>,
    pub prev: Option<Snapshot>,
    pub fetched_at: u64,
    pub error: Option<String>,
    /// Why Wise turned the token down, while it keeps doing so.
    pub token_rejected: Option<String>,
    /// Wise's own list of currencies, once it has been read.
    pub codes: Vec<String>,
    pub codes_at: u64,
    /// Something to tell the user that no fetch will fix, e.g. an unreadable
    /// config.toml.
    pub notice: Option<String>,
    /// The tag the feed gave for the quote on screen, and the source it came
    /// from. Sent back on the next ask, so a flat rate costs one `304`.
    pub etag: Option<String>,
    pub tag_source: Option<String>,
}

pub struct Shared {
    pub inner: Mutex<Inner>,
    /// Bumped on every state change so the UI knows to repaint.
    pub version: AtomicU64,
    /// Current settings, so the worker fetches the pair the user is looking at.
    pub cfg: Mutex<Config>,
    /// Set while the session is locked: the number is on screen for nobody, so a
    /// timer that fires then would wake the network for nothing.
    pub locked: AtomicBool,
}

#[derive(Clone, Debug)]
pub struct Display {
    pub line: String,
    pub tooltip: String,
}

/// A fetch that worked. `token_rejected` is set when Wise refused the token and
/// its public feed stood in.
struct Fresh {
    snap: Snapshot,
    token_rejected: Option<String>,
    etag: Option<String>,
    tag_source: Option<String>,
}

impl Fresh {
    fn plain(snap: Snapshot) -> Fresh {
        Fresh {
            snap,
            token_rejected: None,
            etag: None,
            tag_source: None,
        }
    }
}

/// What one ask came to. "Not changed" is not a new quote: the answer says the
/// number is the one on screen, so nothing is redrawn.
enum Outcome {
    Same { etag: Option<String> },
    New(Fresh),
}

#[derive(Serialize, Deserialize)]
struct CacheFile {
    date: String,
    #[serde(default)]
    time: Option<String>,
    rates: BTreeMap<String, f64>,
    fetched_at: u64,
    prev_date: Option<String>,
    prev_rates: Option<BTreeMap<String, f64>>,
    #[serde(default)]
    etag: Option<String>,
    #[serde(default)]
    tag_source: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct CodesFile {
    #[serde(default)]
    fetched_at: u64,
    codes: Vec<String>,
}

fn cache_path() -> std::path::PathBuf {
    Config::local_dir().join("cache.json")
}

fn codes_path() -> std::path::PathBuf {
    Config::local_dir().join("currencies.json")
}

impl Shared {
    pub fn cold_start(cfg: Config, notice: Option<String>) -> Shared {
        let mut inner = Inner {
            snap: None,
            prev: None,
            fetched_at: 0,
            error: None,
            token_rejected: None,
            codes: Vec::new(),
            codes_at: 0,
            notice,
            etag: None,
            tag_source: None,
        };
        if let Some(file) = load_codes() {
            inner.codes = file.codes;
            inner.codes_at = file.fetched_at;
        }
        if let Some(cache) = load_cache() {
            inner.snap = Some(Snapshot {
                date: cache.date,
                time: cache.time,
                rates: cache.rates,
            });
            inner.prev = cache
                .prev_date
                .zip(cache.prev_rates)
                .map(|(date, rates)| Snapshot {
                    date,
                    time: None,
                    rates,
                });
            inner.fetched_at = cache.fetched_at;
            inner.etag = cache.etag;
            inner.tag_source = cache.tag_source;
        }
        Shared {
            inner: Mutex::new(inner),
            version: AtomicU64::new(0),
            cfg: Mutex::new(cfg),
            locked: AtomicBool::new(false),
        }
    }

    /// The menu's currency list: a short head of the pair in use and the majors,
    /// then the rest — Wise's own, or every currency of the last ECB
    /// publication. The second value is where the head ends, so the menu can
    /// keep the rest behind one row. Everything works offline from the caches.
    pub fn codes(&self) -> (Vec<String>, usize) {
        let (wise, from, to) = {
            let guard = self.cfg.lock().unwrap_or_else(|e| e.into_inner());
            (
                is_wise(&guard) || is_feed(&guard),
                guard.from.clone(),
                guard.to.clone(),
            )
        };

        // The pair may be the same code twice, so the head is built without
        // duplicates: the pair in use, then the majors it does not hold.
        let mut head: Vec<String> = Vec::with_capacity(2 + MAJORS.len());
        for code in std::iter::once(from)
            .chain(std::iter::once(to))
            .chain(MAJORS.iter().map(|code| (*code).to_string()))
        {
            if !head.contains(&code) {
                head.push(code);
            }
        }
        let head_len = head.len();

        let mut rest: Vec<String> = if wise {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.codes.clone()
        } else {
            let mut list = vec!["EUR".to_string()];
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(snap) = guard.snap.as_ref() {
                list.extend(
                    snap.rates
                        .keys()
                        .filter(|code| code.as_str() != "EUR")
                        .cloned(),
                );
            }
            list
        };
        rest.sort();

        // Euro first: every published rate is quoted against it and it is what
        // people reach for most; everything else stays alphabetical.
        if !wise {
            if let Some(index) = rest.iter().position(|code| code == "EUR") {
                let euro = rest.remove(index);
                rest.insert(0, euro);
            }
        }

        // The head already offers these, and a menu is long enough without the
        // same codes a second time.
        rest.retain(|code| !head.iter().any(|kept| kept == code));

        head.extend(rest);
        (head, head_len)
    }

    /// Keep the worker pointed at the pair and source currently on screen.
    pub fn set_config(&self, cfg: Config) {
        *self.cfg.lock().unwrap_or_else(|e| e.into_inner()) = cfg;
        // The readout is built from these settings, so this is a state change like
        // any other and has to invalidate what the UI already drew.
        self.version.fetch_add(1, Ordering::Relaxed);
    }

    /// Whether the rate on screen counts as stale right now.
    ///
    /// The UI asks this on every tick, so it is deliberately the cheap half of
    /// `describe`: no formatting, no allocation, and the same rule, so the two
    /// cannot disagree about the stale mark.
    pub fn is_stale(&self) -> bool {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let date = guard
            .snap
            .as_ref()
            .map(|s| s.date.as_str())
            .unwrap_or("");
        rates::stale_reason(date, guard.fetched_at, rates::now_unix()).is_some()
    }

    /// Seconds since the quote on screen was made, or 0 when there is nothing to
    /// show. The menu's timer counts from the quote's own stamp, the same moment
    /// the tooltip names, so the two cannot disagree about how old the number is.
    /// A source that gives only a date (the ECB) falls back to when the app asked.
    pub fn age_secs(&self) -> u64 {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let now = rates::now_unix();
        if let Some(stamp) = guard.snap.as_ref().and_then(rates::snap_unix) {
            return now.saturating_sub(stamp);
        }
        if guard.fetched_at == 0 {
            return 0;
        }
        now.saturating_sub(guard.fetched_at)
    }

    /// Seconds since the feed last answered, whether or not the number moved.
    /// At one ask a minute a flat rate answers `304` for hours, so the menu shows
    /// how long ago the feed spoke rather than how old the quote is.
    pub fn answer_age_secs(&self) -> u64 {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.fetched_at == 0 {
            return 0;
        }
        rates::now_unix().saturating_sub(guard.fetched_at)
    }

    /// Whether Wise refused the token on the last fetch.
    pub fn token_rejected(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .token_rejected
            .is_some()
    }

    /// Forget everything tied to the previous source or token.
    pub fn forget_previous(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.prev = None;
        guard.token_rejected = None;
        // A tag belongs to the address and the source that gave it.
        guard.etag = None;
        guard.tag_source = None;
        self.version.fetch_add(1, Ordering::Relaxed);
    }

    pub fn describe(&self, cfg: &Config) -> Display {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let now = rates::now_unix();

        let (value, kind) = match guard
            .snap
            .as_ref()
            .and_then(|s| rates::pair(s, &cfg.from, &cfg.to))
        {
            Some((v, k)) => (Some(v), Some(k)),
            None => (None, None),
        };
        let previous: Option<f64> = guard
            .prev
            .as_ref()
            .and_then(|s| rates::pair(s, &cfg.from, &cfg.to))
            .map(|(v, _)| v);
        let date = guard
            .snap
            .as_ref()
            .map(|s| s.date.clone())
            .unwrap_or_default();
        let time = guard.snap.as_ref().and_then(|s| s.time.clone());
        let stale = rates::stale_reason(&date, guard.fetched_at, now);

        let line = rates::format_line(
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
        let detail = rates::format_tooltip(
            &cfg.from,
            &cfg.to,
            value,
            kind,
            cfg.decimals,
            &date,
            time.as_deref(),
            stale,
            source_label(cfg),
        );
        // The notice goes first: the tooltip is cut at 250 characters and the
        // tail is what gets lost.
        let mut tooltip = String::new();
        if let Some(notice) = guard.notice.as_deref() {
            tooltip.push_str(notice);
            tooltip.push_str(" · ");
        }
        tooltip.push_str(&detail);
        if let Some(err) = guard.error.as_deref() {
            tooltip.push_str(" · last error: ");
            tooltip.push_str(err);
        }
        if let Some(why) = guard.token_rejected.as_deref() {
            tooltip.push_str(" · Wise token rejected (");
            tooltip.push_str(why);
            tooltip.push_str("); showing Wise's public feed");
        }
        if tooltip.len() > 250 {
            // Cut on a character boundary: a tooltip is not worth a panic.
            let mut cut = 250;
            while !tooltip.is_char_boundary(cut) {
                cut -= 1;
            }
            tooltip.truncate(cut);
        }

        Display { line, tooltip }
    }
}

fn load_cache() -> Option<CacheFile> {
    let text = std::fs::read_to_string(cache_path()).ok()?;
    serde_json::from_str(&text).ok()
}

fn save_cache(cache: &CacheFile) {
    let path = cache_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string(cache) {
        let _ = std::fs::write(path, text);
    }
}

/// The file the next start reads back: the quote, when the feed last
/// confirmed it, and the tag that may save the next ask.
fn cache_from(guard: &Inner) -> CacheFile {
    CacheFile {
        date: guard.snap.as_ref().map(|s| s.date.clone()).unwrap_or_default(),
        time: guard.snap.as_ref().and_then(|s| s.time.clone()),
        rates: guard.snap.as_ref().map(|s| s.rates.clone()).unwrap_or_default(),
        fetched_at: guard.fetched_at,
        prev_date: guard.prev.as_ref().map(|s| s.date.clone()),
        prev_rates: guard.prev.as_ref().map(|s| s.rates.clone()),
        etag: guard.etag.clone(),
        tag_source: guard.tag_source.clone(),
    }
}

fn load_codes() -> Option<CodesFile> {
    let text = std::fs::read_to_string(codes_path()).ok()?;
    let file: CodesFile = serde_json::from_str(&text).ok()?;
    (!file.codes.is_empty()).then_some(file)
}

fn save_codes(file: &CodesFile) {
    let path = codes_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string(file) {
        let _ = std::fs::write(path, text);
    }
}

pub fn spawn(shared: Arc<Shared>, requests: mpsc::Receiver<Msg>, interval: Duration) {
    let _ = std::thread::Builder::new()
        .name("ecb-fetch".into())
        .spawn(move || {
            let mut backoff = RETRY_START;
            loop {
                // A locked session shows the number to nobody, so the thread
                // sleeps with no timer at all instead of waking the network.
                // The unlock message asks for a fetch itself, so nothing is
                // missed and the screen being off costs no wake-ups.
                if shared.locked.load(Ordering::Relaxed) {
                    match requests.recv() {
                        Ok(Msg::Refresh) => backoff = RETRY_START,
                        Err(_) => break,
                    }
                    continue;
                }

                fetch_once(&shared, &mut backoff);

                let failing = shared
                    .inner
                    .lock()
                    .map(|g| g.error.is_some())
                    .unwrap_or(false);
                let wait = if failing {
                    backoff
                } else {
                    next_wait(&shared, interval)
                };

                match requests.recv_timeout(wait) {
                    Ok(Msg::Refresh) => backoff = RETRY_START,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        });
}

/// How long to sleep before the next timed fetch.
///
/// Wise moves all day, so its pace is the setting. The ECB publishes once per
/// working day, and its wait is worked out from the next publication.
fn next_wait(shared: &Shared, base: Duration) -> Duration {
    let cfg = shared.cfg.lock().unwrap_or_else(|e| e.into_inner()).clone();
    // The feed carries the same quote stamp, so the same pacing fits it.
    if is_wise(&cfg) || is_feed(&cfg) {
        let stamp = {
            let guard = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.snap.as_ref().and_then(rates::snap_unix)
        };
        return wise_wait(rates::now_unix(), stamp, base);
    }
    let fetched_at = shared
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .fetched_at;
    ecb_wait(rates::now_unix(), fetched_at)
}

/// When to ask Wise again, worked out from its own stamp.
///
/// Wise stamps one new quote per minute, a few seconds past the minute. A fixed
/// timer drifts: it can land just before a stamp and then show the old number for
/// another minute, after paying for a quote it already had. Timing the next ask
/// from the stamp puts every ask just after a fresh quote, and keeps the pace the
/// setting asks for.
fn wise_wait(now: u64, stamp: Option<u64>, base: Duration) -> Duration {
    let Some(stamp) = stamp else {
        return base;
    };
    let due = stamp + base.as_secs() + WISE_AFTER_STAMP;
    if due <= now {
        // The feed stamped something older than the pace expects, so there is no
        // slot to aim at. Keep the setting's pace instead of asking in a burst.
        return base;
    }
    Duration::from_secs((due - now).max(WISE_MIN_WAIT))
}

/// How long to wait before asking the ECB again, given what is on screen.
fn ecb_wait(now: u64, fetched_at: u64) -> Duration {
    let (due, next) = publications_around(now);
    // The file for the last publication should be on screen and is not: ask
    // again soon, since the feed is sometimes a few minutes late. The retry
    // pace is the same one a failed fetch uses.
    if fetched_at < due {
        return RETRY_START;
    }
    Duration::from_secs(next.saturating_sub(now).max(60))
}

/// The ECB publication times around `now`: the last one due, and the next one.
fn publications_around(now: u64) -> (u64, u64) {
    let today = (now / 86_400) as i64;
    let mut due = None;
    let mut next = None;
    for step in -4..=10 {
        let day = today + step;
        let weekday = weekday_of(day);
        if weekday == 0 || weekday == 6 {
            continue;
        }
        let start = (day * 86_400) as u64;
        let at = start + ECB_PUBLICATION_SECS - cet_offset(start + ECB_PUBLICATION_SECS);
        if at <= now {
            due = Some(due.map_or(at, |kept: u64| kept.max(at)));
        } else {
            next = Some(next.map_or(at, |kept: u64| kept.min(at)));
        }
    }
    (due.unwrap_or(now), next.unwrap_or(now + 86_400))
}

/// Seconds to add to UTC to get central European time. Summer time runs from the
/// last Sunday of March at 01:00 UTC to the last Sunday of October at 01:00 UTC.
fn cet_offset(unix: u64) -> u64 {
    let year = rates::civil_from_days((unix / 86_400) as i64).0;
    let start = last_sunday(year, 3) as u64 * 86_400 + 3600;
    let end = last_sunday(year, 10) as u64 * 86_400 + 3600;
    if unix >= start && unix < end {
        7200
    } else {
        3600
    }
}

/// Days since 1970-01-01 of the last Sunday of `month` in `year`.
fn last_sunday(year: i32, month: u32) -> i64 {
    let first_of_next = if month == 12 {
        rates::days_from_civil(year + 1, 1, 1)
    } else {
        rates::days_from_civil(year, month + 1, 1)
    };
    let mut day = first_of_next - 1;
    while weekday_of(day) != 0 {
        day -= 1;
    }
    day
}

/// 0 is Sunday. 1970-01-01 was a Thursday.
fn weekday_of(days: i64) -> u32 {
    (days + 4).rem_euclid(7) as u32
}

fn fetch_once(shared: &Arc<Shared>, backoff: &mut Duration) {
    // What the UI draws right now. A fetch that brings the same quote again has
    // changed nothing on screen, so it must not make the readout redraw: at one
    // ask a minute, most asks change nothing.
    let before = {
        let guard = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
        (
            guard.snap.clone(),
            guard.error.clone(),
            guard.token_rejected.clone(),
        )
    };
    let cfg = shared.cfg.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let wise = is_wise(&cfg);
    let outcome = if wise {
        fetch_wise(&cfg)
    } else if is_feed(&cfg) {
        fetch_feed(shared, &cfg)
    } else {
        fetch::get(ECB_HOST, ECB_PATH)
            .and_then(|body| rates::parse_ecb(&body).map_err(Failure::Detail))
            .map(|snap| Outcome::New(Fresh::plain(snap)))
    };

    match outcome {
        Ok(Outcome::Same { etag }) => {
            // The feed answered, and the number is the one already on screen. The
            // ask counts as fresh, so the app is not marked stale, but nothing is
            // redrawn: the feed decides when the line changes.
            let cache = {
                let mut guard = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                guard.fetched_at = rates::now_unix();
                guard.error = None;
                guard.etag = etag;
                guard.tag_source = Some(FEED_TAG_SOURCE.to_string());
                cache_from(&guard)
            };
            save_cache(&cache);
            *backoff = RETRY_START;
            log::note(&format!(
                "fetch {} for {}/{}: not changed",
                provider_name(&cfg),
                cfg.from,
                cfg.to
            ));
            // A flat rate can hold for days, and the menu still needs its whole
            // currency list; a list that is not due costs nothing.
            if is_feed(&cfg) {
                refresh_codes(shared);
            }
        }
        Ok(Outcome::New(fresh)) => {
            let cache = {
                let mut guard = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                let new_publication = guard
                    .snap
                    .as_ref()
                    .map(|old| old.date != fresh.snap.date)
                    .unwrap_or(false);
                if new_publication {
                    guard.prev = guard.snap.take();
                }
                guard.snap = Some(fresh.snap.clone());
                guard.fetched_at = rates::now_unix();
                guard.error = None;
                guard.token_rejected = fresh.token_rejected;
                guard.etag = fresh.etag;
                guard.tag_source = fresh.tag_source;
                cache_from(&guard)
            };
            save_cache(&cache);
            *backoff = RETRY_START;
            // One line per request, so the log shows exactly what was asked of
            // the network and when.
            log::note(&format!(
                "fetch {} for {}/{}: ok",
                provider_name(&cfg),
                cfg.from,
                cfg.to
            ));
            // The rate is fine, so this is a good moment to top up the currency
            // list; a failure there is logged rather than shown. The feed answers
            // one pair only, so it reads the list from the same public source as
            // Wise. The list is not a rate: the feed still decides the number.
            if wise || is_feed(&cfg) {
                refresh_codes(shared);
            }
        }
        Err(err) => {
            let mut guard = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.error = Some(err.to_string());
            log::note(&format!("fetch failed: {err}"));
            *backoff = (*backoff * 2).min(RETRY_MAX);
        }
    }

    let changed = {
        let guard = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.snap != before.0
            || guard.error != before.1
            || guard.token_rejected != before.2
    };
    if changed {
        shared.version.fetch_add(1, Ordering::Relaxed);
    }
}
/// so the menu follows Wise instead of a list baked into the binary.
fn refresh_codes(shared: &Arc<Shared>) {
    let due = {
        let guard = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
        rates::now_unix().saturating_sub(guard.codes_at) >= CODE_TTL
    };
    if !due {
        return;
    }

    let result = fetch::get(WISE_API_HOST, WISE_CURRENCIES_PATH)
        .and_then(|body| rates::parse_wise_currencies(&body).map_err(Failure::Detail));
    match result {
        Ok(codes) => {
            let fetched_at = rates::now_unix();
            {
                let mut guard = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                guard.codes = codes.clone();
                guard.codes_at = fetched_at;
            }
            save_codes(&CodesFile { fetched_at, codes });
            shared.version.fetch_add(1, Ordering::Relaxed);
        }
        Err(err) => log::note(&format!("Wise currency list refresh failed: {err}")),
    }
}

/// Wise's documented API needs a free personal token; without one the same live
/// rate is read from Wise's public site feed, which needs no account at all.
fn fetch_wise(cfg: &Config) -> Result<Outcome, Failure> {
    let source = cfg.from.trim().to_ascii_uppercase();
    let target = cfg.to.trim().to_ascii_uppercase();
    let Some(token) = token::current() else {
        return public_wise(&source, &target).map(|snap| Outcome::New(Fresh::plain(snap)));
    };

    let path = format!("/v1/rates?source={source}&target={target}");
    let header = format!("Authorization: Bearer {token}\r\n");
    let refused = match fetch::get_with(WISE_API_HOST, &path, Some(&header)) {
        Ok(body) => match rates::parse_wise(&body) {
            Ok(snap) => return Ok(Outcome::New(Fresh::plain(snap))),
            Err(err) => Failure::Detail(err),
        },
        Err(err) => err,
    };

    // A refused token must not leave a blank widget, and only a refusal is worth
    // flagging: a transport error says nothing about the token itself.
    public_wise(&source, &target).map(|snap| {
        Outcome::New(Fresh {
            snap,
            token_rejected: refused.is_auth_error().then(|| refused.to_string()),
            etag: None,
            tag_source: None,
        })
    })
}

fn public_wise(source: &str, target: &str) -> Result<Snapshot, Failure> {
    let path = format!(
        "/rates/history+live?source={source}&target={target}&length=1&resolution=hourly&unit=day"
    );
    fetch::get(WISE_WEB_HOST, &path)
        .and_then(|body| rates::parse_wise(&body).map_err(Failure::Detail))
}

/// Read the app's own feed: the same Wise number, asked of the Worker the user
/// deployed. It sends the tag from the last answer, so a rate that did not move
/// costs a `304` and changes nothing on screen.
fn fetch_feed(shared: &Shared, cfg: &Config) -> Result<Outcome, Failure> {
    let (host, path) = feed_target(&cfg.feed_url)?;
    let source = cfg.from.trim().to_ascii_uppercase();
    let target = cfg.to.trim().to_ascii_uppercase();

    let tag = {
        let guard = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
        match (&guard.tag_source, &guard.etag) {
            (Some(from), Some(etag)) if from == FEED_TAG_SOURCE => Some(etag.clone()),
            _ => None,
        }
    };
    let header = tag.as_ref().map(|etag| format!("If-None-Match: {etag}\r\n"));

    let path = with_pair(&path, &source, &target);
    let answer = fetch::get_tagged(host, &path, header.as_deref())?;
    if answer.status == 304 {
        // Keep the tag we sent when the answer carries none: it is still valid.
        return Ok(Outcome::Same {
            etag: answer.etag.or(tag),
        });
    }

    let snap = rates::parse_wise(&answer.body).map_err(Failure::Detail)?;
    // The feed is told which pair to answer. A different pair means this is not
    // the address of the right feed, and its number would be the wrong one.
    if rates::pair(&snap, &source, &target).is_none() {
        return Err(Failure::Detail(format!(
            "feed answered for another pair than {source}/{target}"
        )));
    }

    Ok(Outcome::New(Fresh {
        snap,
        token_rejected: None,
        etag: answer.etag,
        tag_source: Some(FEED_TAG_SOURCE.to_string()),
    }))
}

/// Split the feed address into the host to connect to and the path to ask for.
/// Only `https` is accepted: the key travels in the path, so the connection has
/// to be encrypted.
fn feed_target(url: &str) -> Result<(&str, String), Failure> {
    let url = url.trim();
    if url.is_empty() {
        return Err(Failure::Detail("feed address is not set".into()));
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return Err(Failure::Detail(
            "feed address must start with https://".into(),
        ));
    };
    let (host, path) = match rest.find('/') {
        Some(at) => (&rest[..at], rest[at..].to_string()),
        None => (rest, "/".to_string()),
    };
    if host.is_empty() || host.contains(['?', '#']) {
        return Err(Failure::Detail("feed address has no host".into()));
    }
    Ok((host, path))
}

/// Put the pair the app is watching into the address. The address names the feed;
/// the pair is chosen in the menu and can change at any time, so it is written
/// here rather than kept in the stored address. A `from` or `to` already in the
/// address is replaced, so the two cannot disagree.
fn with_pair(path: &str, source: &str, target: &str) -> String {
    let (base, query) = match path.split_once('?') {
        Some((base, query)) => (base, query),
        None => (path, ""),
    };
    let mut url = format!("{base}?from={source}&to={target}");
    for part in query.split('&').filter(|part| !part.is_empty()) {
        let name = part.split('=').next().unwrap_or("");
        if name != "from" && name != "to" {
            url.push('&');
            url.push_str(part);
        }
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wise_ask_lands_just_after_the_next_stamp() {
        let base = Duration::from_secs(60);
        let stamp = 1_797_051_122;
        // Asked three seconds after a stamp: one full pace, on the same seconds.
        assert_eq!(
            wise_wait(stamp + 3, Some(stamp), base),
            Duration::from_secs(60)
        );
        // Asked just before the next stamp: a short catch-up, not a full pace.
        assert_eq!(
            wise_wait(stamp + 60, Some(stamp), base),
            Duration::from_secs(WISE_MIN_WAIT)
        );
        // A stamp older than the pace is not chased in a burst.
        assert_eq!(wise_wait(stamp + 600, Some(stamp), base), base);
        // Nothing to aim at (the first ask, or the ECB): the setting's pace.
        assert_eq!(wise_wait(stamp, None, base), base);
        // A fifteen-minute pace still lands just after a stamp.
        assert_eq!(
            wise_wait(stamp + 3, Some(stamp), Duration::from_secs(900)),
            Duration::from_secs(900)
        );
    }

    #[test]
    fn a_feed_address_is_split_into_host_and_path() {
        let (host, path) = feed_target(
            " https://exchange-tray-feed.lelxd-online.workers.dev/v1/KEY1234567890abcd/rate ",
        )
        .expect("a full address is usable");
        assert_eq!(host, "exchange-tray-feed.lelxd-online.workers.dev");
        assert_eq!(path, "/v1/KEY1234567890abcd/rate");

        // A host with no path still asks something: the Worker's root.
        assert_eq!(
            feed_target("https://example.com").expect("host only").1,
            "/"
        );

        // The key travels in the path, so plain http is refused.
        assert!(feed_target("http://example.com/v1/key/rate").is_err());
        assert!(feed_target("").is_err());
        assert!(feed_target("https://").is_err());
        assert!(feed_target("https://?x/rate").is_err());
    }

    #[test]
    fn the_pair_is_written_into_the_feed_address() {
        // The address the user pastes names the feed; the pair comes from the menu.
        assert_eq!(
            with_pair("/v1/KEY/rate", "USD", "PHP"),
            "/v1/KEY/rate?from=USD&to=PHP"
        );
        // A pair already in the address is replaced, not doubled.
        assert_eq!(
            with_pair("/v1/KEY/rate?from=EUR&to=GBP", "USD", "PHP"),
            "/v1/KEY/rate?from=USD&to=PHP"
        );
        // Anything else the address carries is kept.
        assert_eq!(
            with_pair("/rate?style=json&from=EUR", "AUD", "NZD"),
            "/rate?from=AUD&to=NZD&style=json"
        );
        assert_eq!(with_pair("/", "USD", "PHP"), "/?from=USD&to=PHP");
    }

    #[test]
    fn the_feeds_answer_parses_as_a_wise_quote() {
        // Exactly what the Worker sends: seconds, no milliseconds. The app reads
        // the seconds of this stamp, so a millisecond tail would shift the time.
        let body = r#"{"source":"USD","target":"PHP","rate":64.0825,"time":"2026-12-12T07:53:02Z"}"#;
        let snap = rates::parse_wise(body).expect("the feed speaks Wise's shape");
        assert_eq!(snap.date, "2026-12-12");
        assert_eq!(snap.time.as_deref(), Some("07:53"));
        assert_eq!(
            rates::snap_unix(&snap),
            Some(rates::days_from_civil(2026, 12, 12) as u64 * 86_400 + 7 * 3600 + 53 * 60)
        );
        let (value, _) = rates::pair(&snap, "USD", "PHP").expect("the pair is in it");
        assert!((value - 64.0825).abs() < 1e-9);
    }

    #[test]
    fn the_menu_counts_from_the_feeds_last_answer() {
        let cfg = Config {
            source: "feed".to_string(),
            ..Config::default()
        };
        let shared = Shared::cold_start(cfg.clone(), None);
        // This machine's own cache is not this test's business: start with
        // nothing asked and nothing on screen.
        {
            let mut guard = shared.inner.lock().unwrap();
            guard.fetched_at = 0;
            guard.snap = None;
            guard.etag = None;
            guard.tag_source = None;
        }
        assert_eq!(shared.answer_age_secs(), 0, "nothing has been asked yet");

        let now = rates::now_unix();
        let today = rates::civil_from_days((now / 86_400) as i64);
        let mut rates = BTreeMap::new();
        rates.insert("USD".to_string(), 1.0);
        rates.insert("PHP".to_string(), 64.0);
        {
            let mut guard = shared.inner.lock().unwrap();
            guard.fetched_at = now - 90;
            // A quote from hours ago that the feed keeps confirming: the number is
            // current even though its stamp looks old.
            guard.snap = Some(Snapshot {
                date: format!("{:04}-{:02}-{:02}", today.0, today.1, today.2),
                time: Some("02:00".to_string()),
                rates,
            });
        }
        assert_eq!(shared.answer_age_secs(), 90);
        assert!(shared.age_secs() > 3_600, "the quote's own stamp is older");
        assert!(!shared.is_stale(), "an answered feed is current");
        // The feed's name is what the menu and the tooltip show.
        assert_eq!(provider_name(&cfg), "Feed");
    }

    #[test]
    fn an_unreadable_config_is_told_at_the_front_of_the_tooltip() {
        let notice = "config.toml could not be read (TOML parse error at line 3); showing default settings";
        let cfg = Config::default();
        let shared = Shared::cold_start(cfg.clone(), Some(notice.to_string()));
        let display = shared.describe(&cfg);
        assert!(display.tooltip.starts_with(notice), "{}", display.tooltip);
    }

    #[test]
    fn the_cheap_stale_answer_matches_the_line_it_produces() {
        let cfg = Config::default();
        let shared = Shared::cold_start(cfg.clone(), None);

        // Nothing on screen, whatever this machine's cache happens to hold.
        {
            let mut guard = shared.inner.lock().unwrap();
            guard.snap = None;
            guard.fetched_at = 0;
        }
        assert!(shared.is_stale());

        // Yesterday's publication, fetched a minute ago: the line carries no mark.
        let now = rates::now_unix();
        let yesterday = rates::civil_from_days((now / 86_400) as i64 - 1);
        let mut rates = BTreeMap::new();
        rates.insert("USD".to_string(), 1.0);
        rates.insert("PHP".to_string(), 64.0);
        {
            let mut guard = shared.inner.lock().unwrap();
            guard.snap = Some(Snapshot {
                date: format!("{:04}-{:02}-{:02}", yesterday.0, yesterday.1, yesterday.2),
                time: None,
                rates: rates.clone(),
            });
            guard.fetched_at = now - 60;
        }
        assert!(!shared.is_stale());
        assert!(!shared.describe(&cfg).line.ends_with('·'));

        // The same snapshot two days later: stale, and the line says so.
        shared.inner.lock().unwrap().fetched_at = now - 48 * 3600;
        assert!(shared.is_stale());
        assert!(shared.describe(&cfg).line.ends_with('·'));
    }

    #[test]
    fn the_ecb_is_asked_once_per_working_day() {
        // Monday 7 December 2026, noon UTC. The file for Monday comes at 15:05
        // UTC, so there is nothing to do before then.
        let monday = rates::days_from_civil(2026, 12, 7) as u64 * 86_400;
        assert_eq!(
            ecb_wait(monday + 12 * 3600, monday + 12 * 3600),
            Duration::from_secs(3 * 3600 + 5 * 60)
        );

        // Ten minutes after it, and ten minutes before the next day's file.
        assert_eq!(
            ecb_wait(monday + 15 * 3600 + 600, monday + 15 * 3600 + 600),
            Duration::from_secs(86_400 - 300)
        );

        // A publication that is due but not on screen is looked for soon.
        assert_eq!(
            ecb_wait(monday + 16 * 3600, monday),
            Duration::from_secs(300)
        );
    }

    #[test]
    fn the_ecb_time_follows_central_european_summer_time() {
        // Wednesday 8 July 2026, noon UTC: 16:05 CEST is 14:05 UTC.
        let wednesday = rates::days_from_civil(2026, 7, 8) as u64 * 86_400;
        assert_eq!(
            ecb_wait(wednesday + 12 * 3600, wednesday + 12 * 3600),
            Duration::from_secs(2 * 3600 + 5 * 60)
        );
    }

    #[test]
    fn a_number_that_was_never_fetched_has_no_age() {
        let cfg = Config::default();
        let shared = Shared::cold_start(cfg, None);
        {
            let mut guard = shared.inner.lock().unwrap();
            guard.snap = None;
            guard.fetched_at = 0;
        }
        assert_eq!(shared.age_secs(), 0);
    }

    #[test]
    fn the_age_is_the_quotes_age_not_the_time_the_app_asked() {
        let cfg = Config::default();
        let shared = Shared::cold_start(cfg, None);
        let now = rates::now_unix();
        let today = rates::civil_from_days((now / 86_400) as i64);
        {
            let mut guard = shared.inner.lock().unwrap();
            guard.snap = Some(Snapshot {
                date: format!("{:04}-{:02}-{:02}", today.0, today.1, today.2),
                time: Some("00:00".to_string()),
                rates: BTreeMap::new(),
            });
            guard.fetched_at = now;
        }
        let age = shared.age_secs();
        assert!(
            age.abs_diff(now % 86_400) <= 1,
            "age {age} should count from the quote stamp, not from the ask"
        );
    }

    #[test]
    fn a_readable_config_says_nothing_about_the_file() {
        let cfg = Config::default();
        let shared = Shared::cold_start(cfg.clone(), None);
        let display = shared.describe(&cfg);
        assert!(!display.tooltip.contains("could not be read"), "{}", display.tooltip);
    }
}
