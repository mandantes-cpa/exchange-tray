// Generated from the CLDR fixture by `cargo run --example gen_symbols`.
// Do not edit by hand: change the fixture or the generator and run it again.
//
// Source: CLDR en currency data
//   https://raw.githubusercontent.com/unicode-org/cldr-json/main/cldr-json/cldr-numbers-full/main/en/currencies.json
// Upstream sha256: 50c29c39b6d54444e2e0e72245c22e75ff567d85060da9a531e3590aa4064f66
// Narrow marks left out because another currency already owns them: ARS, BBD, BMD, BND, BSD, BZD, CLP, COP, CUC, CUP, DOP, FJD, FKP, GIP, GYD, JMD, KPW, KYD, LRD, NAD, SBD, SGD, SHP, SRD, SSP, SYP, TTD, UYU
// Narrow marks shared by several currencies: ARS, BBD, BMD, BND, BOB, BSD, BZD, CLP, COP, CUC, CUP, DKK, DOP, FJD, FKP, GIP, GYD, ISK, JMD, KYD, LKR, LRD, MUR, NAD, NOK, NPR, PKR, SBD, SEK, SGD, SHP, SRD, SSP, SYP, TTD, UYU, VEF

/// Currencies CLDR writes with a mark that names only them, sorted by code.
///
/// 69 of the 306 codes in the fixture; the rest are shown as their code.
const TABLE: &[(&str, &str)] = &[
    ("AFN", "؋"),
    ("AMD", "֏"),
    ("AOA", "Kz"),
    ("AUD", "A$"),
    ("AZN", "₼"),
    ("BAM", "KM"),
    ("BDT", "৳"),
    ("BRL", "R$"),
    ("BWP", "P"),
    ("CAD", "CA$"),
    ("CHF", "Fr."),
    ("CNY", "CN¥"),
    ("CRC", "₡"),
    ("CZK", "Kč"),
    ("EGP", "E£"),
    ("ESP", "₧"),
    ("EUR", "€"),
    ("GBP", "£"),
    ("GEL", "₾"),
    ("GHS", "GH₵"),
    ("GNF", "FG"),
    ("GTQ", "Q"),
    ("HKD", "HK$"),
    ("HNL", "L"),
    ("HRK", "kn"),
    ("HUF", "Ft"),
    ("IDR", "Rp"),
    ("ILS", "₪"),
    ("INR", "₹"),
    ("JPY", "¥"),
    ("KGS", "⃀"),
    ("KHR", "៛"),
    ("KMF", "CF"),
    ("KRW", "₩"),
    ("KZT", "₸"),
    ("LAK", "₭"),
    ("LBP", "L£"),
    ("LTL", "Lt"),
    ("LVL", "Ls"),
    ("MGA", "Ar"),
    ("MMK", "K"),
    ("MNT", "₮"),
    ("MXN", "MX$"),
    ("MYR", "RM"),
    ("NGN", "₦"),
    ("NIO", "C$"),
    ("NZD", "NZ$"),
    ("PHP", "₱"),
    ("PLN", "zł"),
    ("PYG", "₲"),
    ("RON", "lei"),
    ("RUB", "₽"),
    ("RWF", "RF"),
    ("STN", "Db"),
    ("THB", "฿"),
    ("TOP", "T$"),
    ("TRY", "₺"),
    ("TWD", "NT$"),
    ("UAH", "₴"),
    ("USD", "$"),
    ("VND", "₫"),
    ("XAF", "FCFA"),
    ("XCD", "EC$"),
    ("XCG", "Cg."),
    ("XOF", "F\u{202f}CFA"),
    ("XPF", "CFPF"),
    ("XXX", "¤"),
    ("ZAR", "R"),
    ("ZMW", "ZK"),
];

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
