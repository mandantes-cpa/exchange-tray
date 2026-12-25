//! What the readout says and what the tooltip says.
//!
//! Everything here is a pure function of a rate and the settings, so the text on
//! the taskbar and the text in the tooltip are built by the same rules and can be
//! checked without a window.

use crate::symbols::symbol;

/// The two strings the UI draws.
pub struct Display {
    pub line: String,
    pub tooltip: String,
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

/// `2026-12-13 08:03 UTC`, the clock the tooltip shows.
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
pub fn line(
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
    let mut text = match value {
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
        text.push('·');
    }
    text
}

/// How old a weekend quote must be before the tooltip calls the market closed.
const MARKET_OLD: u64 = 2 * 3600;

/// Saturday or Sunday by the UTC clock.
fn is_weekend(unix: u64) -> bool {
    // 1970-01-01 was a Thursday, so day 0 maps to 4 with Sunday as 0.
    let weekday = (unix / 86_400 + 4) % 7;
    weekday == 0 || weekday == 6
}

/// Tooltip text: the number, where it came from, when, and any problem.
#[allow(clippy::too_many_arguments)]
pub fn tooltip(
    base: &str,
    quote: &str,
    value: Option<f64>,
    decimals: usize,
    stamp: Option<u64>,
    status: &str,
    stale: Option<&str>,
    error: Option<&str>,
    now: u64,
) -> String {
    let pair = format!(
        "{}/{}",
        base.trim().to_ascii_uppercase(),
        quote.trim().to_ascii_uppercase()
    );
    let mut parts: Vec<String> = Vec::with_capacity(5);
    match value {
        Some(v) => parts.push(format!("{pair} {}", fmt_value(v, decimals))),
        None => parts.push(format!("{pair} —")),
    }
    parts.push("Wise mid-market rate, from your rate feed".to_string());
    if let Some(at) = stamp {
        parts.push(format!("as of {}", fmt_utc(at)));
        if is_weekend(now) && now.saturating_sub(at) > MARKET_OLD {
            parts.push("Market closed".to_string());
        }
    }
    parts.push(status.to_string());
    if let Some(reason) = stale {
        parts.push(format!("STALE: {reason}"));
    }
    let mut text = parts.join(" · ");
    if let Some(why) = error {
        text.push_str(" · ");
        text.push_str(why);
    }
    if text.len() > 250 {
        // Cut on a character boundary: a tooltip is not worth a panic.
        let mut cut = 250;
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        text.truncate(cut);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_shows_the_pair_the_number_and_the_direction() {
        let up = line("USD", "PHP", Some(64.13), Some(64.09), 2, true, false, true, false);
        assert_eq!(up, "USD/PHP 64.13 ↗");
        let down = line("USD", "PHP", Some(64.05), Some(64.09), 2, true, false, true, false);
        assert_eq!(down, "USD/PHP 64.05 ↘");
        // A move smaller than half the last shown digit is not a direction.
        let flat = line("USD", "PHP", Some(64.0901), Some(64.09), 2, true, false, true, false);
        assert_eq!(flat, "USD/PHP 64.09");
    }

    #[test]
    fn the_line_can_drop_the_pair_or_use_signs() {
        assert_eq!(line("USD", "PHP", Some(64.09), None, 2, false, false, true, false), "PHP 64.09");
        assert_eq!(line("USD", "PHP", Some(64.09), None, 2, true, true, true, false), "$/₱ 64.09");
        assert_eq!(line("USD", "PHP", Some(64.09), None, 2, false, true, true, false), "₱ 64.09");
        // A pair is only written in signs when both sides have one.
        assert_eq!(line("ISK", "JPY", Some(0.9), None, 2, true, true, true, false), "ISK/JPY 0.90");
    }

    #[test]
    fn a_stale_rate_is_marked_and_an_empty_one_is_a_dash() {
        assert_eq!(line("USD", "PHP", Some(64.09), None, 2, true, false, false, true), "USD/PHP 64.09·");
        assert_eq!(line("USD", "PHP", None, None, 2, true, false, true, true), "—");
    }

    #[test]
    fn the_tooltip_names_the_source_the_time_and_the_status() {
        let text = tooltip(
            "USD",
            "PHP",
            Some(64.09),
            2,
            Some(1_797_165_782),
            "live",
            None,
            None,
            1_797_165_782,
        );
        assert_eq!(
            text,
            "USD/PHP 64.09 · Wise mid-market rate, from your rate feed · as of 2026-12-13 12:43 UTC · live"
        );
    }

    #[test]
    fn the_tooltip_keeps_a_problem_inside_its_limit() {
        let reason = "x".repeat(400);
        let text = tooltip("USD", "PHP", None, 2, None, "waiting", Some("stale"), Some(&reason), 0);
        assert!(text.len() <= 250, "{}", text.len());
        assert!(text.starts_with("USD/PHP —"), "{text}");
    }

    #[test]
    fn a_weekend_quote_that_is_old_says_the_market_is_closed() {
        // 2026-12-12 00:00 UTC is a Saturday.
        let saturday = 1_797_033_600;
        let friday_quote = saturday - 3 * 3600;
        let text = tooltip(
            "USD",
            "PHP",
            Some(64.09),
            2,
            Some(friday_quote),
            "live",
            None,
            None,
            saturday,
        );
        assert!(
            text.contains(" · Market closed · live"),
            "{text}"
        );

        // A fresh quote on the weekend does not say it.
        let fresh = tooltip(
            "USD", "PHP", Some(64.09), 2, Some(saturday), "live", None, None, saturday + 60,
        );
        assert!(!fresh.contains("Market closed"), "{fresh}");

        // An old quote on a weekday does not say it.
        let monday = 1_797_249_600; // 2026-12-14 12:00 UTC
        let weekday = tooltip(
            "USD",
            "PHP",
            Some(64.09),
            2,
            Some(monday - 3 * 3600),
            "live",
            None,
            None,
            monday,
        );
        assert!(!weekday.contains("Market closed"), "{weekday}");
    }

    #[test]
    fn the_weekend_is_saturday_and_sunday_in_utc() {
        // 2026-12-12 00:00 UTC is a Saturday.
        let saturday = 1_797_033_600;
        assert!(!is_weekend(saturday - 1));
        assert!(is_weekend(saturday));
        assert!(is_weekend(saturday + 86_400));
        assert!(!is_weekend(saturday + 2 * 86_400));
    }

    #[test]
    fn the_clock_is_utc_and_reads_the_right_day() {
        // 2026-12-13 12:43 UTC
        assert_eq!(fmt_utc(1_797_165_782), "2026-12-13 12:43 UTC");
        assert_eq!(fmt_utc(0), "1970-01-01 00:00 UTC");
        // Leap day.
        assert_eq!(fmt_utc(1_709_164_800), "2024-02-29 00:00 UTC");
    }
}
