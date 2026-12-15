//! Text grammars used by the drawer. Return ranges into the original UTF-16
//! text wherever the spelling, embedded NULs or lone surrogates must survive.
use crate::{action, math, preferences::whitespace};

/// First try the numeric mode. Keep the fallback even when evaluation or
/// lookup can fail (e.g. " 1 / 0" is a web search). The last four fields
/// hold conversion token offsets. Fallback: 0 search, 1 web, 2 quick action.
pub(crate) fn plan(text: &str, unicode_spaces: bool, web: bool) -> [i32; 6] {
    use math::NumericQuery;
    let mut fields = [0; 6];
    fields[1] = if web && !text.is_empty() {
        1
    } else if action::candidate(text, unicode_spaces) {
        2
    } else {
        0
    };
    let mut mode = math::classify(text, unicode_spaces);
    if mode == NumericQuery::None
        && let Some(amount) = math::amount(text)
    {
        fields[2..].copy_from_slice(&amount.spans);
        mode = if amount.currency {
            NumericQuery::Currency
        } else {
            NumericQuery::Unit
        };
    }
    fields[0] = mode as i32;
    fields
}

pub(crate) fn auto_launch(
    text: &str,
    unicode_spaces: bool,
    enabled: bool,
    screen_reader: bool,
) -> bool {
    enabled
        && !screen_reader
        && math::classify(text, unicode_spaces) == math::NumericQuery::None
        && math::amount(text).is_none()
}

fn starts_at(text: &[u16], start: usize, ascii: &[u8]) -> bool {
    text.get(start..start + ascii.len())
        .is_some_and(|s| s.iter().zip(ascii).all(|(&c, &b)| c == u16::from(b)))
}

fn quote(unit: u16) -> bool {
    unit == b'\'' as u16 || unit == b'"' as u16
}

fn space(unit: u16, unicode: bool) -> bool {
    matches!(unit, 9..=13 | 32)
        || (unicode && char::from_u32(unit.into()).is_some_and(char::is_whitespace))
}

/// The runtime classifies non-ASCII decimal digits. A matching code point is
/// folded to zero in its own UTF-16 width, leaving XML rate literals ASCII-only.
fn date_end(text: &[u16], mut pos: usize, unicode_digits: bool) -> Option<usize> {
    for count in [4, 2, 2] {
        if count == 2 {
            if *text.get(pos)? != b'-' as u16 {
                return None;
            }
            pos += 1;
        }
        for _ in 0..count {
            pos += match *text.get(pos)? {
                48..=57 => 1,
                0x660 if unicode_digits => 1,
                0xd835 if unicode_digits && text.get(pos + 1) == Some(&0xdfce) => 2,
                _ => return None,
            };
        }
    }
    Some(pos)
}

fn xml_rate(text: &[u16], start: usize, unicode_spaces: bool) -> Option<[i32; 4]> {
    if !starts_at(text, start, b"currency=") || !quote(*text.get(start + 9)?) {
        return None;
    }
    let code = start + 10;
    if !text
        .get(code..code + 3)?
        .iter()
        .all(|c| (65..=90).contains(c))
        || !quote(*text.get(code + 3)?)
    {
        return None;
    }
    let mut pos = code + 4;
    while space(*text.get(pos)?, unicode_spaces) {
        pos += 1;
    }
    if pos == code + 4 || !starts_at(text, pos, b"rate=") || !quote(*text.get(pos + 5)?) {
        return None;
    }
    let value = pos + 6;
    pos = value;
    while matches!(*text.get(pos)?, 46 | 48..=57) {
        pos += 1;
    }
    if pos == value || !quote(*text.get(pos)?) {
        return None;
    }
    Some([code as i32, (code + 3) as i32, value as i32, pos as i32])
}

