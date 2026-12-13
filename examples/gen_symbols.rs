//! Regenerate `src/symbols.rs` from the vendored CLDR extract.
//!
//! ```text
//! cargo run --example gen_symbols
//! ```
//!
//! The fixture in `tests/fixtures/cldr-currencies-en.json` is the published CLDR
//! data for the `en` locale, with its source URL and the SHA-256 of the file it
//! was cut from, so the table can be rebuilt and diffed instead of retyped from
//! memory.
//!
//! Which field to trust, and which signs to keep, is the only judgement here:
//!
//! 1. CLDR's `symbol` is what its own UI prints, so it wins when it says
//!    something other than the code.
//! 2. `symbol-alt-narrow` is the compact form (`PLN` -> zł, `THB` -> ฿,
//!    `UAH` -> ₴). It is used only for currencies whose `symbol` is the bare code,
//!    and only when the mark names a single currency: four currencies share
//!    "kr", three share "Rs", and `ARS` would claim "$", which is `USD`'s.
//! 3. Everything else keeps its code, which is never wrong.

use std::collections::{HashMap, HashSet};
use std::fs;

const LOOKUP_AND_TESTS: &str = r#"
/// The sign for `code`, or "" when CLDR has nothing better than the code itself.
///
/// Case and surrounding spaces do not matter; anything that is not a short ASCII
/// code is unknown.
pub fn symbol(code: &str) -> &'static str {
    let trimmed = code.trim();
    if trimmed.is_empty() || trimmed.len() > 8 || !trimmed.is_ascii() {
        return "";
    }
    let mut key = [0u8; 8];
    for (slot, byte) in key.iter_mut().zip(trimmed.as_bytes()) {
        *slot = byte.to_ascii_uppercase();
    }
    let key = match std::str::from_utf8(&key[..trimmed.len()]) {
        Ok(text) => text,
        Err(_) => return "",
    };
    match TABLE.binary_search_by(|(code, _)| (*code).cmp(key)) {
        Ok(index) => TABLE[index].1,
        Err(_) => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeSet, HashMap, HashSet};

    /// The fixture is the published CLDR data and this is the rule the generator
    /// applies, restated here so neither side can drift unnoticed.
    fn expected(currencies: &serde_json::Map<String, serde_json::Value>) -> BTreeSet<(String, String)> {
        let field = |entry: &serde_json::Value, key: &str| entry[key].as_str().unwrap_or("").to_string();
        let mut primary: Vec<(String, String)> = Vec::new();
        let mut secondary: Vec<(String, String)> = Vec::new();
        for (code, entry) in currencies {
            let symbol = field(entry, "symbol");
            let narrow = field(entry, "narrow");
            if !symbol.is_empty() && symbol != *code {
                primary.push((code.clone(), symbol));
            } else if !narrow.is_empty() && narrow != *code {
                secondary.push((code.clone(), narrow));
            }
        }
        let claimed: HashSet<String> = primary.iter().map(|(_, sign)| sign.clone()).collect();
        let mut counts: HashMap<String, usize> = HashMap::new();
        for (_, sign) in &secondary {
            *counts.entry(sign.clone()).or_default() += 1;
        }
        let mut rows: BTreeSet<(String, String)> = primary.into_iter().collect();
        for (code, sign) in secondary {
            let unique = counts.get(&sign).copied().unwrap_or(0) == 1;
            if !claimed.contains(&sign) && unique {
                rows.insert((code, sign));
            }
        }
        rows
    }

    #[test]
    fn table_matches_the_cldr_fixture() {
        let json: serde_json::Value =
            serde_json::from_str(include_str!("../tests/fixtures/cldr-currencies-en.json"))
                .expect("the vendored CLDR extract parses");
        let currencies = json["currencies"].as_object().expect("currencies");
        let want = expected(currencies);

        for (code, sign) in &want {
            assert_eq!(
                symbol(code),
                sign.as_str(),
                "{code} is out of step with the CLDR fixture - run `cargo run --example gen_symbols`"
            );
        }
        assert_eq!(
            TABLE.len(),
            want.len(),
            "the table and the fixture disagree - run `cargo run --example gen_symbols`"
        );
        for (code, _) in TABLE {
            assert!(
                want.iter().any(|(wanted, _)| wanted == code),
                "{code} is in the table but not in the rule"
            );
            assert_eq!(
                symbol(code),
                want.iter()
                    .find(|(wanted, _)| wanted == code)
                    .map(|(_, sign)| sign.as_str())
                    .unwrap_or("")
            );
        }
        for (code, entry) in currencies {
            let symbol_field = entry["symbol"].as_str().unwrap_or("");
            if symbol_field.is_empty() || symbol_field == code.as_str() {
                // Only listed when its narrow form names one currency.
                let listed = TABLE.iter().any(|(c, _)| c == code);
                if !listed {
                    assert_eq!(symbol(code), "", "{code} should not have a sign");
                }
            }
        }
    }

    #[test]
    fn table_is_sorted_and_holds_only_real_signs() {
        assert!(TABLE.windows(2).all(|pair| pair[0].0 < pair[1].0));
        for (code, sign) in TABLE {
            assert_eq!(code.len(), 3, "{code} is not an ISO code");
            assert!(!sign.is_empty() && sign != code, "{code} has no sign");
        }
    }

    #[test]
    fn lookup_ignores_case_and_space() {
        assert_eq!(symbol(" php "), "₱");
        assert_eq!(symbol("eur"), "€");
        assert_eq!(symbol(""), "");
        assert_eq!(symbol("ZZZZ"), "");
        assert_eq!(symbol("\u{20ac}"), "");
    }
}
"#;

