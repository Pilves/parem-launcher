//! Arithmetic and conversion grammar for the omnibox. The omnibox handles
//! platform-specific Unicode classes and display formatting.

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum NumericQuery {
    None,
    Partial,
    Expression,
    Dial,
    Unit,
    Currency,
}

pub(crate) const CURRENCY_CODES: &str = "EUR USD JPY CZK DKK GBP HUF PLN RON SEK CHF ISK NOK TRY AUD BRL CAD CNY HKD IDR ILS INR KRW MXN MYR NZD PHP SGD THB ZAR";

fn known_code(word: &str) -> bool {
    if word.encode_utf16().count() != 3 {
        return false;
    }
    let code = word.to_uppercase();
    CURRENCY_CODES.split_ascii_whitespace().any(|c| c == code)
}

/// [end of number, start/end of source unit, start of target unit]. Indices
/// refer to UTF-16 so the omnibox can take the tokens from the original string.
pub(crate) struct Amount {
    pub(crate) spans: [i32; 4],
    pub(crate) currency: bool,
}

/// The grammar consumes at most three words. The middle one, when present,
/// is a connector. In "5 cm in", "in" is the destination unit.
pub(crate) fn amount(text: &str) -> Option<Amount> {
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    let rest = unsigned.trim_start_matches(|c: char| matches!(c, '0'..='9' | '.' | ','));
    let figure = &unsigned[..unsigned.len() - rest.len()];
    let digit = |c: char| c.is_ascii_digit();
    if !figure.starts_with(digit) || !figure.ends_with(digit) || number(figure).is_none() {
        return None;
    }
    let end = text.len() - rest.len(); // number and sign are ASCII
    let space = |c: char| matches!(c, ' ' | '\t'..='\r');
    if rest.ends_with(space) {
        return None;
    }
    let mut words = rest.split(space).filter(|word| !word.is_empty());
    let from = words.next()?;
    let mut to = words.next()?;
    if let Some(target) = words.next() {
        if !(to.eq_ignore_ascii_case("to") || to.eq_ignore_ascii_case("in"))
            || words.next().is_some()
        {
            return None;
        }
        to = target;
    }
    // Kotlin's case-insensitive [a-zA-Z] on Android (ICU) also matched the
    // long s and the Kelvin sign. Other scripts must not block auto-launch.
    let latin = |c: char| c.is_ascii_alphabetic() || matches!(c, '\u{17f}' | '\u{212a}');
    // Symbols such as km/h and °C count only as a whole.
    let named = |word: &str| word.chars().all(latin) || unit(word).is_some();
    if !named(from) || !named(to) {
        return None;
    }
    let start = end + rest.len() - rest.trim_start_matches(space).len();
    let from_end = start + from.encode_utf16().count();
    let to_start = text[..text.len() - to.len()].encode_utf16().count();
    Some(Amount {
        spans: [end as i32, start as i32, from_end as i32, to_start as i32],
        currency: unsigned.len() == text.len() && known_code(from) && known_code(to),
    })
}

/// Classify a trimmed query in one pass. A leading sign alone doesn't make
/// an expression, and typing an unfinished number must inhibit auto-launch.
pub(crate) fn classify(text: &str, unicode_spaces: bool) -> NumericQuery {
    use NumericQuery::*;
    let unsigned = text.strip_prefix('+').unwrap_or(text);
    // A sum can also open with a bracket, a minus or a decimal point.
    let mut partial = unsigned.starts_with(|c: char| {
        c.is_ascii_digit() || matches!(c, '(' | '-' | '\u{2212}' | '.' | ',')
    });
    let mut dial = partial && unsigned.ends_with(|c: char| c.is_ascii_digit());
    let mut digits = 0;
    let mut operator = false;
    let mut after_char = false;
    for (i, ch) in text.char_indices() {
        match ch {
            '0'..='9' => digits += 1,
            ' ' => {}
            '+' if i == 0 => {}
            '+' | '-' | '*' | '/' | '%' | '^' | '×' | '÷' | '\u{2212}' => {
                dial = false;
                operator |= after_char || !matches!(ch, '+' | '-' | '\u{2212}');
            }
            // Many people end a sum the way a pocket calculator needs it.
            '=' if operator && i + 1 == text.len() => {}
            '(' | ')' | '.' | ',' => dial = false,
            '\t'..='\r' => {
                dial = false;
                partial = false;
            }
            _ if unicode_spaces && ch.is_whitespace() => {
                dial = false;
                partial = false;
            }
            _ => return None,
        }
        // A sign following a line terminator didn't match the Java lookbehind.
        after_char = !matches!(ch, '\n' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}');
    }
    if phone(text) {
        Dial
    } else if operator && digits > 0 && text.chars().take(3).count() == 3 {
        Expression
    } else if dial && digits >= 4 {
        Dial
    } else if partial && digits > 0 {
        Partial
    } else {
        None
    }
}

