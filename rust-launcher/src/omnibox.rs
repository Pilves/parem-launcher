//! The launch drawer resolves one action at a time. Typed values and explicit
//! web searches take priority over contacts, settings and ordinary app matches.
mod quick;
mod rates;

use crate::{Obj, Page, Result, Ui, action, math, query};
use jni::objects::JValue;
use math::NumericQuery;
use quick::Quick;
pub(crate) use rates::Rates;
use std::borrow::Cow;

#[derive(Clone, Debug, Default)]
pub(crate) enum Mode {
    #[default]
    Apps,
    Copy(String),
    Dial(String),
    Contact(String),
    Web,
    Duck,
    Search,
    PendingRates,
    Quick(Quick),
    Setting(&'static str),
    Hidden,
}

/// Android's localized hints use %1$s, %2$d, etc. Substitution must not
/// interpret a label or pasted query containing another placeholder.
pub(crate) fn format_hint(template: &str, values: &[&str]) -> String {
    let mut result =
        String::with_capacity(template.len() + values.iter().map(|v| v.len()).sum::<usize>());
    let mut at = template;
    let mut seq = 0;
    while let Some((head, tail)) = at.split_once('%') {
        result.push_str(head);
        let id = match tail.as_bytes() {
            [digit @ b'1'..=b'9', b'$', b's' | b'd', ..] => {
                at = &tail[3..];
                (digit - b'1') as usize
            }
            [b's' | b'd', ..] => {
                at = &tail[1..];
                seq += 1;
                seq - 1
            }
            _ => {
                at = tail.strip_prefix('%').unwrap_or(tail);
                result.push('%');
                continue;
            }
        };
        result.push_str(values.get(id).copied().unwrap_or_default());
    }
    result.push_str(at);
    result
}

pub(crate) fn digits(text: &str) -> Cow<'_, str> {
    if text.is_ascii()
        || !text
            .chars()
            .any(|c| matches!(c, '\u{660}'..='\u{669}' | '\u{6f0}'..='\u{6f9}' | '\u{66b}'))
    {
        return text.into();
    }
    text.chars()
        .map(|ch| match ch {
            '\u{660}'..='\u{669}' => char::from(b'0' + (ch as u32 - 0x660) as u8),
            '\u{6f0}'..='\u{6f9}' => char::from(b'0' + (ch as u32 - 0x6f0) as u8),
            '\u{66b}' => '.',
            _ => ch,
        })
        .collect::<String>()
        .into()
}

// The amount grammar uses whitespace between words. Dial mode in contrast
// only accepts actual spaces, so never flatten a numeric-only query.
fn amount_text(text: &str) -> Cow<'_, str> {
    if text.is_ascii()
        || !text.chars().any(|c| c != ' ' && c.is_whitespace())
        || !text.chars().any(char::is_alphabetic)
    {
        return text.into();
    }
    text.chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect::<String>()
        .into()
}

pub(crate) fn may_launch(text: &str) -> bool {
    if text.trim().is_empty() || text.starts_with([' ', '!']) {
        return false;
    }
    // Only collapse runs. A trailing space completes a keyword fragment,
    // and a leading separator cannot be silently removed from a command.
    let mut lower = String::with_capacity(text.len());
    for letter in text.chars().flat_map(char::to_lowercase) {
        if letter.is_whitespace() {
            if !lower.ends_with(' ') {
                lower.push(' ');
            }
        } else {
            lower.push(letter);
        }
    }
    !action::is_prefix(&lower)
        && query::auto_launch(&amount_text(digits(text).trim()), true, true, false)
}

// Match Formatter's decimal half-up rounding, including values such as
// 1.005 whose closest binary float lies just below the halfway point.
// Both the formatter and parser always use a period as decimal separator.
fn fixed(value: f64, places: usize) -> String {
    if !value.is_finite() {
        return if value.is_nan() {
            "NaN"
        } else if value.is_sign_negative() {
            "-Infinity"
        } else {
            "Infinity"
        }
        .into();
    }
    let decimal = value.abs().to_string();
    let (whole, fraction) = decimal.split_once('.').unwrap_or((&decimal, ""));
    // Leave room for a carry, decimal point and sign in the output buffer.
    let mut digits = Vec::with_capacity(whole.len() + places + 3);
    digits.extend_from_slice(whole.as_bytes());
    digits.extend(fraction.bytes().take(places));
    digits.resize(whole.len() + places, b'0');
    if fraction.as_bytes().get(places).is_some_and(|&n| n >= b'5') {
        let mut carry = true;
        for digit in digits.iter_mut().rev() {
            if *digit != b'9' {
                *digit += 1;
                carry = false;
                break;
            }
            *digit = b'0';
        }
        if carry {
            digits.insert(0, b'1');
        }
    }
    if places != 0 {
        digits.insert(digits.len() - places, b'.');
    }
    if value.is_sign_negative() {
        digits.insert(0, b'-');
    }
    String::from_utf8(digits).expect("a finite decimal contains only ASCII")
}

