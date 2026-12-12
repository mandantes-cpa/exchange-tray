use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::win32::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Base currency (ISO code from the ECB list).
    pub from: String,
    /// Quote currency; the widget shows units of `to` per one `from`.
    pub to: String,
    pub decimals: usize,
    /// Show "EUR/USD 1.0907" instead of "USD 1.0907".
    pub show_pair: bool,
    /// Write currencies with their signs ("$/₱ 64.04") rather than their codes.
    pub symbols: bool,
    /// Show the up/down trend arrow after the number.
    ///
    /// Settings files written before this was named for what it draws still say
    /// `show_delta`; the alias keeps them meaning the same thing.
    #[serde(alias = "show_delta")]
    pub show_trend: bool,
    pub refresh_minutes: u64,
    /// "ecb" (daily reference rates), "wise" (live rates) or "feed" (a rate
    /// feed the user deployed, which says when the rate changed).
    pub source: String,
    /// Where the feed source reads the rate: the full address, key included.
    /// Empty until one is pasted, and only used by the "feed" source.
    #[serde(default)]
    pub feed_url: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            from: "USD".to_string(),
            to: "PHP".to_string(),
            decimals: 2,
            show_pair: true,
            symbols: false,
            show_trend: true,
            refresh_minutes: 1,
            source: "wise".to_string(),
            feed_url: String::new(),
        }
    }
}

/// The commented starter file, written on first run with the pair chosen for
/// this machine.
pub fn default_toml(from: &str, to: &str) -> String {
    format!(
        r#"# Exchange Tray
# from / to: ISO codes as published by the ECB (EUR, USD, GBP, JPY, CHF, PLN, SEK, ...).
# The widget shows how many units of `to` one unit of `from` is worth.
# Easiest way to change them: click the widget, or right-click the tray icon.
from = "{from}"
to = "{to}"

# decimal places in the taskbar
decimals = 2

# true -> "USD/PHP 63.99", false -> "PHP 63.99"
show_pair = true

# true -> "$/₱ 63.99". Signs come from the CLDR data for every currency that has
# one of its own; the rest keep their code, and a pair is only written in signs
# when both sides have one.
symbols = false

# up/down arrow when the rate moved since the previous reference date
show_trend = true

# how often to re-read the live Wise rate (minutes). 1 = once a minute, a few
# seconds after Wise stamps its new quote. The ECB publishes once a working day,
# so with that source the app asks about once a day whatever this says. The app
# also fetches when the menu opens on an old value, when the PC wakes, and when
# you unlock the screen.
refresh_minutes = 1

# rate source: "wise" = Wise live mid-market rate (recommended), "ecb" = ECB
# daily reference rates, "feed" = your own rate feed (see feed_url below).
# Wise needs no account: without a token the app reads Wise's public rate feed.
# Add a free personal token from wise.com/settings/api-tokens with the
# "Wise token..." menu item; it is kept in Windows Credential Manager, never here.
source = "wise"

# Only for source = "feed": the full address of your own rate feed, key included:
# https://exchange-tray-feed.your-name.workers.dev/v1/YOUR_KEY/rate
# The key is a secret. The menu sets this for you with "Rate feed address...".
feed_url = ""
"#
    )
}