/// A phone number with its usual punctuation, such as +1 (555) 123-4567.
/// The same characters write sums, so 100-200-300 and 12.50-3.75 stay sums.
fn phone(text: &str) -> bool {
    let body = text.strip_prefix('+').unwrap_or(text);
    if body.contains('-') && body.contains('.') {
        return false;
    }
    let mut groups: Vec<usize> = Vec::new();
    let (mut opened, mut closed) = (false, false);
    let mut last = '+';
    for ch in body.chars() {
        let in_group = last.is_ascii_digit();
        match ch {
            '0'..='9' => {
                if !in_group {
                    groups.push(0);
                }
                if let Some(size) = groups.last_mut() {
                    *size += 1;
                }
            }
            '(' if !opened => opened = true,
            ')' if opened && !closed && in_group => closed = true,
            // One separator at a time: a spaced minus belongs to a sum.
            ' ' | '-' | '.' if opened == closed && (in_group || last == ')') => {}
            // A German area code, as in 030/1234567. A second slash is a date.
            '/' if in_group && !opened && groups.len() == 1 && body.starts_with('0') => {}
            _ => return false,
        }
        last = ch;
    }
    let digits: usize = groups.iter().sum();
    if !last.is_ascii_digit() || opened != closed || !(7..=15).contains(&digits) {
        return false;
    }
    // Without a + the shape has to rule out a sum: nobody subtracts from or
    // divides 06, 555-1234 and 555-123-4567 could only come out negative, and
    // the calculator rejects a digit next to a bracket.
    text.starts_with('+')
        || (digits >= 9 && groups[0] > 1 && body.trim_start_matches('(').starts_with('0'))
        || matches!(groups.as_slice(), [3, 3, 4] | [1, 3, 3, 4])
        || matches!(groups.as_slice(), [3, 4] if body.contains('-'))
        || (closed && evaluate(text).is_none())
}

#[derive(Clone, Copy, PartialEq)]
enum Op {
    Open,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    Negate,
    Power,
}

impl Op {
    fn precedence(self) -> u8 {
        match self {
            Self::Open => 0,
            Self::Add | Self::Subtract => 1,
            Self::Multiply | Self::Divide | Self::Remainder => 2,
            Self::Negate => 3,
            Self::Power => 4,
        }
    }

    fn apply(self, values: &mut Vec<f64>) -> Option<()> {
        let right = values.pop()?;
        if self == Self::Negate {
            values.push(-right);
            return Some(());
        }
        let left = values.pop()?;
        values.push(match self {
            Self::Add => left + right,
            Self::Subtract => left - right,
            Self::Multiply => left * right,
            Self::Divide => left / right,
            Self::Remainder => left % right,
            // Match Java's exact square and square root. A one-bit error in
            // an integer square can change the next remainder significantly.
            Self::Power if right == 2.0 => left * left,
            Self::Power if right == 0.5 && left > 0.0 => left.sqrt(),
            // Java Math.pow differs from libm for ±1 raised to infinity or 1 to NaN.
            Self::Power if left.abs() == 1.0 && !right.is_finite() => f64::NAN,
            Self::Power => left.powf(right),
            Self::Open | Self::Negate => return None,
        });
        Some(())
    }
}