/// The date span is followed by code/value spans in encounter order. The
/// platform still parses Double literals (including exponents in old caches)
/// and materializes its insertion-ordered map, so the last valid rate wins.
pub(crate) fn rates(
    text: &[u16],
    xml: bool,
    unicode_digits: bool,
    unicode_spaces: bool,
) -> Vec<i32> {
    if !xml {
        let Some(end) = date_end(text, 0, unicode_digits) else {
            return Vec::new();
        };
        if text.get(end) != Some(&(b'|' as u16)) {
            return Vec::new();
        }
        let mut result = vec![0, end as i32];
        let mut start = end + 1;
        for entry in text[start..].split(|&c| c == b';' as u16) {
            if entry.iter().position(|&c| c == b'=' as u16) == Some(3) {
                result.extend([
                    start as i32,
                    (start + 3) as i32,
                    (start + 4) as i32,
                    (start + entry.len()) as i32,
                ]);
            }
            start += entry.len() + 1;
        }
        return result;
    }
    let mut result = vec![-1, -1];
    let mut i = 0;
    while i < text.len() {
        if text[i] == b't' as u16
            && result[0] < 0
            && starts_at(text, i, b"time=")
            && text.get(i + 5).copied().is_some_and(quote)
            && let Some(end) = date_end(text, i + 6, unicode_digits)
            && text.get(end).copied().is_some_and(quote)
        {
            result[0] = (i + 6) as i32;
            result[1] = end as i32;
            i = end;
        } else if text[i] == b'c' as u16
            && let Some(rate) = xml_rate(text, i, unicode_spaces)
        {
            i = rate[3] as usize;
            result.extend(rate);
        }
        i += 1;
    }
    if result[0] < 0 { Vec::new() } else { result }
}

/// Kotlin lineSequence accepts LF, CR and CRLF, including a final empty row.
pub(crate) fn history(text: &[u16]) -> Vec<i32> {
    let mut result = Vec::new();
    let mut start = 0;
    for line in text.split(|&c| matches!(c, 10 | 13)) {
        if matches!(line, [97 | 113, 58, _, ..]) {
            result.extend([start as i32, (start + line.len()) as i32]);
        }
        start += line.len() + 1;
    }
    result
}

/// Boundaries delimit the new entry followed by the old entries. Nothing
/// inside a value is a delimiter, even if a caller supplied a multiline key.
/// Return the cleaned entry length and indices of the old rows to retain.
pub(crate) fn history_push(rows: &[u16], ends: &[i32], limit: i32) -> Vec<i32> {
    let Some((&end, others)) = ends.split_first() else {
        return Vec::new();
    };
    let mut start = end as usize;
    let Some(new) = rows.get(..start) else {
        return Vec::new();
    };
    let Some((&kind, text)) = new.split_first() else {
        return Vec::new();
    };
    let query = kind == b'q' as u16;
    let Some(last) = text.iter().rposition(|&c| !whitespace(c)) else {
        return Vec::new();
    };
    let text = if query { &text[..=last] } else { text };
    let mut result = vec![text.len() as i32];
    for (i, &end) in others.iter().enumerate() {
        if result.len() >= limit.max(0) as usize {
            break;
        }
        let Some(row) = rows.get(start..end as usize) else {
            return Vec::new();
        };
        let duplicate = row.first() == Some(&kind)
            && row.len() == text.len() + 1
            && row[1..]
                .iter()
                .copied()
                .eq(text.iter().map(|&c| if query && c == 10 { 32 } else { c }));
        if !duplicate {
            result.push(i as i32);
        }
        start = end as usize;
    }
    result
}

/// 0 reject, 1 use the supplied scheme, 2 prepend https. URI itself is still
/// the platform authority for host validation, IDNs, escapes and IPv6.
pub(crate) fn web_scheme(text: &str, new_input: bool, digit_after_colon: bool) -> i32 {
    if text.is_empty() {
        return 0;
    }
    let Some((scheme, tail)) = text.split_once(':') else {
        return 2;
    };
    if !scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        || !scheme
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'.' | b'-'))
    {
        return 2;
    }
    let http = scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https");
    if new_input && !http && !tail.is_empty() {
        let after = tail.trim_start_matches(|c: char| c.is_ascii_digit());
        if !(scheme.eq_ignore_ascii_case("localhost") || scheme.contains('.'))
            || after.len() == tail.len()
            || !(after.is_empty() || after.starts_with(['/', '?', '#']))
        {
            return 0;
        }
    }
    if digit_after_colon {
        2
    } else if http {
        1
    } else {
        0
    }
}

