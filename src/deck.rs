//! Deck list parsing. Accepts the common export formats:
//!
//! ```text
//! 4 Lightning Bolt
//! 4x Counterspell
//! 1 Sol Ring (C21) 263
//! 1 Brazen Borrower // Petty Theft (ELD) 39 *F*
//! SB: 2 Pyroblast
//! ```
//!
//! Section headers (Deck, Sideboard, Commander…), blank lines and comments are skipped.

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct DeckLine {
    pub count: u32,
    pub name: String,
    pub set: Option<String>,
    pub number: Option<String>,
    /// Scryfall's id for an exact printing, when a site gave one.
    pub id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ParsedDeck {
    pub cards: Vec<DeckLine>,
    /// Lines that didn't look like cards, with their line numbers (from 1).
    pub skipped: Vec<(usize, String)>,
}

impl ParsedDeck {
    pub fn total(&self) -> u32 {
        self.cards.iter().map(|c| c.count).sum()
    }
}

const SECTION_HEADERS: [&str; 9] = ["deck", "main", "mainboard", "sideboard", "commander", "companion", "maybeboard", "about", "tokens"];
/// The most copies one line may ask for; more is almost certainly a typo.
pub const MAX_COPIES: u32 = 100;

/// Parse one line, or None if it isn't a card.
pub fn parse_line(line: &str) -> Option<DeckLine> {
    let mut s = line.trim();
    if s.is_empty() || s.starts_with("//") || s.starts_with('#') {
        return None;
    }
    if let Some(rest) = s.strip_prefix("SB:").or_else(|| s.strip_prefix("sb:")) {
        s = rest.trim_start();
    }
    let lower = s.trim_end_matches(':').to_ascii_lowercase();
    if SECTION_HEADERS.contains(&lower.as_str()) || lower.starts_with("name ") {
        return None;
    }
    // Leading count: "4", "4x", "4 x".
    let digits = s.chars().take_while(char::is_ascii_digit).count();
    let (count, rest) = if digits > 0 {
        let (n, rest) = s.split_at(digits);
        let rest = rest.trim_start();
        let rest = rest.strip_prefix(['x', 'X']).filter(|r| r.starts_with(' ')).unwrap_or(rest);
        (n.parse::<u32>().ok()?, rest.trim())
    } else {
        (1, s)
    };
    if count == 0 || count > MAX_COPIES {
        return None;
    }
    // Deckstats puts the printing first: "1 [2XM#310] Ash Barrens".
    let (rest, printing) = match rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
        Some((code, name)) if code.contains('#') && !name.trim().is_empty() => {
            let (set, number) = code.split_once('#').unwrap_or((code, ""));
            let set = set.trim().to_ascii_lowercase();
            let number = number.trim().to_owned();
            (name.trim(), Some(((!set.is_empty()).then_some(set), (!number.is_empty()).then_some(number))))
        }
        _ => (rest, None),
    };
    // Trailing markers: foil/etched tags like *F* or *E*, and Arena-style [tags].
    let mut rest = rest.to_owned();
    loop {
        let t = rest.trim_end();
        let stripped = if t.ends_with('*') {
            t.get(..t.len() - 1).and_then(|u| u.rfind('*').map(|i| u.get(..i).unwrap_or("")))
        } else if t.ends_with(']') {
            t.rfind('[').map(|i| t.get(..i).unwrap_or(""))
        } else {
            None
        };
        match stripped {
            Some(s) if !s.trim().is_empty() => rest = s.trim_end().to_owned(),
            _ => break,
        }
    }
    // "(SET) 123" or "(SET)".
    let (mut name, mut set, mut number) = (rest.trim().to_owned(), None, None);
    if let Some(open) = name.rfind(" (")
        && let Some(close_rel) = name.get(open..).and_then(|t| t.find(')'))
    {
        let close = open + close_rel;
        let code = name.get(open + 2..close).unwrap_or("").trim().to_owned();
        let after = name.get(close + 1..).unwrap_or("").trim().to_owned();
        let looks_like_set = !code.is_empty() && code.len() <= 6 && code.chars().all(|c| c.is_ascii_alphanumeric());
        let after_ok = after.is_empty() || (after.split_whitespace().count() == 1 && after.chars().any(|c| c.is_ascii_digit()));
        if looks_like_set && after_ok {
            set = Some(code.to_ascii_lowercase());
            number = (!after.is_empty()).then_some(after);
            name = name.get(..open).unwrap_or("").trim().to_owned();
        }
    }
    if name.is_empty() || !name.chars().any(char::is_alphabetic) {
        return None;
    }
    if let Some((s, n)) = printing
        && set.is_none()
    {
        (set, number) = (s, n);
    }
    Some(DeckLine { count, name, set, number, id: None })
}

