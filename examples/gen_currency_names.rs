//! Regenerate `src/currencies.rs` from the vendored CLDR extract.
//!
//! ```text
//! cargo run --example gen_currency_names
//! ```
//!
//! The fixture in `tests/fixtures/cldr-currency-names-en.json` holds, for every
//! currency CLDR names in English, the name and the places that use it, with the
//! source URLs and SHA-256 digests it was cut from. The generator only decides
//! how the table is laid out; the judgement about which country is a currency's
//! main issuer is in the fixture's order.

use std::fs;

const LOOKUP_AND_TESTS: &str = r#"
/// One currency: its English name and the places that use it, main issuer first.
pub struct Currency {
    pub code: &'static str,
    pub name: &'static str,
    pub countries: &'static [&'static str],
}

/// Every currency CLDR names in English, sorted by code.
const TABLE: &[Currency] = &[
"#;

fn main() {
    let fixture = fs::read_to_string("tests/fixtures/cldr-currency-names-en.json")
        .expect("read the fixture");
    let json: serde_json::Value = serde_json::from_str(&fixture).expect("the fixture is JSON");
    let currencies = json["currencies"].as_object().expect("currencies");
    let locale = json["locale"].as_str().unwrap_or("?");
    let source = &json["source"];
    let digest = |key: &str| {
        source[key]["sha256"]
            .as_str()
            .unwrap_or("?")
            .to_string()
    };
    let url = |key: &str| source[key]["url"].as_str().unwrap_or("?").to_string();

    let mut codes: Vec<&String> = currencies.keys().collect();
    codes.sort();

    let mut out = String::new();
    out.push_str("// Generated from the CLDR fixture by `cargo run --example gen_currency_names`.\n");
    out.push_str("// Do not edit by hand: change the fixture or the generator and run it again.\n");
    out.push_str("//\n");
    out.push_str(&format!("// Source: CLDR {locale} currency names, currency data and territory names\n"));
    out.push_str(&format!("//   {}\n//   sha256 {}\n", url("currencies"), digest("currencies")));
    out.push_str(&format!("//   {}\n//   sha256 {}\n", url("currencyData"), digest("currencyData")));
    out.push_str(&format!("//   {}\n//   sha256 {}\n", url("territories"), digest("territories")));
    out.push_str("// Countries are ordered with the currency's main issuer first.\n");
    out.push_str(LOOKUP_AND_TESTS);

    for code in &codes {
        let entry = &currencies[*code];
        let name = entry["name"].as_str().unwrap_or("");
        let countries: Vec<String> = entry["countries"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|item| item.as_str().map(|text| text.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        out.push_str(&format!(
            "    Currency {{ code: {code:?}, name: {name:?}, countries: &{:?} }},\n",
            countries
        ));
    }

    out.push_str("];\n");
    out.push_str(
        r#"
/// The currency that matches `code`, or None when the code is unknown. Case and
/// surrounding spaces do not matter.
fn find(code: &str) -> Option<&'static Currency> {
    let trimmed = code.trim();
    if trimmed.is_empty() || trimmed.len() > 8 || !trimmed.is_ascii() {
        return None;
    }
    let mut key = [0u8; 8];
    for (slot, byte) in key.iter_mut().zip(trimmed.as_bytes()) {
        *slot = byte.to_ascii_uppercase();
    }
    let key = std::str::from_utf8(&key[..trimmed.len()]).ok()?;
    TABLE
        .binary_search_by(|entry| entry.code.cmp(key))
        .ok()
        .map(|index| &TABLE[index])
}

/// The English name of `code`, or "" when CLDR has none.
pub fn name(code: &str) -> &'static str {
    find(code).map(|entry| entry.name).unwrap_or("")
}

/// The places that use `code`, the main issuer first, or nothing when the
/// currency belongs to no one place (a fund, a metal, a test code).
pub fn countries(code: &str) -> &'static [&'static str] {
    find(code).map(|entry| entry.countries).unwrap_or(&[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_matches_the_cldr_fixture() {
        let json: serde_json::Value = serde_json::from_str(include_str!(
            "../tests/fixtures/cldr-currency-names-en.json"
        ))
        .expect("the vendored CLDR extract parses");
        let currencies = json["currencies"].as_object().expect("currencies");
        assert_eq!(TABLE.len(), currencies.len(), "the table and the fixture disagree");
        for (code, entry) in currencies {
            let found = find(code).unwrap_or_else(|| {
                panic!("{code} is not in the table - run `cargo run --example gen_currency_names`")
            });
            assert_eq!(
                found.name,
                entry["name"].as_str().unwrap_or(""),
                "{code} name is out of step with the fixture - run `cargo run --example gen_currency_names`"
            );
            let want: Vec<&str> = entry["countries"]
                .as_array()
                .map(|list| list.iter().filter_map(|value| value.as_str()).collect())
                .unwrap_or_default();
            assert_eq!(
                found.countries, want.as_slice(),
                "{code} countries are out of step with the fixture - run `cargo run --example gen_currency_names`"
            );
        }
    }

    #[test]
    fn table_is_sorted_and_well_formed() {
        assert!(TABLE.windows(2).all(|pair| pair[0].code < pair[1].code));
        for entry in TABLE {
            assert_eq!(entry.code.len(), 3, "{} is not an ISO code", entry.code);
            assert!(
                entry.code.bytes().all(|byte| byte.is_ascii_uppercase()),
                "{} is not upper case",
                entry.code
            );
            assert!(!entry.name.is_empty(), "{} has no name", entry.code);
            assert!(
                entry.countries.iter().all(|country| !country.is_empty()),
                "{} has an empty country",
                entry.code
            );
        }
    }

    #[test]
    fn lookup_ignores_case_and_space() {
        assert_eq!(name(" php "), "Philippine Peso");
        assert_eq!(countries("usd").first(), Some(&"United States"));
        assert_eq!(countries("EUR").first(), Some(&"European Union"));
        assert_eq!(name(""), "");
        assert_eq!(name("ZZZ"), "");
        assert!(countries("ZZZ").is_empty());
        assert!(countries("XDR").is_empty());
    }
}
"#,
    );

    fs::write("src/currencies.rs", out).expect("write src/currencies.rs");
    println!("src/currencies.rs: {} currencies", codes.len());
}
