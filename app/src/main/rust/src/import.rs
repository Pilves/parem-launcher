//! Bound nesting before Android's recursive JSON parser sees an export.
//! This is a structural check only. Android still parses the values.

const MAX_DEPTH: usize = 16;

// Stable results consumed by SettingsImport.requireSafeJsonDepth.
const OK: i32 = 0;
const UNEXPECTED_QUOTE: i32 = 1;
const TOO_DEEP: i32 = 2;
const INVALID_NESTING: i32 = 3;
const INVALID_CHARACTER: i32 = 4;
const INCOMPLETE: i32 = 5;

/// The caller checks UTF-8 before dispatching. Only ASCII bytes affect
/// nesting, so strings can be skipped without decoding individual characters.
pub(crate) fn scan(text: &[u8]) -> i32 {
    let mut closing = [0; MAX_DEPTH];
    let mut depth = 0;
    let mut previous = 0;
    let bytes = text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(text);
    let mut i = 0;
    while i < bytes.len() {
        let ch = bytes[i];
        i += 1;
        match ch {
            b' ' | b'\t' | b'\r' | b'\n' => continue,
            b'"' => {
                if !matches!(previous, 0 | b'{' | b'[' | b':' | b',') {
                    return UNEXPECTED_QUOTE;
                }
                loop {
                    let Some(&next) = bytes.get(i) else {
                        return INCOMPLETE;
                    };
                    i += 1;
                    match next {
                        b'"' => break,
                        b'\\' => i += 1,
                        _ => {}
                    }
                }
            }
            b'{' | b'[' => {
                if depth == MAX_DEPTH {
                    return TOO_DEEP;
                }
                closing[depth] = if ch == b'{' { b'}' } else { b']' };
                depth += 1;
            }
            b'}' | b']' => {
                if depth == 0 || closing[depth - 1] != ch {
                    return INVALID_NESTING;
                }
                depth -= 1;
            }
            // Comments, single quotes and bare strings can hide quotes from
            // this scan that Android's lenient parser would interpret differently.
            b':' | b',' | b'-' | b'+' | b'.' | b'0'..=b'9' => {}
            b'e' | b'E' | b't' | b'r' | b'u' | b'f' | b'a' | b'l' | b's' | b'n' => {}
            _ => return INVALID_CHARACTER,
        }
        previous = ch;
    }
    if depth == 0 { OK } else { INCOMPLETE }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_mixed_nesting_before_checking_for_truncation() {
        let deepest = format!("{}{}", "[{".repeat(8), "}]".repeat(8));
        assert_eq!(scan(deepest.as_bytes()), OK);
        assert_eq!(scan(&[b'['; 17]), TOO_DEEP);
        assert_eq!(scan(b"[{]}"), INVALID_NESTING);
        assert_eq!(scan(b"}"), INVALID_NESTING);
        assert_eq!(scan(b"["), INCOMPLETE);
    }

    #[test]
    fn escaped_quotes_and_unicode_inside_strings_are_opaque() {
        assert_eq!(scan(r#"{"x":"\" [{ \\ ] } 🗂","y":["a"]}"#.as_bytes()), OK);
        assert_eq!(scan(b"\"\0\\\xf0\x9f\x97\x82\""), OK);
        assert_eq!(scan(b"\"\\\""), INCOMPLETE);
        assert_eq!(scan(b"\"\\"), INCOMPLETE);
        assert_eq!(scan(b"\"x\" \t \"y\""), UNEXPECTED_QUOTE);
        assert_eq!(scan(b"true\""), UNEXPECTED_QUOTE);
    }

    #[test]
    fn accepts_one_leading_bom_and_only_the_existing_token_alphabet() {
        assert_eq!(
            scan("\u{feff} \n\t\r [true,false,null,-1.23e+5]".as_bytes()),
            OK
        );
        for text in [
            "\u{feff}\u{feff}{}",
            " \u{feff}{}",
            "/*\"*/",
            "'x'",
            "#",
            "é",
            "\0",
        ] {
            assert_eq!(scan(text.as_bytes()), INVALID_CHARACTER);
        }
        // Complete JSON validity is decided later by JSONObject.
        assert_eq!(scan(b":,-+.0123456789eEtrufalsn"), OK);
        assert_eq!(scan(b""), OK);
    }
}
