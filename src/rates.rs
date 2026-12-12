use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::symbols::symbol;

/// One ECB daily publication: the reference date plus every quoted currency
/// expressed as units per 1 EUR.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub date: String,
    /// Clock time of the quote in UTC, when the feed gives one (Wise does).
    #[serde(default)]
    pub time: Option<String>,
    pub rates: BTreeMap<String, f64>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// from == EUR
    Direct,
    /// to == EUR
    Inverse,
    /// neither side is EUR: crossed through the euro
    DerivedCross,
}

impl Kind {
    /// How this number came to be, phrased for a named provider.
    pub fn label(self, provider: &str) -> String {
        match self {
            Kind::Direct => format!("{provider} rate"),
            Kind::Inverse => format!("{provider} rate, inverted"),
            Kind::DerivedCross => "cross via EUR".to_string(),
        }
    }
}

/// Parse `eurofxref-daily.xml`.
///
/// The document nests `<Cube>` elements: the outer one holds a reference date,
/// the inner ones carry `currency`/`rate` attributes. Attributes are read by
/// name, so attribute order and the single-quoted style do not matter.
pub fn parse_ecb(xml: &str) -> Result<Snapshot, String> {
    use quick_xml::events::Event;
    use quick_xml::Reader;

    let mut reader = Reader::from_str(xml);
    let mut date = String::new();
    let mut rates: BTreeMap<String, f64> = BTreeMap::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                if e.name().as_ref() != b"Cube" {
                    continue;
                }
                let mut time = None;
                let mut currency = None;
                let mut rate = None;
                for attr in e.attributes().flatten() {
                    let value = String::from_utf8_lossy(attr.value.as_ref()).to_string();
                    match attr.key.as_ref() {
                        b"time" => time = Some(value),
                        b"currency" => currency = Some(value),
                        b"rate" => rate = Some(value),
                        _ => {}
                    }
                }
                if date.is_empty() {
                    if let Some(t) = time {
                        date = t;
                    }
                }
                if let (Some(currency), Some(rate)) = (currency, rate) {
                    if let Ok(value) = rate.parse::<f64>() {
                        if value > 0.0 && value.is_finite() {
                            rates.insert(currency.to_ascii_uppercase(), value);
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML parse error: {e}")),
            _ => {}
        }
    }

    if date.is_empty() {
        return Err("feed has no reference date".into());
    }
    if rates.is_empty() {
        return Err("feed has no rates".into());
    }
    Ok(Snapshot {
        date,
        time: None,
        rates,
    })
}

/// Units of `quote` per one unit of `base`, and how that number came to be.
pub fn pair(snap: &Snapshot, base: &str, quote: &str) -> Option<(f64, Kind)> {
    let base = base.trim().to_ascii_uppercase();
    let quote = quote.trim().to_ascii_uppercase();

    if base == quote {
        return Some((1.0, Kind::Direct));
    }

    let base_rate = if base == "EUR" {
        1.0
    } else {
        *snap.rates.get(&base)?
    };
    let quote_rate = if quote == "EUR" {
        1.0
    } else {
        *snap.rates.get(&quote)?
    };

    let kind = if base == "EUR" {
        Kind::Direct
    } else if quote == "EUR" {
        Kind::Inverse
    } else {
        Kind::DerivedCross
    };

    let value = quote_rate / base_rate;
    if value > 0.0 && value.is_finite() {
        Some((value, kind))
    } else {
        None
    }
}

pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Days since 1970-01-01 -> (year, month, day). Howard Hinnant's civil calendar.
pub fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((y + if m <= 2 { 1 } else { 0 }) as i32, m, d)
}

pub fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m as i64 - 3 } else { m as i64 + 9 };
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn parse_date(text: &str) -> Option<(i32, u32, u32)> {
    let mut parts = text.trim().split('-');
    let y = parts.next()?.parse::<i32>().ok()?;
    let m = parts.next()?.parse::<u32>().ok()?;
    let d = parts.next()?.parse::<u32>().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some((y, m, d))
}

