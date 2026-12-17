//! The settings, in a text file the user may also edit by hand.
//!
//! Everything here can be changed from the tray menu; the file is a convenience.
//! An older file's extra keys (`source`, `refresh_minutes`, `wise_token`) are
//! ignored and dropped on the next save, so an update starts cleanly.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::win32::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Base currency; the readout shows units of `to` per one `from`.
    pub from: String,
    pub to: String,
    pub decimals: usize,
    /// Show "EUR/USD 1.0907" instead of "USD 1.0907".
    pub show_pair: bool,
    /// Write currencies with their signs ("$/₱ 64.04") rather than their codes.
    pub symbols: bool,
    /// Show the up/down arrow after the number.
    ///
    /// Settings files written before this was named for what it draws still say
    /// `show_delta`; the alias keeps them meaning the same thing.
    #[serde(alias = "show_delta")]
    pub show_trend: bool,
    /// The rate feed: the full address, key included.
    /// Empty until one is pasted; nothing connects without it.
    pub feed_url: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            from: "USD".to_string(),
            to: "PHP".to_string(),
            decimals: 4,
            show_pair: true,
            symbols: false,
            show_trend: true,
            feed_url: String::new(),
        }
    }
}

/// How the readout writes the currencies in front of the number.
///
/// The two file keys behind it, `show_pair` and `symbols`, can say four
/// things; the window offers the three the readout can actually show.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Label {
    /// The quote currency only: "PHP 64.09".
    Code,
    /// Both codes: "USD/PHP 64.09".
    Pair,
    /// Signs, with the pair when both sides have one: "$/₱ 64.09".
    Signs,
}

impl Config {
    pub fn label(&self) -> Label {
        if self.symbols {
            Label::Signs
        } else if self.show_pair {
            Label::Pair
        } else {
            Label::Code
        }
    }

    pub fn set_label(&mut self, label: Label) {
        self.show_pair = matches!(label, Label::Pair | Label::Signs);
        self.symbols = matches!(label, Label::Signs);
    }
}

/// The commented starter file, written on first run with the pair chosen for
/// this machine.
pub fn default_toml(from: &str, to: &str) -> String {
    format!(
        r#"# Exchange Tray
# from / to: ISO currency codes (USD, EUR, GBP, JPY, PHP, ...).
# The readout shows how many units of `to` one unit of `from` is worth.
# Easiest way to change them: click the readout, or right-click the tray icon.
from = "{from}"
to = "{to}"

# decimal places in the taskbar
decimals = 4

# true -> "USD/PHP 63.9900", false -> "PHP 63.9900"
show_pair = true

# true -> "$/₱ 63.9900". Signs come from the CLDR data for every currency that has
# one of its own; the rest keep their code, and a pair is only written in signs
# when both sides have one.
symbols = false

# up/down arrow when the rate moved since the last one the feed sent
show_trend = true

# The rate feed: a Cloudflare Worker you deploy, which watches the Wise rate and
# tells this app when it changed. The address is
# https://exchange-tray-feed.your-name.workers.dev/v1/YOUR_KEY/rate
# and the app connects to it on its own. The key is a secret: keep it to yourself.
# The menu sets this for you with "Rate feed address...".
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

    /// The settings, a line for the user when the file could not be used, and
    /// whether this is the first start (the file was written just now).
    pub fn load_or_create() -> (Config, Option<String>, bool) {
        Self::load_at(&Self::path())
    }

    fn load_at(path: &Path) -> (Config, Option<String>, bool) {
        if !path.exists() {
            let cfg = Self::first_run();
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, default_toml(&cfg.from, &cfg.to));
            return (cfg, None, true);
        }

        let (cfg, notice) = match std::fs::read_to_string(path) {
            // Say so instead of quietly showing a different pair than the file asks for.
            Ok(text) => match parse(&text) {
                Ok(cfg) => cfg.sanitised(),
                Err(err) => fallback(brief(err)),
            },
            Err(err) => fallback(err.to_string()),
        };
        (cfg, notice, false)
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
            problems.push(format!("to {} is not a currency code, using {to}", shown(&self.to)));
        }
        self.to = to;

        self.decimals = self.decimals.min(8);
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
/// currency, which TOML cannot accept but which reads naturally.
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

/// Quote values that are a bare word — `from = USD` — leaving keys, numbers,
/// booleans and trailing comments as written. `None` when no line needed it, so
/// a hopeless file fails as it did before.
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
    let bare = word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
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
        assert_eq!(c.decimals, 4);
        assert!(c.show_pair, "a fresh install shows which pair it is");
        assert!(c.show_trend);
        assert!(c.feed_url.is_empty(), "no feed until one is pasted");
    }

    #[test]
    fn starter_file_parses_back_to_the_same_pair() {
        let text = default_toml("AUD", "NZD");
        let c: Config = toml::from_str(&text).expect("starter file is valid TOML");
        assert_eq!((c.from.as_str(), c.to.as_str()), ("AUD", "NZD"));
        assert_eq!(c.decimals, 4, "a fresh install starts with four decimals");
    }

    #[test]
    fn first_run_never_quotes_a_currency_against_itself() {
        let quote = locale_currency().unwrap_or_else(|| "PHP".to_string());
        let cfg = Config::first_run();
        assert_eq!(cfg.to, quote);
        assert_ne!(cfg.from, cfg.to);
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
    fn the_address_is_kept_and_trimmed() {
        let (c, notice) = Config {
            feed_url: "  https://example.com/v1/key/rate\n".into(),
            ..Config::default()
        }
        .sanitised();
        assert_eq!(c.feed_url, "https://example.com/v1/key/rate");
        assert_eq!(notice, None);
    }

    /// A settings file from the old app has a source and a refresh interval.
    /// They must not stop the file from being read.
    #[test]
    fn an_older_settings_file_still_loads() {
        let text = "from = \"EUR\"\nto = \"USD\"\nsource = \"wise\"\nrefresh_minutes = 5\n";
        let cfg: Config = toml::from_str(text).expect("unknown keys are ignored");
        assert_eq!((cfg.from.as_str(), cfg.to.as_str()), ("EUR", "USD"));
    }

    #[test]
    fn swap_round_trips() {
        let mut c = Config::default();
        c.swap();
        assert_eq!((c.from.as_str(), c.to.as_str()), ("PHP", "USD"));
    }

    #[test]
    fn the_label_is_one_of_three_and_round_trips() {
        let mut c = Config::default();
        assert_eq!(c.label(), Label::Pair, "a fresh install shows which pair");
        for label in [Label::Code, Label::Signs, Label::Pair] {
            c.set_label(label);
            assert_eq!(c.label(), label);
        }
        c.set_label(Label::Code);
        assert!(!c.show_pair && !c.symbols);
        c.set_label(Label::Signs);
        assert!(c.show_pair && c.symbols, "a pair of signs carries both sides");
    }

    #[test]
    fn quoting_touches_only_bare_words() {
        let text = "from = USD\ndecimals = 2\nshow_pair = false\n";
        let fixed = quote_bare_words(text).expect("one line needs it");
        assert_eq!(fixed, "from = \"USD\"\ndecimals = 2\nshow_pair = false\n");
        assert_eq!(quote_bare_words("from = \"USD\"\n"), None);
    }
}