fn field(entry: &serde_json::Value, key: &str) -> String {
    entry[key].as_str().unwrap_or("").to_string()
}

fn main() {
    let fixture =
        fs::read_to_string("tests/fixtures/cldr-currencies-en.json").expect("read the fixture");
    let json: serde_json::Value = serde_json::from_str(&fixture).expect("the fixture is JSON");
    let currencies = json["currencies"].as_object().expect("currencies");
    let source = json["source"].as_str().unwrap_or("?");
    let digest = json["sha256"].as_str().unwrap_or("?");
    let locale = json["locale"].as_str().unwrap_or("?");

    let mut primary: Vec<(String, String)> = Vec::new();
    let mut secondary: Vec<(String, String)> = Vec::new();
    for (code, entry) in currencies {
        let symbol = field(entry, "symbol");
        let narrow = field(entry, "narrow");
        if !symbol.is_empty() && symbol != *code {
            primary.push((code.clone(), symbol));
        } else if !narrow.is_empty() && narrow != *code {
            secondary.push((code.clone(), narrow));
        }
    }

    let claimed: HashSet<String> = primary.iter().map(|(_, sign)| sign.clone()).collect();
    let mut counts: HashMap<String, usize> = HashMap::new();
    for (_, sign) in &secondary {
        *counts.entry(sign.clone()).or_default() += 1;
    }
    let dropped_shared: Vec<String> = secondary
        .iter()
        .filter(|(_, sign)| counts.get(sign).copied().unwrap_or(0) > 1)
        .map(|(code, _)| code.clone())
        .collect();
    let dropped_taken: Vec<String> = secondary
        .iter()
        .filter(|(_, sign)| claimed.contains(sign))
        .map(|(code, _)| code.clone())
        .collect();

    let mut rows: Vec<(String, String)> = primary;
    for (code, sign) in secondary {
        let shared = counts.get(&sign).copied().unwrap_or(0) > 1;
        if !shared && !claimed.contains(&sign) {
            rows.push((code, sign));
        }
    }
    rows.sort();

    let mut out = String::new();
    out.push_str("// Generated from the CLDR fixture by `cargo run --example gen_symbols`.\n");
    out.push_str("// Do not edit by hand: change the fixture or the generator and run it again.\n");
    out.push_str("//\n");
    out.push_str(&format!("// Source: CLDR {locale} currency data\n//   {source}\n"));
    out.push_str(&format!("// Upstream sha256: {digest}\n"));
    out.push_str(&format!(
        "// Narrow marks left out because another currency already owns them: {}\n",
        if dropped_taken.is_empty() {
            "none".to_string()
        } else {
            dropped_taken.join(", ")
        }
    ));
    out.push_str(&format!(
        "// Narrow marks shared by several currencies: {}\n\n",
        if dropped_shared.is_empty() {
            "none".to_string()
        } else {
            dropped_shared.join(", ")
        }
    ));
    out.push_str(&format!(
        "/// Currencies CLDR writes with a mark that names only them, sorted by code.\n\
         ///\n\
         /// {} of the {} codes in the fixture; the rest are shown as their code.\n",
        rows.len(),
        currencies.len()
    ));
    out.push_str("const TABLE: &[(&str, &str)] = &[\n");
    for (code, sign) in &rows {
        out.push_str(&format!("    ({code:?}, {sign:?}),\n"));
    }
    out.push_str("];\n");
    out.push_str(LOOKUP_AND_TESTS);

    fs::write("src/symbols.rs", out).expect("write src/symbols.rs");
    println!(
        "src/symbols.rs: {} of {} currencies have a sign ({} dropped as taken, {} as shared)",
        rows.len(),
        currencies.len(),
        dropped_taken.len(),
        dropped_shared.len()
    );
}
