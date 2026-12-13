//! The last rate, kept on disk.
//!
//! On start the readout is filled from here, so it is never blank while the
//! connection is made. Two small files, written only when their content
//! changes: one for the rate, one for Wise's currency list.

use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::state::Quote;

#[derive(Serialize, Deserialize)]
struct Saved {
    from: String,
    to: String,
    rate: f64,
    stamp: u64,
    #[serde(default)]
    prev: Option<f64>,
}

#[derive(Serialize, Deserialize)]
struct Codes {
    #[serde(default)]
    stamp: u64,
    list: Vec<String>,
}

fn quote_path() -> std::path::PathBuf {
    Config::local_dir().join("last.json")
}

fn codes_path() -> std::path::PathBuf {
    Config::local_dir().join("currencies.json")
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &std::path::Path) -> Option<T> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn write_json<T: Serialize>(path: &std::path::Path, value: &T) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string(value) {
        let _ = std::fs::write(path, text);
    }
}

/// The rate the last run showed. A damaged file is simply no rate.
pub fn load_quote() -> Option<Quote> {
    let saved: Saved = read_json(&quote_path())?;
    if !(saved.rate.is_finite() && saved.rate > 0.0) {
        return None;
    }
    Some(Quote {
        from: saved.from,
        to: saved.to,
        rate: saved.rate,
        stamp: saved.stamp,
        prev: saved.prev,
    })
}

pub fn save_quote(quote: &Quote) {
    write_json(
        &quote_path(),
        &Saved {
            from: quote.from.clone(),
            to: quote.to.clone(),
            rate: quote.rate,
            stamp: quote.stamp,
            prev: quote.prev,
        },
    );
}

pub fn load_codes() -> (Vec<String>, u64) {
    match read_json::<Codes>(&codes_path()) {
        Some(codes) if !codes.list.is_empty() => (codes.list, codes.stamp),
        _ => (Vec::new(), 0),
    }
}

pub fn save_codes(list: &[String], stamp: u64) {
    write_json(
        &codes_path(),
        &Codes {
            stamp,
            list: list.to_vec(),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_rate_reads_back() {
        let quote = Quote {
            from: "USD".to_string(),
            to: "PHP".to_string(),
            rate: 64.0912,
            stamp: 1_797_165_782,
            prev: Some(64.05),
        };
        let text = serde_json::to_string(&Saved {
            from: quote.from.clone(),
            to: quote.to.clone(),
            rate: quote.rate,
            stamp: quote.stamp,
            prev: quote.prev,
        })
        .expect("serialises");
        let saved: Saved = serde_json::from_str(&text).expect("parses");
        assert_eq!(saved.rate, 64.0912);
        assert_eq!(saved.prev, Some(64.05));
        assert_eq!(saved.from, "USD");
    }

    #[test]
    fn a_rate_without_a_previous_value_still_parses() {
        let saved: Saved =
            serde_json::from_str(r#"{"from":"EUR","to":"USD","rate":1.1,"stamp":5}"#)
                .expect("parses");
        assert_eq!(saved.prev, None);
    }
}