pub fn parse(text: &str) -> ParsedDeck {
    let mut deck = ParsedDeck::default();
    for (i, line) in text.lines().enumerate() {
        let t = line.trim();
        if t.is_empty() || t.starts_with("//") || t.starts_with('#') {
            continue;
        }
        match parse_line(t) {
            Some(card) => deck.cards.push(card),
            None => {
                let lower = t.trim_end_matches(':').to_ascii_lowercase();
                if !SECTION_HEADERS.contains(&lower.as_str()) {
                    deck.skipped.push((i + 1, t.to_owned()));
                }
            }
        }
    }
    deck
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(count: u32, name: &str, set: Option<&str>, number: Option<&str>) -> DeckLine {
        DeckLine { count, name: name.into(), set: set.map(Into::into), number: number.map(Into::into), id: None }
    }

    #[test]
    fn common_formats() {
        assert_eq!(parse_line("4 Lightning Bolt"), Some(line(4, "Lightning Bolt", None, None)));
        assert_eq!(parse_line("4x Counterspell"), Some(line(4, "Counterspell", None, None)));
        assert_eq!(parse_line("2 x Opt"), Some(line(2, "Opt", None, None)));
        assert_eq!(parse_line("Sol Ring"), Some(line(1, "Sol Ring", None, None)));
        assert_eq!(parse_line("1 Sol Ring (C21) 263"), Some(line(1, "Sol Ring", Some("c21"), Some("263"))));
        assert_eq!(parse_line("1 Island (UNF) 240 *F*"), Some(line(1, "Island", Some("unf"), Some("240"))));
        assert_eq!(parse_line("1 Brazen Borrower // Petty Theft (ELD) 39"), Some(line(1, "Brazen Borrower // Petty Theft", Some("eld"), Some("39"))));
        assert_eq!(parse_line("SB: 2 Pyroblast"), Some(line(2, "Pyroblast", None, None)));
        assert_eq!(parse_line("1 Plains (PLST) M19-261"), Some(line(1, "Plains", Some("plst"), Some("M19-261"))));
        assert_eq!(parse_line("3 Thraben Inspector [Cheap]"), Some(line(3, "Thraben Inspector", None, None)));
        assert_eq!(parse_line("1 [2XM#310] Ash Barrens"), Some(line(1, "Ash Barrens", Some("2xm"), Some("310"))));
        assert_eq!(parse_line("1 [SLD#1494★] Sol Ring"), Some(line(1, "Sol Ring", Some("sld"), Some("1494★"))));
        assert_eq!(parse_line("1 [#12] Odd"), Some(line(1, "Odd", None, Some("12"))));
    }

    #[test]
    fn names_with_brackets_survive() {
        assert_eq!(parse_line("1 Kongming, \"Sleeping Dragon\""), Some(line(1, "Kongming, \"Sleeping Dragon\"", None, None)));
        assert_eq!(parse_line("1 Who // What // When // Where // Why"), Some(line(1, "Who // What // When // Where // Why", None, None)));
    }

    #[test]
    fn headers_comments_and_junk_are_skipped() {
        let d = parse("Deck\n4 Opt\n\n// burn\nSideboard:\n2 Shock\n0 Nothing\n???\n");
        assert_eq!(d.cards.len(), 2);
        assert_eq!(d.total(), 6);
        assert_eq!(d.skipped, vec![(7, "0 Nothing".to_owned()), (8, "???".to_owned())]);
    }
}