fn number(value: f64, units: bool) -> String {
    if units && value != 0. && value.abs() < 1e-6 {
        let scientific = format!("{value:e}");
        if let Some((base, exp)) = scientific.split_once('e')
            && let (Ok(base), Ok(mut exp)) = (base.parse::<f64>(), exp.parse::<i32>())
        {
            let mut rounded = fixed(base, 3);
            if rounded.ends_with("10.000") {
                rounded = fixed(base.signum(), 3);
                exp += 1;
            }
            return format!("{rounded}e{exp:+03}");
        }
    }
    let mut number = fixed(value, 6);
    number.truncate(number.trim_end_matches('0').trim_end_matches('.').len());
    if number == "-0" {
        number.remove(0);
    }
    number
}

/// A phone number has at least four digits, so that 100 can still become
/// 100+5. With no matching app, 112 or 911 must offer a call as well.
pub(crate) fn short_number(text: &str) -> bool {
    text.len() == 3 && text.bytes().all(|b| b.is_ascii_digit())
}

/// The digits to dial. In +44 (0)20 the bracketed zero is only for calls
/// from inside the country.
fn tel(number: &str) -> String {
    let mut tel = number.to_owned();
    if tel.starts_with('+') {
        tel = tel.replace("(0)", "");
    }
    tel.retain(|c| c == '+' || c.is_ascii_digit());
    tel
}

/// A contact's number can hold a #, which would otherwise start a fragment.
fn tel_uri(number: &str) -> String {
    format!("tel:{}", number.replace(' ', "").replace('#', "%23"))
}

#[derive(Debug, PartialEq)]
enum Numeric {
    Value(String),
    Dial(String),
    Currency {
        amount: f64,
        from: String,
        to: String,
    },
}

fn numeric(trimmed: &str, plan: [i32; 6]) -> Option<Numeric> {
    let kind = plan[0];
    if kind == NumericQuery::Dial as i32 {
        return Some(Numeric::Dial(trimmed.into()));
    }
    if kind == NumericQuery::Expression as i32 {
        return Some(Numeric::Value(number(
            math::evaluate(trimmed).filter(|n| n.is_finite())?,
            false,
        )));
    }
    if kind != NumericQuery::Unit as i32 && kind != NumericQuery::Currency as i32 {
        return None;
    }
    // The amount is ASCII. The core's UTF-16 offsets also index UTF-8 bytes
    // directly for ordinary unit and currency pairs.
    let amount = math::number(trimmed.get(..plan[2] as usize)?)?;
    let from_range = plan[3] as usize..plan[4] as usize;
    let to_range = plan[5] as usize..;
    let (from, to) = if trimmed.is_ascii() {
        (
            Cow::Borrowed(trimmed.get(from_range)?),
            Cow::Borrowed(trimmed.get(to_range)?),
        )
    } else {
        let text: Vec<u16> = trimmed.encode_utf16().collect();
        (
            Cow::Owned(String::from_utf16_lossy(text.get(from_range)?)),
            Cow::Owned(String::from_utf16_lossy(text.get(to_range)?)),
        )
    };
    if let Some((n, symbol)) = math::convert(amount, &from, &to) {
        return Some(Numeric::Value(format!("{} {symbol}", number(n, true))));
    }
    (kind == NumericQuery::Currency as i32).then(|| Numeric::Currency {
        amount,
        from: from.to_uppercase(),
        to: to.to_uppercase(),
    })
}