/// Two explicit stacks keep long chains of signs, parentheses and powers off
/// the Android thread's call stack. Only the final answer has to be finite.
pub(crate) fn evaluate(input: &str) -> Option<f64> {
    use Op::*;
    let mut values = Vec::new();
    let mut ops: Vec<Op> = Vec::new();
    let mut need_value = true;
    let mut rest = input.strip_suffix('=').unwrap_or(input);
    while let Some(ch) = rest.chars().next() {
        let token = rest;
        rest = &rest[ch.len_utf8()..];
        // Kotlin Char.isWhitespace includes the four ASCII separators and excludes NEL.
        if (ch.is_whitespace() && ch != '\u{85}') || ('\u{1c}'..='\u{1f}').contains(&ch) {
            continue;
        }
        match (need_value, ch) {
            (true, '(') => ops.push(Open),
            (true, '+') => {}
            (true, '-' | '\u{2212}') => ops.push(Negate),
            (true, '0'..='9' | '.' | ',') => {
                let len = token
                    .bytes()
                    .take_while(|b| matches!(b, b'0'..=b'9' | b'.' | b','))
                    .count();
                let (literal, tail) = token.split_at(len);
                values.push(number(literal)?);
                rest = tail;
                need_value = false;
            }
            (false, ')') => loop {
                let op = ops.pop()?;
                if op == Open {
                    break;
                }
                op.apply(&mut values)?;
            },
            (false, _) => {
                let op = match ch {
                    '+' => Add,
                    '-' | '\u{2212}' => Subtract,
                    '*' | '×' => Multiply,
                    '/' | '÷' => Divide,
                    '%' => Remainder,
                    '^' => Power,
                    _ => return None,
                };
                // Power associates to the right, with a possible sign on either operand.
                while ops
                    .last()
                    .is_some_and(|prev| prev.precedence() >= op.precedence() && op != Power)
                {
                    ops.pop()?.apply(&mut values)?;
                }
                ops.push(op);
                need_value = true;
            }
            _ => return None,
        }
    }
    if need_value {
        return None;
    }
    while let Some(op) = ops.pop() {
        op.apply(&mut values)?;
    }
    let result = values.pop()?;
    (values.is_empty() && result.is_finite()).then_some(result)
}

fn decimal(text: &str) -> Option<f64> {
    if text.contains(',') {
        text.replace(',', ".").parse().ok()
    } else {
        text.parse().ok()
    }
}

/// A comma followed by exactly three digits groups thousands: 1,200 or
/// 1,234,567.8. A leading zero or more than three digits before the first
/// comma makes it a decimal comma. Sums and conversions read amounts alike.
pub(crate) fn number(text: &str) -> Option<f64> {
    let digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    if let Some((first, groups)) = whole.split_once(',')
        && (1..=3).contains(&first.len())
        && !first.starts_with('0')
        && digits(first)
        && digits(fraction)
        && groups
            .split(',')
            .all(|part| part.len() == 3 && digits(part))
    {
        return text.replace(',', "").parse().ok();
    }
    decimal(text)
}

#[derive(PartialEq)]
enum Category {
    Length,
    Mass,
    Volume,
    Speed,
    Data,
}

