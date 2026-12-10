use crate::config::Config;
use crate::fetch::{self, Failure};
use crate::log;
use crate::rates::{self, Snapshot};
use crate::token;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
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

pub fn provider_name(cfg: &Config) -> &'static str {
    if is_wise(cfg) {
        "Wise"
    } else {
        "ECB"
    }
}

fn is_wise(cfg: &Config) -> bool {
    cfg.source.eq_ignore_ascii_case("wise")
}

/// What the number actually is, for the tooltip.
fn source_label(cfg: &Config) -> &'static str {
    if is_wise(cfg) {
        "Wise mid-market"
    } else {
        "ECB"
    }
}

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
}

pub struct Shared {
    pub inner: Mutex<Inner>,
    /// Bumped on every state change so the UI knows to repaint.
    pub version: AtomicU64,
    /// Current settings, so the worker fetches the pair the user is looking at.
    pub cfg: Mutex<Config>,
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
}

impl Fresh {
    fn plain(snap: Snapshot) -> Fresh {
        Fresh {
            snap,
            token_rejected: None,
        }
    }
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
        }
        Shared {
            inner: Mutex::new(inner),
            version: AtomicU64::new(0),
            cfg: Mutex::new(cfg),
        }
    }

    /// The menu's currency list: a short head of the pair in use and the majors,
    /// then the rest — Wise's own, or every currency of the last ECB
    /// publication. The second value is where the head ends, so the menu can
    /// keep the rest behind one row. Everything works offline from the caches.
    pub fn codes(&self) -> (Vec<String>, usize) {
        let (wise, from, to) = {
            let guard = self.cfg.lock().unwrap_or_else(|e| e.into_inner());
            (is_wise(&guard), guard.from.clone(), guard.to.clone())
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
            guard.fetched_at,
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
                fetch_once(&shared, &mut backoff);

                let failing = shared
                    .inner
                    .lock()
                    .map(|g| g.error.is_some())
                    .unwrap_or(false);
                let wait = if failing { backoff } else { interval };

                match requests.recv_timeout(wait) {
                    Ok(Msg::Refresh) => backoff = RETRY_START,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        });
}

fn fetch_once(shared: &Arc<Shared>, backoff: &mut Duration) {
    let cfg = shared.cfg.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let wise = is_wise(&cfg);
    let outcome = if wise {
        fetch_wise(&cfg)
    } else {
        fetch::get(ECB_HOST, ECB_PATH)
            .and_then(|body| rates::parse_ecb(&body).map_err(Failure::Detail))
            .map(Fresh::plain)
    };

    match outcome {
        Ok(fresh) => {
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
                CacheFile {
                    date: fresh.snap.date.clone(),
                    time: fresh.snap.time.clone(),
                    rates: fresh.snap.rates.clone(),
                    fetched_at: guard.fetched_at,
                    prev_date: guard.prev.as_ref().map(|s| s.date.clone()),
                    prev_rates: guard.prev.as_ref().map(|s| s.rates.clone()),
                }
            };
            save_cache(&cache);
            *backoff = RETRY_START;
            // The rate is fine, so this is a good moment to top up the currency
            // list; a failure there is logged rather than shown.
            if wise {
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

    shared.version.fetch_add(1, Ordering::Relaxed);
}

/// Wise publishes the currencies it handles at an endpoint that needs no token,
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
fn fetch_wise(cfg: &Config) -> Result<Fresh, Failure> {
    let source = cfg.from.trim().to_ascii_uppercase();
    let target = cfg.to.trim().to_ascii_uppercase();
    let Some(token) = token::current() else {
        return public_wise(&source, &target).map(Fresh::plain);
    };

    let path = format!("/v1/rates?source={source}&target={target}");
    let header = format!("Authorization: Bearer {token}\r\n");
    let refused = match fetch::get_with(WISE_API_HOST, &path, Some(&header)) {
        Ok(body) => match rates::parse_wise(&body) {
            Ok(snap) => return Ok(Fresh::plain(snap)),
            Err(err) => Failure::Detail(err),
        },
        Err(err) => err,
    };

    // A refused token must not leave a blank widget, and only a refusal is worth
    // flagging: a transport error says nothing about the token itself.
    public_wise(&source, &target).map(|snap| Fresh {
        snap,
        token_rejected: refused.is_auth_error().then(|| refused.to_string()),
    })
}

fn public_wise(source: &str, target: &str) -> Result<Snapshot, Failure> {
    let path = format!(
        "/rates/history+live?source={source}&target={target}&length=1&resolution=hourly&unit=day"
    );
    fetch::get(WISE_WEB_HOST, &path)
        .and_then(|body| rates::parse_wise(&body).map_err(Failure::Detail))
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_readable_config_says_nothing_about_the_file() {
        let cfg = Config::default();
        let shared = Shared::cold_start(cfg.clone(), None);
        let display = shared.describe(&cfg);
        assert!(!display.tooltip.contains("could not be read"), "{}", display.tooltip);
    }
}