fn weekday(days: i64) -> u32 {
    // 1970-01-01 was a Thursday.
    ((days + 4).rem_euclid(7)) as u32
}

/// Most recent weekday strictly before `today`, ignoring TARGET holidays.
pub fn previous_business_day(today: (i32, u32, u32)) -> (i32, u32, u32) {
    let mut days = days_from_civil(today.0, today.1, today.2) - 1;
    while weekday(days) == 0 || weekday(days) == 6 {
        days -= 1;
    }
    civil_from_days(days)
}

pub fn fmt_utc(unix: u64) -> String {
    let days = (unix / 86_400) as i64;
    let secs = unix % 86_400;
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02} UTC",
        secs / 3600,
        (secs % 3600) / 60
    )
}

/// Why a displayed value should be considered stale, if it is.
pub fn stale_reason(as_of: &str, fetched_at: u64, now: u64) -> Option<&'static str> {
    if fetched_at == 0 {
        return Some("never fetched");
    }
    if now.saturating_sub(fetched_at) > 36 * 3600 {
        return Some("no refresh for over 36 hours");
    }
    let date = parse_date(as_of)?;
    let today = civil_from_days((now / 86_400) as i64);
    let expected = previous_business_day(today);
    if date < expected {
        return Some("reference date is older than the previous business day");
    }
    None
}

pub fn fmt_value(value: f64, decimals: usize) -> String {
    format!("{:.*}", decimals.min(8), value)
}

/// What goes in front of the number: the pair or the quote currency, as codes or
/// as signs. A sign is only used when it says something - for a pair both sides
/// need one and they must differ - so `kr/kr` and `CHF/₱` cannot appear.
pub fn head_for(base: &str, quote: &str, show_pair: bool, symbols: bool) -> String {
    let base = base.trim().to_ascii_uppercase();
    let quote = quote.trim().to_ascii_uppercase();
    if symbols {
        let (base_sign, quote_sign) = (symbol(&base), symbol(&quote));
        if show_pair {
            if !base_sign.is_empty() && !quote_sign.is_empty() && base_sign != quote_sign {
                return format!("{base_sign}/{quote_sign}");
            }
        } else if !quote_sign.is_empty() {
            return quote_sign.to_string();
        }
    }
    if show_pair {
        format!("{base}/{quote}")
    } else {
        quote
    }
}

/// The taskbar line: "USD 1.0907 ↗", "—" when there is nothing to show.
#[allow(clippy::too_many_arguments)]
pub fn format_line(
    base: &str,
    quote: &str,
    value: Option<f64>,
    previous: Option<f64>,
    decimals: usize,
    show_pair: bool,
    symbols: bool,
    show_trend: bool,
    stale: bool,
) -> String {
    let mut line = match value {
        None => "—".to_string(),
        Some(v) => {
            let head = head_for(base, quote, show_pair, symbols);
            let mut text = format!("{head} {}", fmt_value(v, decimals));
            if show_trend {
                if let Some(prev) = previous {
                    let epsilon = 10f64.powi(-(decimals.min(8) as i32)) / 2.0;
                    if v > prev + epsilon {
                        text.push_str(" ↗");
                    } else if v < prev - epsilon {
                        text.push_str(" ↘");
                    }
                }
            }
            text
        }
    };
    if stale && value.is_some() {
        line.push('·');
    }
    line
}

/// Tooltip text: the number, then where it came from and the time of the quote.
///
/// The time to show is the quote's own stamp, not when the app asked for it: the
/// user wants to know how current the number is, and the ask happens on a timer.
#[allow(clippy::too_many_arguments)]
pub fn format_tooltip(
    base: &str,
    quote: &str,
    value: Option<f64>,
    kind: Option<Kind>,
    decimals: usize,
    date: &str,
    time: Option<&str>,
    stale: Option<&str>,
    provider: &str,
) -> String {
    let pair = format!(
        "{}/{}",
        base.trim().to_ascii_uppercase(),
        quote.trim().to_ascii_uppercase()
    );
    let mut parts = Vec::with_capacity(5);
    match value {
        Some(v) => parts.push(format!("{pair} {}", fmt_value(v, decimals))),
        None => parts.push(format!("{pair} —")),
    }
    parts.push(
        kind.map(|k| k.label(provider))
            .unwrap_or_else(|| format!("{provider} rate")),
    );
    if !date.is_empty() {
        parts.push(match time {
            Some(clock) => format!("as of {date} {clock} UTC"),
            None => format!("as of {date}"),
        });
    }
    if let Some(reason) = stale {
        parts.push(format!("STALE: {reason}"));
    }
    parts.join(" · ")
}