fn home(var: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

impl Config {
    pub fn dir() -> PathBuf {
        home("APPDATA").join("ExchangeTray")
    }

    pub fn local_dir() -> PathBuf {
        home("LOCALAPPDATA").join("ExchangeTray")
    }

    pub fn path() -> PathBuf {
        Self::dir().join("config.toml")
    }

    /// The settings, plus a line for the user when the file could not be used.
    pub fn load_or_create() -> (Config, Option<String>) {
        Self::load_at(&Self::path())
    }

    fn load_at(path: &Path) -> (Config, Option<String>) {
        if !path.exists() {
            let cfg = Self::first_run();
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, default_toml(&cfg.from, &cfg.to));
            return (cfg, None);
        }

        match std::fs::read_to_string(path) {
            // Say so instead of quietly showing a different pair than the file asks for.
            Ok(text) => match parse(&text) {
                Ok(cfg) => cfg.sanitised(),
                Err(err) => fallback(brief(err)),
            },
            Err(err) => fallback(err.to_string()),
        }
    }

    /// First start: quote the currency this machine's locale uses, rather than
    /// someone else's pair.
    fn first_run() -> Config {
        let quote = locale_currency().unwrap_or_else(|| "PHP".to_string());
        let base = if quote == "USD" { "EUR" } else { "USD" };
        Config {
            from: base.to_string(),
            to: quote,
            ..Config::default()
        }
    }

    /// Fix what a hand-edited file can get wrong, plus a line for the codes that
    /// had to be replaced: `from = "euro"` is not a currency code, and quietly
    /// showing USD instead looks like the app ignored the file.
    fn sanitised(mut self) -> (Config, Option<String>) {
        let mut problems: Vec<String> = Vec::new();

        let (from, from_replaced) = clean_code(&self.from, "USD");
        if from_replaced {
            problems.push(format!(
                "from {} is not a currency code, using {from}",
                shown(&self.from)
            ));
        }
        self.from = from;

        let (to, to_replaced) = clean_code(&self.to, "PHP");
        if to_replaced {
            problems.push(format!(
                "to {} is not a currency code, using {to}",
                shown(&self.to)
            ));
        }
        self.to = to;

        self.decimals = self.decimals.min(8);
        if self.refresh_minutes == 0 {
            self.refresh_minutes = 1;
        }
        self.source = self.source.trim().to_ascii_lowercase();
        if !matches!(self.source.as_str(), "wise" | "ecb" | "feed") {
            self.source = "ecb".to_string();
        }
        // An address with a space or a newline in it is not an address.
        self.feed_url = self.feed_url.trim().to_string();

        let notice = (!problems.is_empty()).then(|| format!("config.toml: {}", problems.join("; ")));
        (self, notice)
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(Self::dir());
        if let Ok(text) = toml::to_string_pretty(self) {
            let _ = std::fs::write(Self::path(), text);
        }
    }

    /// Older builds kept the token in clear text beside the settings. Move any
    /// such token into Windows Credential Manager once and rewrite the file
    /// without it; Config has no token field, so saving drops the old key.
    pub fn migrate_plaintext_token(&self) {
        #[derive(Deserialize)]
        struct Legacy {
            #[serde(default)]
            wise_token: String,
        }

        let Ok(text) = std::fs::read_to_string(Self::path()) else {
            return;
        };
        let Ok(legacy) = toml::from_str::<Legacy>(&text) else {
            return;
        };
        let token = legacy.wise_token.trim();
        if !token.is_empty() && crate::token::save(token) {
            self.save();
        }
    }

    pub fn swap(&mut self) {
        std::mem::swap(&mut self.from, &mut self.to);
    }
}

/// The ISO 4217 code of the Windows user locale, e.g. "PHP" for en-PH.
fn locale_currency() -> Option<String> {
    unsafe {
        let mut name = [0u16; LOCALE_NAME_MAX_LENGTH];
        let length = GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32);
        if length <= 0 {
            return None;
        }
        let mut code = [0u16; 16];
        let length = GetLocaleInfoEx(
            name.as_ptr(),
            LOCALE_SINTLSYMBOL,
            code.as_mut_ptr(),
            code.len() as i32,
        );
        if length <= 0 {
            return None;
        }
        // The length includes the terminator.
        let end = (length as usize - 1).min(code.len() - 1);
        let text = String::from_utf16_lossy(&code[..end]);
        let (code, _replaced) = clean_code(&text, "");
        (!code.is_empty()).then_some(code)
    }
}

/// The settings a broken file ends up as, plus the line that says so in the
/// log and the tooltip. Never a silent reset: the user wrote a file and is
/// about to see numbers it does not ask for.
fn fallback(reason: String) -> (Config, Option<String>) {
    (
        Config::default(),
        Some(format!(
            "config.toml could not be read ({reason}); showing default settings"
        )),
    )
}

/// Parse the file, tolerating the one mistake worth forgiving: an unquoted
/// currency or source, which TOML cannot accept but which reads naturally.
fn parse(text: &str) -> Result<Config, toml::de::Error> {
    match toml::from_str::<Config>(text) {
        Ok(cfg) => Ok(cfg),
        Err(err) => match quote_bare_words(text) {
            // Report the original error: it points at the real problem, while a
            // repaired file would only complain about something we wrote.
            Some(repaired) => toml::from_str::<Config>(&repaired).map_err(|_| err),
            None => Err(err),
        },
    }
}

