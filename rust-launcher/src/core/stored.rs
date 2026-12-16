//! Existing preference formats, indexed in JVM UTF-16 code units. Callers
//! retain the original strings for package names, labels and user handles.
use crate::preferences::whitespace;
use std::ops::Range;

fn entries(raw: &[u16]) -> impl Iterator<Item = Range<usize>> {
    let mut offset = 0;
    raw.split(|&unit| unit == b',' as u16).map(move |part| {
        let span = offset..offset + part.len();
        offset = span.end + 1;
        span
    })
}

fn trim(raw: &[u16], mut span: Range<usize>) -> Range<usize> {
    while !span.is_empty() && whitespace(raw[span.start]) {
        span.start += 1;
    }
    while !span.is_empty() && whitespace(raw[span.end - 1]) {
        span.end -= 1;
    }
    span
}

/// Only ASCII digits parse here. calm::ascii_digits maps the others first
/// for stored counts and limits.
/// Accumulate negative values so the full signed range includes i32::MIN.
fn integer(text: &[u16]) -> Option<i32> {
    const MINUS: u16 = b'-' as u16;
    const PLUS: u16 = b'+' as u16;
    let (negative, digits) = match text {
        [MINUS, rest @ ..] => (true, rest),
        [PLUS, rest @ ..] => (false, rest),
        _ => (false, text),
    };
    if digits.is_empty() {
        return None;
    }
    let mut value = 0_i32;
    for &unit in digits {
        let digit = unit.checked_sub(b'0' as u16)?;
        if digit > 9 {
            return None;
        }
        value = value.checked_mul(10)?.checked_sub(i32::from(digit))?;
    }
    if negative {
        Some(value)
    } else {
        value.checked_neg()
    }
}

/// Keep every parseable ID in place. The widget host owns reconciliation.
pub(crate) fn widget_ids(raw: &[u16]) -> Vec<i32> {
    entries(raw)
        .filter_map(|entry| integer(&raw[trim(raw, entry)]))
        .collect()
}

/// Open counts keep spaces and split at the last '='. App limits trim
/// both sides of the first '=', so a second '=' invalidates the number.
pub(crate) fn numbers(raw: &[u16], limits: bool) -> Vec<i32> {
    let mut records = Vec::new();
    for span in entries(raw) {
        let mut entry = raw[span.clone()].iter();
        let equals = |&unit: &u16| unit == b'=' as u16;
        let split = if limits {
            entry.position(equals)
        } else {
            entry.rposition(equals)
        };
        let Some(split) = split else { continue };
        let mut key = span.start..span.start + split;
        let mut value = key.end + 1..span.end;
        if limits {
            key = trim(raw, key);
            value = trim(raw, value);
        }
        if !key.is_empty()
            && let Some(n) = integer(&raw[value])
        {
            records.extend([key.start as i32, key.end as i32, n]);
        }
    }
    records
}

/// Trim only the outer entry. Keep the first UTF-16 unit of a nonempty
/// letter field, allow empty app fields, reject any extra or missing colon.
pub(crate) fn letters(raw: &[u16]) -> Vec<i32> {
    let mut records = Vec::new();
    for entry in entries(raw) {
        let span = trim(raw, entry);
        let mut separators = span.clone().filter(|&i| raw[i] == b':' as u16);
        if let (Some(a), Some(b), Some(c), None) = (
            separators.next(),
            separators.next(),
            separators.next(),
            separators.next(),
        ) && a > span.start
        {
            records.extend([span.start, a, b, c, span.end].map(|i| i as i32));
        }
    }
    records
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn integer_matches_signed_kotlin_limits() {
        for (text, expected) in [
            ("-2147483648", i32::MIN),
            ("+2147483647", i32::MAX),
            ("-0", 0),
            ("00000000001", 1),
        ] {
            assert_eq!(integer(&utf16(text)), Some(expected));
        }
        for text in [
            "",
            "+",
            "-",
            "-2147483649",
            "2147483648",
            "++1",
            "1.0",
            " 1",
            "1 ",
            "1=2",
        ] {
            assert_eq!(integer(&utf16(text)), None);
        }
    }

    #[test]
    fn widget_ids_are_trimmed_without_filtering_negative_or_repeated_ids() {
        let raw = utf16("\u{a0}4 ,\u{1d}-2,0,,x,2147483648, +4,");
        assert_eq!(widget_ids(&raw), [4, -2, 0, 4]);
        assert!(widget_ids(&[]).is_empty());
    }

    #[test]
    fn counts_keep_last_separator_and_spaces_limits_keep_first_and_trim() {
        let raw = utf16("a=b=3, a=4 , x=+7,=5,  =8");
        assert_eq!(numbers(&raw, false), [0, 3, 3, 12, 14, 7, 21, 23, 8]);
        assert_eq!(numbers(&raw, true), [7, 8, 4, 13, 14, 7]);
    }

    #[test]
    fn repeated_packages_keep_order_and_invalid_numbers_are_skipped() {
        let raw = utf16("🦀=2,a=-1,🦀=4,b=,a=999999999999");
        for limits in [false, true] {
            assert_eq!(numbers(&raw, limits), [0, 2, 2, 5, 6, -1, 10, 12, 4]);
        }
    }

    #[test]
    fn mappings_accept_empty_fields_and_require_exactly_three_colons() {
        assert_eq!(
            letters(&utf16(" ab:🦀:x:u ,V:::")),
            [1, 3, 6, 8, 10, 12, 13, 14, 15, 16]
        );
        assert!(letters(&utf16(", ,:p:a:u,A:p:a,B:p:a:u:extra,C::,")).is_empty());
    }
}