/// `text` is the same trimmed, digit-normalized input used for suggestions.
pub(crate) fn resolve(ui: &mut Ui, raw: &str, text: &str) -> Result<Option<(String, Mode)>> {
    let plan = query::plan(&amount_text(text), true, raw.starts_with(' '));
    match numeric(text, plan) {
        Some(Numeric::Value(result)) => {
            return Ok(Some((format!("= {result}"), Mode::Copy(result))));
        }
        Some(Numeric::Dial(n)) => {
            return Ok(Some((
                format_hint(&ui.s("call_hint"), &[&n]),
                Mode::Dial(tel(&n)),
            )));
        }
        Some(Numeric::Currency { amount, from, to }) => {
            rates::ensure(ui)?;
            let rates = &ui.state.drawer.rates;
            if rates.date.is_empty() {
                let key = if rates.busy {
                    "currency_downloading"
                } else {
                    "currency_unavailable"
                };
                return Ok(Some((ui.s(key), Mode::PendingRates)));
            }
            if let (Some(a), Some(b)) = (rates.rate(&from), rates.rate(&to)) {
                let value = math::currency(amount, a, b);
                let places = if matches!(to.as_str(), "JPY" | "HUF" | "KRW" | "ISK" | "IDR") {
                    0
                } else {
                    2
                };
                let result = format!("{} {to}", fixed(value, places));
                let template = ui.s("currency_hint");
                let hint = format_hint(&template, &[&result, &ui.state.drawer.rates.date]);
                return Ok(Some((hint, Mode::Copy(result))));
            }
        }
        None => (),
    }
    Ok(match plan[1] {
        1 => Some((
            format_hint(&ui.s("google_search_hint"), &[raw.trim()]),
            Mode::Web,
        )),
        2 => quick::parse(ui, text)?.map(|(hint, command)| (hint, Mode::Quick(command))),
        _ => None,
    })
}

/// URLEncoder.encode(text, "UTF-8").
pub(crate) fn encode(text: &str) -> String {
    use std::fmt::Write;
    let mut encoded = String::with_capacity(text.len());
    for b in text.bytes() {
        match b {
            b' ' => encoded.push('+'),
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => {
                encoded.push(b as char)
            }
            _ => {
                let _ = write!(encoded, "%{b:02X}");
            }
        }
    }
    encoded
}

pub(crate) fn google(text: &str) -> String {
    format!("https://www.google.com/search?q={}", encode(text))
}

fn copy(ui: &mut Ui, value: &str) -> Result {
    let clipboard = ui.service("clipboard")?;
    let text = ui.js(value)?;
    let clip = ui
        .env
        .call_static_method(
            "android/content/ClipData",
            "newPlainText",
            "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;",
            &[JValue::Object(&Obj::null()), JValue::Object(&text)],
        )?
        .l()?;
    ui.env.call_method(
        clipboard,
        "setPrimaryClip",
        "(Landroid/content/ClipData;)V",
        &[JValue::Object(&clip)],
    )?;
    // Android 13 shows what was copied by itself, in the same place.
    if ui.state.sdk >= 33 {
        return Ok(());
    }
    let message = ui.s("copied");
    ui.toast(&message)
}

