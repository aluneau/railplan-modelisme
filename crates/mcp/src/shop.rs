//! Search links for buying the parts list. Only plain search URLs whose pattern
//! is stable (search engines, marketplaces, price comparators): the agent opens
//! them and compares offers itself.

/// Countries with dedicated links, for error messages.
pub const COUNTRIES: &[&str] = &["FR", "BE", "CH", "DE", "AT", "IT", "ES", "NL", "GB"];

/// Instructions handed to the AI agent doing the shopping.
pub const AGENT_INSTRUCTIONS: &str = "\
Shopping guidelines for the AI agent: \
1) Search every article by its manufacturer and article number (the number is what matters; descriptions vary). \
2) Compare the TOTAL price of the whole basket including shipping, not unit prices; \
prefer a single shop that has every article in stock, or the fewest shops possible. \
3) Check that the offer is the exact article (same number, new unless the human accepts second-hand), \
and note delivery times. \
4) Fill the basket(s), then STOP: never enter payment details, never confirm an order or a payment. \
Hand over to the human with the basket link(s), the per-shop totals and what is missing.";

/// Percent-encode a query string component.
pub fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Search links for one query (e.g. `"Trix 62188"`) in a country, as (site, url).
/// Returns `None` for an unsupported country code.
pub fn links(query: &str, country: &str) -> Option<Vec<(&'static str, String)>> {
    let q = encode(query);
    let (google, amazon, ebay) = match country {
        "FR" => ("google.fr", "amazon.fr", "ebay.fr"),
        "BE" => ("google.be", "amazon.com.be", "ebay.fr"),
        "CH" => ("google.ch", "amazon.de", "ebay.ch"),
        "DE" => ("google.de", "amazon.de", "ebay.de"),
        "AT" => ("google.at", "amazon.de", "ebay.at"),
        "IT" => ("google.it", "amazon.it", "ebay.it"),
        "ES" => ("google.es", "amazon.es", "ebay.es"),
        "NL" => ("google.nl", "amazon.nl", "ebay.nl"),
        "GB" => ("google.co.uk", "amazon.co.uk", "ebay.co.uk"),
        _ => return None,
    };
    let mut v = vec![
        ("Google Shopping", format!("https://www.{google}/search?tbm=shop&q={q}")),
        ("Google", format!("https://www.{google}/search?q={q}")),
        ("DuckDuckGo", format!("https://duckduckgo.com/?q={q}")),
        ("Amazon", format!("https://www.{amazon}/s?k={q}")),
        ("eBay", format!("https://www.{ebay}/sch/i.html?_nkw={q}")),
    ];
    match country {
        "FR" | "BE" => {
            v.push(("idealo", format!("https://www.idealo.fr/prechcat.html?q={q}")));
            v.push(("leboncoin (occasion)", format!("https://www.leboncoin.fr/recherche?text={q}")));
        }
        "DE" => {
            v.push(("idealo", format!("https://www.idealo.de/preisvergleich/MainSearchProductCategory.html?q={q}")))
        }
        "AT" => {
            v.push(("idealo", format!("https://www.idealo.at/preisvergleich/MainSearchProductCategory.html?q={q}")))
        }
        _ => {}
    }
    Some(v)
}

/// Brand to search with: the first word of the track system ("Trix C-Track" → "Trix").
pub fn brand(system: &str) -> &str {
    system.split_whitespace().next().unwrap_or(system)
}