/// The quote's own moment, in seconds since the epoch, when the snapshot carries
/// a clock time. The ECB publishes only a date, so it has none.
pub fn snap_unix(snap: &Snapshot) -> Option<u64> {
    let (y, m, d) = parse_date(&snap.date)?;
    let clock = snap.time.as_deref()?;
    let hh: u64 = clock.get(..2)?.parse().ok()?;
    let mm: u64 = clock.get(3..5)?.parse().ok()?;
    if hh > 23 || mm > 59 {
        return None;
    }
    let days = days_from_civil(y, m, d);
    if days < 0 {
        return None;
    }
    Some(days as u64 * 86_400 + hh * 3600 + mm * 60)
}

/// Parse a Wise rate response.
///
/// The documented `api.wise.com/v1/rates` endpoint answers with a single object
/// (`rate`, `source`, `target`, `time`), while Wise's public site feed answers
/// with hourly samples (`value`, `time` in milliseconds). Both are accepted; for
/// the array the newest sample wins.
pub fn parse_wise(body: &str) -> Result<Snapshot, String> {
    let parsed: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("JSON parse error: {e}"))?;

    let entry = match parsed.as_array() {
        None => &parsed,
        Some(samples) => samples
            .iter()
            .max_by_key(|s| s.get("time").and_then(|t| t.as_u64()).unwrap_or(0))
            .ok_or("Wise response had no samples")?,
    };

    let source = entry
        .get("source")
        .and_then(|v| v.as_str())
        .ok_or("Wise response has no source currency")?;
    let target = entry
        .get("target")
        .and_then(|v| v.as_str())
        .ok_or("Wise response has no target currency")?;
    let rate = entry
        .get("rate")
        .or_else(|| entry.get("value"))
        .and_then(|v| v.as_f64())
        .ok_or("Wise response has no rate")?;
    if !(rate.is_finite() && rate > 0.0) {
        return Err("Wise response rate is not usable".into());
    }

    // Stored as a ratio table, so the inverse pair works too; there is no third
    // currency to cross through, which is exactly what the widget shows.
    let mut rates = BTreeMap::new();
    rates.insert(source.to_ascii_uppercase(), 1.0);
    rates.insert(target.to_ascii_uppercase(), rate);

    let (date, time) = wise_stamp(entry)?;
    Ok(Snapshot {
        date,
        time: Some(time),
        rates,
    })
}

/// Parse `api.wise.com/v1/currencies`: a JSON array of `{ "code": "AUD", ... }`.
///
/// This is Wise's own answer to which currencies it handles, so the menu can
/// follow it instead of a list baked into the binary.
pub fn parse_wise_currencies(body: &str) -> Result<Vec<String>, String> {
    let parsed: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("JSON parse error: {e}"))?;
    let entries = parsed.as_array().ok_or("currency list is not an array")?;

    let mut codes: Vec<String> = entries
        .iter()
        .filter_map(|entry| entry.get("code").and_then(|code| code.as_str()))
        .map(|code| code.trim().to_ascii_uppercase())
        .filter(|code| code.len() == 3 && code.chars().all(|c| c.is_ascii_alphabetic()))
        .collect();
    codes.sort();
    codes.dedup();

    if codes.is_empty() {
        return Err("currency list had no usable codes".into());
    }
    Ok(codes)
}