/// Quote values that are a bare word — `from = USD`, `source = wise` — leaving
/// keys, numbers, booleans and trailing comments as written. `None` when no
/// line needed it, so a hopeless file fails as it did before.
fn quote_bare_words(text: &str) -> Option<String> {
    let mut changed = false;
    let mut out = String::with_capacity(text.len() + 8);
    for line in text.split_inclusive('\n') {
        match quote_line(line) {
            Some(fixed) => {
                changed = true;
                out.push_str(&fixed);
            }
            None => out.push_str(line),
        }
    }
    changed.then_some(out)
}

fn quote_line(line: &str) -> Option<String> {
    let (body, newline) = match line.strip_suffix("\r\n") {
        Some(body) => (body, "\r\n"),
        None => match line.strip_suffix('\n') {
            Some(body) => (body, "\n"),
            None => (line, ""),
        },
    };
    let trimmed = body.trim_start();
    if trimmed.starts_with('#') || trimmed.starts_with('[') {
        return None;
    }

    let equals = body.find('=')?;
    if body[..equals].contains(['"', '\'', '#']) {
        return None;
    }
    let rest = &body[equals + 1..];
    let value = rest.trim_start();
    // Arrays, inline tables, quoted strings, numbers and dates start elsewhere.
    if !value.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }

    // A comment belongs to the line, not to the value.
    let (word, comment) = match value.find(" #") {
        Some(at) => (&value[..at], &value[at..]),
        None => (value, ""),
    };
    let word = word.trim_end();
    if word == "true" || word == "false" {
        return None;
    }
    let bare = word
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !bare || !word.chars().any(|c| c.is_ascii_alphabetic()) {
        return None;
    }

    let start = equals + 1 + (rest.len() - value.len());
    let mut fixed = String::with_capacity(body.len() + 8);
    fixed.push_str(&body[..start]);
    fixed.push('"');
    fixed.push_str(word);
    fixed.push('"');
    fixed.push_str(comment);
    fixed.push_str(newline);
    Some(fixed)
}

/// First line only: TOML errors are multi-line and the tooltip is not.
fn brief(err: impl std::fmt::Display) -> String {
    let text = err.to_string();
    text.lines().next().unwrap_or("").to_string()
}

fn clean_code(raw: &str, fallback: &str) -> (String, bool) {
    let code: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphabetic())
        .collect::<String>()
        .to_ascii_uppercase();
    if code.len() == 3 {
        (code, false)
    } else {
        (fallback.to_string(), true)
    }
}