/// 0 use the system chooser, 1 gate the default app, 2 find the first allowed
/// candidate. Kotlin calls the permission predicate only for the chosen path.
pub(crate) fn web_target(handler: &str, focus: bool) -> i32 {
    if !handler.is_empty() && handler != "android" {
        1
    } else if focus {
        2
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use math::NumericQuery::*;

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn modes_keep_fallbacks_and_signed_currencies_are_only_units() {
        for (text, web, mode, fallback) in [
            ("", true, None, 0),
            ("1p", false, None, 0),
            ("+372", false, Partial, 0),
            ("+372 55", true, Dial, 1),
            ("2 + 3", false, Expression, 0),
            ("1/0", true, Expression, 1),
            ("1,500 in to cm", false, Unit, 0),
            ("10 cm in", false, Unit, 0),
            ("-2 usd eur", false, Unit, 0),
            ("10 eur in UsD", true, Currency, 1),
            ("10 eur in unknown", true, Unit, 1),
            ("TIMER 1h", false, None, 2),
            ("timer 1h", true, None, 1),
            ("SÜNDMUS reedel", false, None, 2),
        ] {
            let fields = plan(text, false, web);
            assert_eq!(fields[..2], [mode as i32, fallback], "{text}");
            assert_eq!(
                auto_launch(text, false, true, false),
                mode == None,
                "{text}"
            );
            assert!(!auto_launch(text, false, true, true));
            assert!(!auto_launch(text, false, false, false));
        }
    }

    #[test]
    fn amount_boundaries_and_whitespace() {
        assert_eq!(plan("1,500\tKm  To  mi", false, false)[2..], [5, 6, 8, 14]);
        assert_eq!(plan("5K c", false, false)[2..], [1, 1, 2, 3]);
        assert_eq!(plan("10uſd EUR", false, false)[0], Currency as i32);
        for text in [
            "1 km",
            "1. km m",
            "1 km 1",
            "1km a b",
            "1 km to m x",
            ".5 km m",
            "1 2km m",
        ] {
            assert_eq!(plan(text, false, false)[0], None as i32, "{text}");
        }
        assert_eq!(plan("timer\u{a0}1m", true, false)[1], 2);
        assert_eq!(plan("timer\u{a0}1m", false, false)[1], 0);
        assert_eq!(action::duration_text(-1), "");
        assert_eq!(action::duration_text(3605), "1 h 5 s");
    }

    #[test]
    fn xml_ranges_handle_partial_attributes_quotes_and_supplementary_characters() {
        let xml = utf16(
            "🦀 time='bad' currency='USD'\trate=\"2.5' time=\"2026-03-01' currency='GBP' rate='1.0' currency='X",
        );
        let fields = rates(&xml, true, false, false);
        let tokens: Vec<_> = fields
            .chunks_exact(2)
            .map(|pair| String::from_utf16(&xml[pair[0] as usize..pair[1] as usize]).unwrap())
            .collect();
        assert_eq!(tokens, ["2026-03-01", "USD", "2.5", "GBP", "1.0"]);
        for i in 0..xml.len() {
            rates(&xml[..i], true, true, true);
        }
        let unicode = utf16("time='𝟎٠00-00-00'currency='USD'\u{a0}rate='3'");
        assert!(rates(&unicode, true, false, true).is_empty());
        assert_eq!(rates(&unicode, true, true, false).len(), 2);
        assert_eq!(rates(&unicode, true, true, true).len(), 6);
        assert_eq!(
            rates(&utf16("2026-01-02|x🦀=1.5;skip;USD=2"), false, false, false),
            [0, 10, 11, 14, 15, 18, 24, 27, 28, 29]
        );
    }

    #[test]
    fn history_keeps_kinds_and_original_indices_without_splitting_payloads() {
        assert_eq!(history(&utf16("a:x\r\nq:ä🦀\nq:\rx:a")), [0, 3, 5, 10]);
        let rows = utf16("qa\nb \nqa baa bqa bqX");
        // New "a b" matches old query rows only. A matching app key remains.
        assert_eq!(history_push(&rows, &[6, 10, 14, 18, 20], 3), [3, 1, 3]);
        assert_eq!(history_push(&rows, &[6, 10, 14, 18, 20], 1), [3]);
        assert!(history_push(&utf16("q\t\n\u{a0}"), &[4], 3).is_empty());
        assert!(history_push(&rows, &[3, -1], 5).is_empty());
    }

    #[test]
    fn new_urls_distinguish_schemes_from_host_ports() {
        assert_eq!(web_scheme("sms:1234", true, true), 0);
        assert_eq!(web_scheme("printer:80", false, true), 2);
        assert_eq!(web_scheme("LOCALHOST:443?x", true, true), 2);
        assert_eq!(web_scheme("x.test:80X", true, true), 0);
        assert_eq!(web_scheme("https://a.test", true, false), 1);
        assert_eq!(web_scheme("javascript:alert(1)", false, false), 0);
        assert_eq!(web_target("browser", true), 1);
        assert_eq!(web_target("android", false), 0);
        assert_eq!(web_target("", true), 2);
    }
}