impl Mode {
    pub(crate) fn run(self, ui: &mut Ui, text: &str) -> Result {
        match self {
            Self::Copy(value) => copy(ui, &value),
            Self::Dial(phone) | Self::Contact(phone) => {
                ui.start_action("android.intent.action.DIAL", Some(&tel_uri(&phone)))
            }
            Self::Quick(action) => action.fire(ui),
            Self::Web => ui.open_url(&google(text.trim())),
            Self::Duck => {
                ui.open_implicit_url(&format!("https://duckduckgo.com/?q={}", encode(text)), text)
            }
            Self::Search => ui.web_search(text.trim()),
            Self::Setting(key) => ui.open_setting(key),
            Self::Hidden => ui.go(Page::Hidden),
            Self::PendingRates | Self::Apps => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn resolve_number(text: &str) -> Option<Numeric> {
        let normalized = digits(text);
        let q = normalized.trim();
        numeric(q, query::plan(&amount_text(q), true, text.starts_with(' ')))
    }
    #[test]
    fn arithmetic_dial_conversion_and_currency_shapes() {
        assert_eq!(resolve_number(" ٥+٥"), Some(Numeric::Value("10".into())));
        assert_eq!(
            resolve_number("+۳۷۲ ۵۵۵ ۱۲۳۴"),
            Some(Numeric::Dial("+372 555 1234".into()))
        );
        assert_eq!(
            resolve_number("1 km\u{a0}in m"),
            Some(Numeric::Value("1000 m".into()))
        );
        assert_eq!(
            resolve_number("10 eur in usd"),
            Some(Numeric::Currency {
                amount: 10.,
                from: "EUR".into(),
                to: "USD".into()
            })
        );
        assert_eq!(resolve_number("5/0"), None);
        assert_eq!(number(-0.0000001, false), "0");
        assert_eq!(number(1e-9, true), "1.000e-09");
        for text in [
            "  maps",
            "!w",
            "alarm 8",
            "t",
            "1 +",
            "+372",
            "(1",
            "-5",
            ".5",
            "2+2=",
            "12 eur to usd",
        ] {
            assert!(!may_launch(text), "{text}");
        }
        assert!(may_launch("Play Store"));
        assert!(!may_launch("a"));
        assert!(may_launch("a "));
        assert!(!may_launch("ALARM  8"));
    }

    #[test]
    fn keyboard_operators_and_a_trailing_equals_calculate() {
        for (text, result) in [("6×7", "42"), ("٨÷٢", "4"), ("2+2=", "4")] {
            assert_eq!(resolve_number(text), Some(Numeric::Value(result.into())));
        }
    }

    #[test]
    fn a_call_uses_the_digits_and_drops_the_domestic_zero() {
        for (text, number) in [
            ("555-123-4567", "5551234567"),
            ("06.12.34.56.78", "0612345678"),
            ("+1 (555) 123-4567", "+15551234567"),
            ("+44 (0)20 7946 0958", "+442079460958"),
            ("(0)20 7946 0958", "02079460958"),
        ] {
            assert_eq!(resolve_number(text), Some(Numeric::Dial(text.into())));
            assert_eq!(tel(text), number);
        }
    }

    #[test]
    fn three_digits_alone_can_be_an_emergency_number() {
        for text in ["112", "911", "١١٢"] {
            assert_eq!(resolve_number(text), None);
            assert!(short_number(&digits(text)), "{text}");
        }
        for text in ["", "11", "1123", "1+1", "1.2", "11a", "!112"] {
            assert!(!short_number(text), "{text}");
        }
    }

    #[test]
    fn a_contact_keeps_every_character_of_its_number() {
        assert_eq!(tel_uri("*100#"), "tel:*100%23");
        assert_eq!(tel_uri("+372 555 1234,,12#"), "tel:+3725551234,,12%23");
    }

    #[test]
    fn grouped_amounts_and_unit_symbols_convert() {
        assert_eq!(
            resolve_number("1,234.56 usd to eur"),
            Some(Numeric::Currency {
                amount: 1234.56,
                from: "USD".into(),
                to: "EUR".into()
            })
        );
        assert_eq!(
            resolve_number("20 °C in F"),
            Some(Numeric::Value("68 °F".into()))
        );
        assert_eq!(
            resolve_number("5 m/s in m/s"),
            Some(Numeric::Value("5 m/s".into()))
        );
    }

    #[test]
    fn normalization_borrows_unchanged_queries_and_keeps_dial_separators() {
        for text in ["Notes", "Õhtune aeg", "東京", "كلمات", "100\u{a0}200"] {
            assert!(matches!(digits(text), Cow::Borrowed(_)));
            assert!(matches!(amount_text(text), Cow::Borrowed(_)));
        }
        assert_eq!(digits("١٢٫۳۴"), "12.34");
        assert_eq!(amount_text("5 km\u{a0}in m"), "5 km in m");
        assert_eq!(resolve_number("١٢\u{a0}۳۴"), None);
        assert_eq!(
            resolve_number("5K c"),
            Some(Numeric::Value("-268.15 °C".into()))
        );
        assert_eq!(
            resolve_number("1,500 km in m"),
            Some(Numeric::Value("1500000 m".into()))
        );
    }

    #[test]
    fn decimal_precision_matches_the_omnibox_and_currency_minor_units() {
        assert_eq!(fixed(1.005, 2), "1.01");
        assert_eq!(fixed(-99.995, 2), "-100.00");
        assert_eq!(fixed(9.5, 0), "10");
        assert_eq!(fixed(0.1, 2), "0.10");
        assert_eq!(number(-0.0000005, false), "-0.000001");
        assert_eq!(number(9.9995e-8, true), "1.000e-07");
        assert_eq!(number(-1.0005e-19, true), "-1.001e-19");
        assert_eq!(number(12.000000001, false), "12");
        assert_eq!(number(1e20, false), "100000000000000000000");
    }

    #[test]
    fn query_data_is_never_an_extra_format_string() {
        assert_eq!(
            format_hint("%2$d · %1$s · 100%%", &["%2$d", "A"]),
            "A · %2$d · 100%"
        );
        assert_eq!(encode("!w Käru +?&"), "%21w+K%C3%A4ru+%2B%3F%26");
    }
}