/// The offending value, short enough to survive in a tooltip.
fn shown(raw: &str) -> String {
    let text: String = raw.trim().chars().take(20).collect();
    format!("\"{text}\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sane() {
        let c = Config::default();
        assert_eq!(c.from, "USD");
        assert_eq!(c.to, "PHP");
        assert_eq!(c.decimals, 2);
        assert_eq!(c.source, "wise");
        assert!(c.show_pair, "a fresh install shows which pair it is");
        assert_eq!(c.refresh_minutes, 1, "Wise stamps one quote a minute");
    }

    #[test]
    fn starter_file_parses_back_to_the_same_pair() {
        let text = default_toml("AUD", "NZD");
        let c: Config = toml::from_str(&text).expect("starter file is valid TOML");
        assert_eq!((c.from.as_str(), c.to.as_str()), ("AUD", "NZD"));
        assert_eq!(c.source, "wise");
    }

    #[test]
    fn first_run_never_quotes_a_currency_against_itself() {
        let quote = locale_currency().unwrap_or_else(|| "PHP".to_string());
        let cfg = Config::first_run();
        assert_eq!(cfg.to, quote);
        assert_ne!(cfg.from, cfg.to);
        assert_eq!(cfg.source, "wise");
    }

    #[test]
    fn locale_currency_is_an_iso_code_when_present() {
        if let Some(code) = locale_currency() {
            assert_eq!(code.len(), 3, "{code}");
            assert!(code.chars().all(|c| c.is_ascii_uppercase()), "{code}");
        }
    }

    #[test]
    fn unknown_source_falls_back_to_ecb() {
        let (c, _) = Config {
            source: "  Reuters ".into(),
            ..Config::default()
        }
        .sanitised();
        assert_eq!(c.source, "ecb");
    }

    #[test]
    fn bad_codes_fall_back_and_say_so() {
        let (c, notice) = Config {
            from: "euro".into(),
            to: "u$d".into(),
            ..Config::default()
        }
        .sanitised();
        // "euro" keeps its four letters, so it is not a 3-letter code either.
        assert_eq!(c.from, "USD");
        assert_eq!(c.to, "PHP");
        let notice = notice.expect("a replaced code is not silent");
        assert!(notice.contains("from \"euro\""), "{notice}");
        assert!(notice.contains("using USD"), "{notice}");
        assert!(notice.contains("to \"u$d\""), "{notice}");
        assert!(notice.contains("using PHP"), "{notice}");
    }

    #[test]
    fn a_good_code_raises_no_complaint() {
        let (c, notice) = Config {
            from: " usd ".into(),
            ..Config::default()
        }
        .sanitised();
        assert_eq!(c.from, "USD");
        assert_eq!(notice, None, "a lower-case code is the same currency");
    }

    #[test]
    fn the_feed_source_and_its_address_are_kept() {
        let (c, notice) = Config {
            source: "  Feed ".into(),
            feed_url: "  https://example.com/v1/key/rate\n".into(),
            ..Config::default()
        }
        .sanitised();
        assert_eq!(c.source, "feed");
        assert_eq!(c.feed_url, "https://example.com/v1/key/rate");
        assert_eq!(notice, None);
    }

    #[test]
    fn the_starter_file_keeps_the_feed_options() {
        let text = default_toml("USD", "PHP");
        let c: Config = toml::from_str(&text).expect("starter file is valid TOML");
        assert_eq!(c.source, "wise");
        assert_eq!(c.feed_url, "", "no feed until one is pasted");
        assert!(text.contains("feed_url"), "the file explains the feed source");
    }

    #[test]
    fn swap_round_trips() {
        let mut c = Config::default();
        c.swap();
        assert_eq!((c.from.as_str(), c.to.as_str()), ("PHP", "USD"));
    }

    /// Files written by an older build name this option `show_delta`; an update
    /// must not quietly turn the arrow back on for somebody who turned it off.
    #[test]
    fn the_older_delta_key_still_sets_the_trend_arrow() {
        let (dir, file) = scratch("olddelta");
        std::fs::write(&file, "from = \"USD\"\nshow_delta = false\n").expect("write");

        let (cfg, notice) = Config::load_at(&file);
        assert_eq!(notice, None, "a readable file is not a complaint");
        assert!(!cfg.show_trend, "the old name still turns the arrow off");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file of its own, so the tests never touch the real settings.
    fn scratch(name: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "exchange-tray-config-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");
        let file = dir.join("config.toml");
        (dir, file)
    }

    #[test]
    fn an_unquoted_currency_code_is_read_as_written() {
        let (dir, file) = scratch("unquoted");
        std::fs::write(
            &file,
            "# written by hand\nfrom = AUD\nto = NZD # the pair I want\n\ndecimals = 3\nshow_pair = true\nrefresh_minutes = 30\nsource = wise\n",
        )
        .expect("write");

        let (cfg, notice) = Config::load_at(&file);
        assert_eq!(notice, None, "no complaint about a file we could read");
        assert_eq!((cfg.from.as_str(), cfg.to.as_str()), ("AUD", "NZD"));
        assert_eq!(cfg.source, "wise");
        assert_eq!(cfg.decimals, 3);
        assert!(cfg.show_pair);
        assert_eq!(cfg.refresh_minutes, 30);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn quoting_touches_only_bare_words() {
        let text = "from = USD\ndecimals = 2\nshow_pair = false\nsource = 'ecb'\n";
        let fixed = quote_bare_words(text).expect("two lines need it");
        assert_eq!(
            fixed,
            "from = \"USD\"\ndecimals = 2\nshow_pair = false\nsource = 'ecb'\n"
        );
        assert_eq!(quote_bare_words("from = \"USD\"\n"), None);
    }

    #[test]
    fn a_readable_file_with_a_bad_code_is_reported() {
        let (dir, file) = scratch("badcode");
        std::fs::write(&file, "from = \"euro\"\nto = \"PHP\"\n").expect("write");

        let (cfg, notice) = Config::load_at(&file);
        assert_eq!(cfg.from, "USD", "the code we can actually fetch");
        assert_eq!(cfg.to, "PHP");
        let notice = notice.expect("the log and tooltip are told");
        assert!(notice.starts_with("config.toml: from \"euro\""), "{notice}");
        assert!(!notice.contains("to \""), "only the bad code is named: {notice}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