enum Unit {
    Linear(Category, &'static str, f64),
    Celsius,
    Fahrenheit,
    Kelvin,
}

// Each factor gives the number of meters, grams, milliliters, meters per
// second or bytes in one unit. Keep the same precision as UnitConverter.
fn unit(name: &str) -> Option<Unit> {
    use Category::*;
    use Unit::*;
    Some(match name.to_lowercase().as_str() {
        "c" | "°c" | "celsius" | "centigrade" => Celsius,
        "f" | "°f" | "fahrenheit" => Fahrenheit,
        "k" | "kelvin" => Kelvin,
        "m" | "meter" | "meters" | "metre" | "metres" => Linear(Length, "m", 1.0),
        "km" | "kilometer" | "kilometers" | "kilometre" | "kilometres" => {
            Linear(Length, "km", 1000.0)
        }
        "cm" | "centimeter" | "centimeters" | "centimetre" | "centimetres" => {
            Linear(Length, "cm", 0.01)
        }
        "mm" | "millimeter" | "millimeters" | "millimetre" | "millimetres" => {
            Linear(Length, "mm", 0.001)
        }
        "mi" | "mile" | "miles" => Linear(Length, "mi", 1609.344),
        "yd" | "yard" | "yards" => Linear(Length, "yd", 0.9144),
        "ft" | "foot" | "feet" => Linear(Length, "ft", 0.3048),
        "in" | "inch" | "inches" => Linear(Length, "in", 0.0254),

        "g" | "gram" | "grams" | "gramme" | "grammes" => Linear(Mass, "g", 1.0),
        "kg" | "kilogram" | "kilograms" | "kilogramme" | "kilogrammes" => {
            Linear(Mass, "kg", 1000.0)
        }
        "mg" | "milligram" | "milligrams" => Linear(Mass, "mg", 0.001),
        "lb" | "lbs" | "pound" | "pounds" => Linear(Mass, "lb", 453.592),
        "oz" | "ounce" | "ounces" => Linear(Mass, "oz", 28.3495),

        "ml" | "milliliter" | "milliliters" | "millilitre" | "millilitres" => {
            Linear(Volume, "ml", 1.0)
        }
        "l" | "liter" | "liters" | "litre" | "litres" => Linear(Volume, "l", 1000.0),
        "gal" | "gallon" | "gallons" => Linear(Volume, "gal", 3785.41),
        "qt" | "quart" | "quarts" => Linear(Volume, "qt", 946.353),
        "pt" | "pint" | "pints" => Linear(Volume, "pt", 473.176),
        "cup" | "cups" => Linear(Volume, "cup", 236.588),

        "ms" | "mps" | "m/s" => Linear(Speed, "m/s", 1.0),
        "kmh" | "km/h" | "kph" | "kmph" => Linear(Speed, "km/h", 0.277778),
        "mph" => Linear(Speed, "mph", 0.44704),
        "knot" | "knots" => Linear(Speed, "knot", 0.514444),

        "b" | "byte" | "bytes" => Linear(Data, "B", 1.0),
        "kb" | "kilobyte" | "kilobytes" => Linear(Data, "KB", 1024.0),
        "mb" | "megabyte" | "megabytes" => Linear(Data, "MB", 1024.0 * 1024.0),
        "gb" | "gigabyte" | "gigabytes" => Linear(Data, "GB", 1024.0 * 1024.0 * 1024.0),
        "tb" | "terabyte" | "terabytes" => Linear(Data, "TB", 1024.0 * 1024.0 * 1024.0 * 1024.0),
        _ => return None,
    })
}

pub(crate) fn convert(amount: f64, from: &str, to: &str) -> Option<(f64, &'static str)> {
    use Unit::*;
    let target = unit(to)?;
    let celsius = match unit(from)? {
        Linear(kind, _, factor) => {
            let Linear(other, symbol, divisor) = target else {
                return None;
            };
            return (kind == other).then(|| (amount * factor / divisor, symbol));
        }
        Celsius => amount,
        Fahrenheit => (amount - 32.0) * 5.0 / 9.0,
        Kelvin => amount - 273.15,
    };
    Some(match target {
        Celsius => (celsius, "°C"),
        Fahrenheit => (celsius * 9.0 / 5.0 + 32.0, "°F"),
        Kelvin => (celsius + 273.15, "K"),
        Linear(..) => return None,
    })
}

/// Both rates are quoted per euro. The rate table resolves EUR itself to 1.
pub(crate) fn currency(amount: f64, from_rate: f64, to_rate: f64) -> f64 {
    amount / from_rate * to_rate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_modes_preserve_auto_launch_and_dial_rules() {
        use NumericQuery::*;
        for (text, mode) in [
            ("", None),
            ("1p", None),
            ("(", None),
            ("-", None),
            ("-5", Partial),
            ("(1", Partial),
            (".5", Partial),
            (",5", Partial),
            ("(18+6)/3", Expression),
            ("-5-3", Expression),
            ("2+", Partial),
            ("+372", Partial),
            ("12  3", Partial),
            ("+372 5", Dial),
            ("123-4", Expression),
            ("1\n+2", None),
            ("1\t+2", Expression),
            ("1\u{a0}+2", None),
            ("*12", Expression),
            ("6×7", Expression),
            ("84÷2", Expression),
            ("\u{2212}5", Partial),
            ("9\u{2212}5", Expression),
            ("2+2=", Expression),
            ("2+2=4", None),
            ("5=", None),
            ("=", None),
        ] {
            assert_eq!(classify(text, false), mode, "{text}");
        }
        assert_eq!(classify("1\u{a0}+2", true), Expression);
    }

    #[test]
    fn punctuated_phone_numbers_dial_and_sums_stay_sums() {
        use NumericQuery::*;
        for text in [
            "555-123-4567",
            "555.123.4567",
            "(555) 123-4567",
            "(555)-123-4567",
            "1-800-555-0199",
            "+1 (555) 123-4567",
            "+44 (0)20 7946 0958",
            "+372 555-1234",
            "06.12.34.56.78",
            "06-12-34-56-78",
            "020-7946-0958",
            "030-1234567",
            "030/1234567",
            "555-1234",
            "(11) 91234-5678",
            "0612 3456",
        ] {
            assert_eq!(classify(text, false), Dial, "{text}");
        }
        for text in [
            "100-200-300",
            "1000-200-300",
            "555 - 123 - 4567",
            "12.50-3.75-1.25",
            "555-123.4567",
            "0.5-0.25-0.125",
            "(1000)-200-300",
            "2026-12-25",
            "05-12-2026",
            "05/12/2026",
            "300/1234567",
            "0/123456789",
            "030/1234567*2",
            "555 - 1234",
            "1000-1234",
            "555-123-",
            "555--123-4567",
            "555-123-4567*2",
        ] {
            assert_eq!(classify(text, false), Expression, "{text}");
        }
        for text in [
            "192.168.100.100",
            "01.12.2026",
            "1.234.567",
            "(555) 123",
            "555.1234",
        ] {
            assert_eq!(classify(text, false), Partial, "{text}");
        }
    }

    #[test]
    fn precedence_and_associativity() {
        for (input, expected) in [
            ("2+3*4", 14.0),
            ("(12+8)/4", 5.0),
            ("2^3^2", 512.0),
            ("123456789^2%10", 0.0),
            ("9^0.5", 3.0),
            ("-2^2", -4.0),
            ("(-2)^2", 4.0),
            ("2^-2^2", 0.0625),
            ("2*-3", -6.0),
            ("+-(-3+4)", -1.0),
            ("24/3/2-1-2", 1.0),
            ("-10%3", -1.0),
            (" 2,75 * 4 ", 11.0),
            ("\u{a0}.5\u{1e}+\t1.\n", 1.5),
            ("1/(1/0)", 0.0),
            ("(0/0)^0", 1.0),
            ("6×7", 42.0),
            ("84÷2\u{2212}2", 40.0),
            ("\u{2212}5+3", -2.0),
            ("2+2 =", 4.0),
        ] {
            assert_eq!(evaluate(input), Some(expected), "{input}");
        }
    }

    #[test]
    fn rejects_bad_syntax_and_nonfinite_answers() {
        for input in [
            "", "=", "2+2==", "2+=", "()", "(2+3", "2+3)", "2(3)", "(2)3", "1 2", "2++", "*2",
            "1**2", ".", "1,2.3", "1e2", "2🦀3", "2/0", "0%0", "(-2)^0.5", "1^(1/0)", "1^(0/0)",
            "9^999",
        ] {
            assert_eq!(evaluate(input), None, "{input}");
        }
    }

    #[test]
    fn deeply_nested_input_needs_no_recursion() {
        let depth = 50_000;
        let input = format!(
            "{}{}1{}{}",
            "(".repeat(depth),
            "-".repeat(depth),
            "^1".repeat(depth),
            ")".repeat(depth)
        );
        assert_eq!(evaluate(&input), Some(1.0));
        assert_eq!(evaluate(&input[1..]), None);
    }

    #[test]
    fn amounts_and_calculations_read_a_grouping_comma_alike() {
        assert_eq!(evaluate("1,200/3"), Some(400.0));
        assert_eq!(evaluate("1,500+1"), Some(1501.0));
        assert_eq!(evaluate("1,5+1"), Some(2.5));
        assert_eq!(evaluate("0,125*8"), Some(1.0));
        assert_eq!(evaluate("1,234.5*2"), Some(2469.0));
        for (text, expected) in [
            ("1,500", 1500.0),
            ("-12,500", -12500.0),
            ("+123,456", 123456.0),
            ("0,125", 0.125),
            ("01,125", 1.125),
            ("1234,567", 1234.567),
            ("1,0005", 1.0005),
            ("1.500", 1.5),
        ] {
            assert_eq!(number(text), Some(expected), "{text}");
        }
        assert_eq!(number("1,234,567"), Some(1_234_567.0));
        assert_eq!(number("1,234.56"), Some(1234.56));
        assert_eq!(number("1,23,456"), None);
        assert_eq!(number("1,234.5.6"), None);
        assert_eq!(number("--1,000"), None);
    }

    #[test]
    fn unit_aliases_and_target_symbols() {
        assert_eq!(convert(5.0, "KM", "miles"), Some((5000.0 / 1609.344, "mi")));
        assert_eq!(convert(2.0, "in", "centimetres"), Some((5.08, "cm")));
        assert_eq!(convert(1.0, "lbs", "grammes"), Some((453.592, "g")));
        assert_eq!(convert(2.0, "CUPS", "ml"), Some((473.176, "ml")));
        assert_eq!(convert(1.0, "knots", "mps"), Some((0.514444, "m/s")));
        assert_eq!(
            convert(1.0, "mph", "kph"),
            Some((0.44704 / 0.277778, "km/h"))
        );
        assert_eq!(
            convert(1.0, "b", "gigabytes"),
            Some((1.0 / 1073741824.0, "GB"))
        );
        assert_eq!(convert(1.0, "TB", "MB"), Some((1048576.0, "MB")));
        assert_eq!(convert(-40.0, "Fahrenheit", "c"), Some((-40.0, "°C")));
        assert_eq!(convert(0.0, "centigrade", "Kelvin"), Some((273.15, "K")));
        assert_eq!(convert(273.15, "k", "f"), Some((32.0, "°F")));
    }

    #[test]
    fn units_must_exist_and_match() {
        for (from, to) in [
            ("km", "kg"),
            ("m", "K"),
            ("c", "kg"),
            ("dogs", "cats"),
            ("", "b"),
        ] {
            assert_eq!(convert(1.0, from, to), None);
        }
    }

    #[test]
    fn unit_words_are_latin_letters_as_in_kotlin() {
        for text in ["5 абв где", "5 αβγ δεζ", "5 公里 英里", "5 é m"] {
            assert!(amount(text).is_none(), "{text}");
        }
        for text in ["5 km mi", "5 eur in usd", "10u\u{17f}d EUR", "5\u{212a} c"] {
            assert!(amount(text).is_some(), "{text}");
        }
    }

    #[test]
    fn conversions_take_grouped_amounts_and_the_symbols_results_show() {
        for (text, end) in [
            ("1,234.56 usd to eur", 8),
            ("1,000,000 krw to usd", 9),
            ("-1,234.5 km mi", 8),
            ("100 km/h in mph", 3),
            ("20 °C in F", 2),
            ("20°F c", 2),
            ("5 m/s kmh", 1),
        ] {
            assert_eq!(amount(text).unwrap().spans[0], end, "{text}");
        }
        for text in [
            "1,23,456 km m",
            "1.2.3 km m",
            "1, km m",
            ",5 km m",
            "9 a/b c",
        ] {
            assert!(amount(text).is_none(), "{text}");
        }
        assert_eq!(convert(20.0, "°C", "F"), Some((68.0, "°F")));
        assert_eq!(convert(3.6, "KM/H", "km/h").unwrap().1, "km/h");
    }

    #[test]
    fn currency_uses_two_rates_in_order() {
        assert_eq!(currency(100.0, 1.0, 1.1225), 112.25);
        assert_eq!(currency(1.5, 0.85033, 176.99), 1.5 / 0.85033 * 176.99);
    }
}