/// The date and clock time of a quote, as UTC. Wise uses two shapes: an ISO
/// string with an offset (documented API) or milliseconds since the epoch
/// (public feed).
fn wise_stamp(entry: &serde_json::Value) -> Result<(String, String), String> {
    let seconds = match entry.get("time") {
        Some(serde_json::Value::String(text)) => {
            iso_seconds(text).ok_or("Wise timestamp is not a date")?
        }
        Some(serde_json::Value::Number(number)) => {
            number.as_i64().ok_or("Wise timestamp is not a number")? / 1000
        }
        _ => return Err("Wise response has no timestamp".into()),
    };
    if seconds < 0 {
        return Err("Wise timestamp is before 1970".into());
    }

    let seconds = seconds as u64;
    let (y, m, d) = civil_from_days((seconds / 86_400) as i64);
    let clock = seconds % 86_400;
    Ok((
        format!("{y:04}-{m:02}-{d:02}"),
        format!("{:02}:{:02}", clock / 3600, (clock % 3600) / 60),
    ))
}

/// Seconds since the epoch for `YYYY-MM-DDTHH:MM:SS` with an optional
/// `+HHMM`/`-HHMM` offset, as Wise sends it; no offset means UTC.
fn iso_seconds(text: &str) -> Option<i64> {
    let (y, m, d) = parse_date(text.get(..10)?)?;
    let clock = text.get(11..16)?;
    let hh: i64 = clock.get(..2)?.parse().ok()?;
    let mm: i64 = clock.get(3..5)?.parse().ok()?;
    let ss: i64 = text.get(17..19).and_then(|s| s.parse().ok()).unwrap_or(0);
    let mut seconds = days_from_civil(y, m, d) * 86_400 + hh * 3_600 + mm * 60 + ss;
    if let Some(zone) = text.get(19..).filter(|zone| zone.len() == 5) {
        let sign = if zone.starts_with('-') { -1 } else { 1 };
        let oh: i64 = zone.get(1..3)?.parse().ok()?;
        let om: i64 = zone.get(3..5)?.parse().ok()?;
        seconds -= sign * (oh * 3_600 + om * 60);
    }
    Some(seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEC01: &str = include_str!("../tests/fixtures/ecb-2026-12-01.xml");
    const NOV28: &str = include_str!("../tests/fixtures/ecb-2026-11-28.xml");

    fn snap_dec01() -> Snapshot {
        parse_ecb(DEC01).expect("fixture parses")
    }

    #[test]
    fn parses_the_published_reference_date_and_rates() {
        let snap = snap_dec01();
        assert_eq!(snap.date, "2026-12-01");
        assert_eq!(snap.rates.get("USD"), Some(&1.0907));
        assert_eq!(snap.rates.get("JPY"), Some(&174.37));
        assert_eq!(snap.rates.len(), 29);
    }

    #[test]
    fn euro_itself_is_never_a_quoted_row() {
        assert!(!snap_dec01().rates.contains_key("EUR"));
    }

    #[test]
    fn suspended_currency_has_no_rate() {
        let snap = snap_dec01();
        assert!(!snap.rates.contains_key("RUB"));
        assert!(pair(&snap, "EUR", "RUB").is_none());
    }

    #[test]
    fn direct_inverse_and_cross_are_labelled() {
        let snap = snap_dec01();
        let (usd, kind) = pair(&snap, "EUR", "USD").unwrap();
        assert!((usd - 1.0907).abs() < 1e-9);
        assert_eq!(kind, Kind::Direct);

        let (eur, kind) = pair(&snap, "USD", "EUR").unwrap();
        assert!((eur - 1.0 / 1.0907).abs() < 1e-9);
        assert_eq!(kind, Kind::Inverse);

        let (jpy, kind) = pair(&snap, "USD", "JPY").unwrap();
        assert!((jpy - 174.37 / 1.0907).abs() < 1e-9);
        assert_eq!(kind, Kind::DerivedCross);
    }

    #[test]
    fn second_fixture_is_a_different_publication() {
        let snap = parse_ecb(NOV28).unwrap();
        assert_eq!(snap.date, "2026-11-28");
        assert_eq!(snap.rates.get("USD"), Some(&1.0957));
    }

    #[test]
    fn rubbish_feed_is_rejected() {
        assert!(parse_ecb("<html>404</html>").is_err());
        assert!(parse_ecb("").is_err());
    }

    #[test]
    fn business_days_skip_weekends() {
        // Monday 2026-12-07 -> Friday 2026-12-04
        assert_eq!(previous_business_day((2026, 12, 7)), (2026, 12, 4));
        // Saturday 2026-12-05 -> Friday 2026-12-04
        assert_eq!(previous_business_day((2026, 12, 5)), (2026, 12, 4));
        // Wednesday 2026-12-02 -> Tuesday 2026-12-01
        assert_eq!(previous_business_day((2026, 12, 2)), (2026, 12, 1));
    }

    #[test]
    fn civil_conversions_round_trip() {
        for days in [-25_000i64, 0, 1, 20_000, 20_800] {
            let (y, m, d) = civil_from_days(days);
            assert_eq!(days_from_civil(y, m, d), days);
        }
        assert_eq!(civil_from_days(0), (1970, 1, 1));
    }

    #[test]
    fn staleness_uses_date_and_fetch_age() {
        // 2026-12-02 12:00 UTC, fetched an hour ago, Tuesday publication.
        let now = 1_796_020_800 + 43_200;
        assert!(stale_reason("2026-12-01", now - 3_600, now).is_none());
        // Same fetch but the feed still carries last week's date.
        assert!(stale_reason("2026-11-24", now - 3_600, now).is_some());
        // Nothing fetched for two days.
        assert!(stale_reason("2026-12-01", now - 40 * 3_600, now).is_some());
        // Never fetched.
        assert!(stale_reason("2026-12-01", 0, now).is_some());
    }

    #[test]
    fn line_formatting() {
        assert_eq!(
            format_line("EUR", "USD", Some(1.0907), None, 4, false, false, true, false),
            "USD 1.0907"
        );
        assert_eq!(
            format_line("EUR", "USD", Some(1.0907), Some(1.0800), 4, false, false, true, false),
            "USD 1.0907 ↗"
        );
        assert_eq!(
            format_line("USD", "JPY", Some(159.87), Some(160.0), 2, true, false, true, false),
            "USD/JPY 159.87 ↘"
        );
        assert_eq!(
            format_line("EUR", "GBP", Some(0.8354), None, 4, false, false, false, true),
            "GBP 0.8354·"
        );
        assert_eq!(
            format_line("EUR", "USD", None, None, 4, false, false, true, false),
            "—"
        );
    }

    #[test]
    fn signs_replace_codes_when_asked() {
        assert_eq!(head_for("USD", "PHP", true, true), "$/₱");
        assert_eq!(head_for("USD", "PHP", false, true), "₱");
        assert_eq!(head_for("USD", "PHP", true, false), "USD/PHP");
        // A pair is only written in signs when both of them have one.
        assert_eq!(head_for("CHF", "PHP", true, true), "Fr./₱");
        assert_eq!(head_for("CHF", "PHP", false, true), "₱");
        // Signs CLDR gives to more than one currency stay codes: SEK and NOK share
        // "kr", and ARS would claim USD's "$".
        assert_eq!(head_for("SEK", "NOK", true, true), "SEK/NOK");
        assert_eq!(head_for("ARS", "USD", true, true), "ARS/USD");
        assert_eq!(head_for("PLN", "THB", true, true), "zł/฿");
        // SAR has no sign of its own, so the pair keeps both codes.
        assert_eq!(head_for("SAR", "PHP", true, true), "SAR/PHP");
        assert_eq!(head_for("SAR", "PHP", false, true), "₱");
        assert_eq!(symbol("php"), "₱");
        assert_eq!(
            format_line("USD", "PHP", Some(64.04), None, 2, true, true, true, false),
            "$/₱ 64.04"
        );
    }

    #[test]
    fn tooltip_names_the_source_and_the_date() {
        let text = format_tooltip(
            "EUR",
            "USD",
            Some(1.0907),
            Some(Kind::Direct),
            4,
            "2026-12-01",
            None,
            None,
            "ECB",
        );
        assert!(text.starts_with("EUR/USD 1.0907"));
        assert!(text.contains("ECB rate"));
        assert!(text.contains("as of 2026-12-01"));
    }

    #[test]
    fn the_quote_stamp_is_a_moment_in_time() {
        let snap = Snapshot {
            date: "2026-12-03".to_string(),
            time: Some("10:43".to_string()),
            rates: BTreeMap::new(),
        };
        let stamp = snap_unix(&snap).expect("a Wise snapshot has a stamp");
        assert_eq!(
            stamp,
            days_from_civil(2026, 12, 3) as u64 * 86_400 + 10 * 3600 + 43 * 60
        );
        assert_eq!(stamp % 60, 0);

        // The ECB gives a date and no clock, so there is no moment to align to.
        let daily = Snapshot {
            date: "2026-12-03".to_string(),
            time: None,
            rates: BTreeMap::new(),
        };
        assert_eq!(snap_unix(&daily), None);
    }

    #[test]
    fn parses_a_wise_single_rate_response() {
        let body = r#"{"rate":63.9958,"source":"USD","target":"PHP","time":"2026-12-03T10:43:31+0000"}"#;
        let snap = parse_wise(body).expect("object parses");
        assert_eq!(snap.date, "2026-12-03");
        assert_eq!(snap.time.as_deref(), Some("10:43"));
        let (value, _) = pair(&snap, "USD", "PHP").expect("pair");
        assert!((value - 63.9958).abs() < 1e-9);
    }

    #[test]
    fn a_quoted_offset_is_converted_to_utc() {
        let body = r#"{"rate":1.1,"source":"EUR","target":"USD","time":"2026-12-03T12:30:00+0200"}"#;
        let snap = parse_wise(body).expect("object parses");
        assert_eq!(snap.date, "2026-12-03");
        assert_eq!(snap.time.as_deref(), Some("10:30"));
    }

    #[test]
    fn tooltip_gives_the_mid_market_name_and_the_quote_time() {
        let text = format_tooltip(
            "USD",
            "PHP",
            Some(64.085),
            Some(Kind::Direct),
            2,
            "2026-12-03",
            Some("10:43"),
            None,
            "Wise mid-market",
        );
        assert!(text.contains("as of 2026-12-03 10:43 UTC"), "{text}");
        assert!(text.contains("Wise mid-market rate"), "{text}");
    }

    #[test]
    fn parses_the_wise_currency_list() {
        let body = r#"[{"code":"AUD","symbol":"A$"},{"code":"afn"},{"code":"PHP"},{"code":"PHP"}]
"#;
        let codes = parse_wise_currencies(body).expect("list parses");
        assert_eq!(codes, vec!["AFN".to_string(), "AUD".to_string(), "PHP".to_string()]);
        assert!(parse_wise_currencies(r#"{"error":"missing_token"}"#).is_err());
        assert!(parse_wise_currencies("[]").is_err());
    }

    #[test]
    fn wise_site_feed_takes_the_newest_sample() {
        let body = r#"[{"source":"USD","target":"PHP","value":63.96,"time":1796223600000},{"source":"USD","target":"PHP","value":64.004,"time":1796234400000}]"#;
        let snap = parse_wise(body).expect("array parses");
        assert_eq!(snap.time.as_deref(), Some("18:00"));
        let (value, _) = pair(&snap, "USD", "PHP").expect("pair");
        assert!((value - 64.004).abs() < 1e-9);
        let (inverse, _) = pair(&snap, "PHP", "USD").expect("inverse pair");
        assert!((inverse - 1.0 / 64.004).abs() < 1e-12);
    }

    #[test]
    fn wise_error_body_is_rejected() {
        let body = r#"{"error":"missing_token","error_description":"Missing token"}"#;
        assert!(parse_wise(body).is_err());
    }
}
