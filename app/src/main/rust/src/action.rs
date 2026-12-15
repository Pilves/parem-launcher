#[derive(Clone, Copy, PartialEq, Eq)]
enum Command {
    Alarm,
    Timer,
    Event,
    Remind,
}

// The trailing space is the keyword boundary for both parsing and auto-launch.
const KEYWORDS: &[(&str, Command)] = &[
    ("alarm ", Command::Alarm),
    ("äratus ", Command::Alarm),
    ("timer ", Command::Timer),
    ("taimer ", Command::Timer),
    ("event ", Command::Event),
    ("sündmus ", Command::Event),
    ("kohtumine ", Command::Event),
    ("remind me ", Command::Remind),
    ("tuleta meelde ", Command::Remind),
];

/// Skip token preparation for ordinary searches. Kotlin still folds the
/// complete command with the runtime's Locale.ROOT before parsing.
pub(crate) fn candidate(text: &str, unicode_spaces: bool) -> bool {
    if !text.starts_with(char::is_alphabetic) {
        return false;
    }
    let Some((word, _)) = text.split_once(|c: char| {
        matches!(c, ' ' | '\t'..='\r') || unicode_spaces && c.is_whitespace()
    }) else {
        return false;
    };
    let word = word.to_lowercase();
    KEYWORDS.iter().any(|(keyword, _)| {
        keyword
            .split_once(' ')
            .is_some_and(|(first, _)| first == word)
    })
}

pub(crate) fn duration_text(seconds: i32) -> String {
    [
        (seconds / 3600, "h"),
        (seconds % 3600 / 60, "min"),
        (seconds % 60, "s"),
    ]
    .into_iter()
    .filter(|(value, _)| *value > 0)
    .map(|(value, unit)| format!("{value} {unit}"))
    .collect::<Vec<_>>()
    .join(" ")
}

/// Prefix checks use the untrimmed query. A leading space requests a web search.
pub(crate) fn is_prefix(text: &str) -> bool {
    !text.is_empty()
        && KEYWORDS
            .iter()
            .any(|&(key, _)| key.starts_with(text) || text.starts_with(key))
}

/// Kotlin prepares lowercase, space-separated tokens and keeps the original title.
/// Return [kind, minutes since midnight or timer seconds, days ahead, title index].
pub(crate) fn parse(text: &str, today: i32, now: i32) -> Option<[i32; 4]> {
    if !(1..=7).contains(&today) || !(0..1440).contains(&now) {
        return None;
    }
    let &(key, command) = KEYWORDS.iter().find(|&&(key, _)| text.starts_with(key))?;
    let rest = &text[key.len()..];
    if command == Command::Timer {
        let (seconds, next) = duration(rest)?;
        return Some([2, seconds, 0, next]);
    }

    let mut words = rest.split(' ').peekable();
    let mut next = key.matches(' ').count() as i32;
    let day = if command == Command::Alarm {
        None
    } else {
        day_offset(words.peek()?, today)
    };
    if day.is_some() {
        words.next();
        next += 1;
    }
    if words.peek()?.is_empty() {
        return None;
    }
    let Some((minutes, used)) = time(&mut words) else {
        // With a day, text that is not a time belongs to an all-day event's title.
        return match (command, day) {
            (Command::Event, Some(offset)) => Some([4, 0, offset, next]),
            _ => None,
        };
    };
    next += used;
    if command != Command::Alarm && words.next()?.is_empty() {
        return None;
    }
    // A reminder without a day is an alarm so it actually rings.
    if command == Command::Alarm || (command == Command::Remind && day.is_none()) {
        return Some([1, minutes, 0, next]);
    }
    // An implicit day means the next occurrence. An explicit "today" stays today.
    Some([3, minutes, day.unwrap_or(i32::from(minutes <= now)), next])
}

fn day_offset(token: &str, today: i32) -> Option<i32> {
    let weekday = match token {
        "today" | "täna" => return Some(0),
        "tomorrow" | "homme" => return Some(1),
        "monday" | "esmaspäev" | "esmaspäeval" => 1,
        "tuesday" | "teisipäev" | "teisipäeval" => 2,
        "wednesday" | "kolmapäev" | "kolmapäeval" => 3,
        "thursday" | "neljapäev" | "neljapäeval" => 4,
        "friday" | "reede" | "reedel" => 5,
        "saturday" | "laupäev" | "laupäeval" => 6,
        "sunday" | "pühapäev" | "pühapäeval" => 7,
        _ => return None,
    };
    // A named weekday is always in the future, including a full week from today.
    Some((weekday + 6 - today) % 7 + 1)
}

fn decimal(s: &str, max_digits: usize) -> Option<i32> {
    if s.len() > max_digits || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn time(words: &mut std::iter::Peekable<std::str::Split<'_, char>>) -> Option<(i32, i32)> {
    let mut word = words.next()?;
    let mut used = 1;
    let prefixed = matches!(word, "at" | "kell");
    if prefixed {
        word = words.next()?;
        used += 1;
    }
    let meridiem = if let Some(clock) = word.strip_suffix("am") {
        word = clock;
        Some("am")
    } else if let Some(clock) = word.strip_suffix("pm") {
        word = clock;
        Some("pm")
    } else if matches!(words.peek(), Some(&"am" | &"pm")) {
        used += 1;
        words.next()
    } else {
        None
    };

    let (hour, minute) = match word.split_once([':', '.']) {
        Some((h, m)) if m.len() == 2 => (decimal(h, 2)?, decimal(m, 2)?),
        None if prefixed || meridiem.is_some() => (decimal(word, 2)?, 0),
        _ => return None, // A bare "3" in "event tomorrow 3 people" belongs to the title.
    };
    if minute > 59 {
        return None;
    }
    let hour = match meridiem {
        None if hour < 24 => hour,
        Some(period) if (1..=12).contains(&hour) => hour % 12 + if period == "pm" { 12 } else { 0 },
        _ => return None,
    };
    Some((hour * 60 + minute, used))
}

fn unit_seconds(word: &str) -> Option<i64> {
    match word {
        "s" | "sec" | "secs" | "second" | "seconds" | "sek" | "sekund" | "sekundit" | "sekundi" => {
            Some(1)
        }
        "m" | "min" | "mins" | "minute" | "minutes" | "minut" | "minutit" | "minuti" => Some(60),
        "h" | "hr" | "hrs" | "hour" | "hours" | "tund" | "tundi" => Some(3600),
        _ => None,
    }
}

// Validate the whole attached token before applying the time limit. In
// "timer 1m 25h2x", the unknown unit makes "25h2x" part of the label.
fn attached_seconds(mut word: &str) -> Option<i64> {
    let mut seconds = 0_i64;
    loop {
        let digits = word.bytes().take_while(u8::is_ascii_digit).count();
        let (number, suffix) = word.split_at(digits);
        let count = i64::from(decimal(number, 6)?);
        let letters = suffix.bytes().take_while(u8::is_ascii_lowercase).count();
        let (unit, rest) = suffix.split_at(letters);
        seconds = seconds.saturating_add(count * unit_seconds(unit)?);
        if rest.is_empty() {
            return Some(seconds);
        }
        word = rest;
    }
}

fn duration(rest: &str) -> Option<(i32, i32)> {
    let mut words = rest.split(' ');
    let mut next = 1_usize;
    let mut total = 0_i64;
    while let Some(word) = words.next() {
        let seconds = if let Some(count) = decimal(word, 6) {
            let Some(unit) = words.next().and_then(unit_seconds) else {
                break;
            };
            next += 2;
            i64::from(count) * unit
        } else if let Some(seconds) = attached_seconds(word) {
            next += 1;
            seconds
        } else {
            break;
        };
        if seconds > 86_400 - total {
            return None;
        }
        total += seconds;
    }
    (total > 0).then_some((total as i32, i32::try_from(next).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Saturday at 10:00, matching QuickActionParserTest.
    fn check(text: &str, expected: [i32; 4]) {
        assert_eq!(parse(text, 6, 600), Some(expected), "{text}");
    }

    #[test]
    fn prefixes_include_the_boundary_and_keep_leading_spaces() {
        for &(keyword, _) in KEYWORDS {
            for (i, _) in keyword.char_indices().skip(1) {
                assert!(is_prefix(&keyword[..i]));
            }
            assert!(is_prefix(keyword));
            assert!(is_prefix(&format!("{keyword}x")));
        }
        for word in [
            "",
            " alarm 7am",
            "alarms",
            "ever",
            "timer+",
            "remind x",
            "äri",
        ] {
            assert!(!is_prefix(word), "{word}");
        }
    }

    #[test]
    fn clock_accepts_both_period_forms_and_counts_label_tokens() {
        check("alarm 12am", [1, 0, 0, 2]);
        check("alarm 12:15 pm lunch", [1, 735, 0, 3]);
        check("alarm at 07.05pm wake up", [1, 1145, 0, 3]);
        check("äratus kell 7", [1, 420, 0, 3]);
        check("äratus 23:59 trenn", [1, 1439, 0, 2]);
        check("alarm 3pm am", [1, 900, 0, 2]);
    }

    #[test]
    fn timer_counts_whole_tokens_and_observes_the_daily_limit() {
        check("timer 1h30m 2 seconds eggs", [2, 5402, 0, 4]);
        check("taimer 1 tund 30 minutit 5sek munad", [2, 5405, 0, 6]);
        check("timer 23h59m60s", [2, 86400, 0, 2]);
        check("timer 0h 000001 s", [2, 1, 0, 4]);
        check("timer 1m 25h2x", [2, 60, 0, 2]);
        check("timer 1m 2 apples", [2, 60, 0, 2]);
        check("timer 1s 9999999h", [2, 1, 0, 2]);
    }

    #[test]
    fn event_day_and_time_are_independent() {
        check("event 10:00 x", [3, 600, 1, 2]);
        check("event 10:01 x", [3, 601, 0, 2]);
        check("event today 1am x", [3, 60, 0, 3]);
        check("event tomorrow 3 people", [4, 0, 1, 2]);
        check("event today at 25:00", [4, 0, 0, 2]);
        check("kohtumine reedel kell 15 hambaarst", [3, 900, 6, 4]);
        check("sündmus laupäev sünnipäev", [4, 0, 7, 2]);
        check("event saturday meeting", [4, 0, 7, 2]);
        assert_eq!(parse("event monday x", 7, 1439), Some([4, 0, 1, 2]));
    }

    #[test]
    fn only_a_dated_reminder_is_an_event() {
        check("remind me at 5 pm call mum", [1, 1020, 0, 5]);
        check("remind me today 5am call mum", [3, 300, 0, 4]);
        check("tuleta meelde homme kell 9 helista emale", [3, 540, 1, 5]);
    }

    #[test]
    fn rejects_incomplete_commands_out_of_range_fields_and_app_names() {
        for query in [
            "",
            " alarm 07:30",
            "alarm",
            "alarmy 7am",
            "alarm 7",
            "alarm +7:30",
            "alarm 1:5",
            "alarm 0am",
            "alarm 13pm",
            "alarm 24:00",
            "alarm 07:60",
            "alarm 07:30pm!",
            "timer 1",
            "timer 0h",
            "timer 10x",
            "timer 24h1s",
            "timer 24h 1s",
            "timer 999999h",
            "timer 1h2",
            "timer 1h30x",
            "timer 9999999 s",
            "timer 3☕",
            "event friday",
            "event 3pm",
            "event 12 people",
            "event today 3pm",
            "remind me 5pm",
            "remind me tomorrow lunch",
            "remind me in 20 min",
            "tuleta meelde homme",
        ] {
            assert_eq!(parse(query, 6, 600), None, "{query}");
        }
        assert_eq!(parse("event sunday x", i32::MIN, 600), None);
        assert_eq!(parse("event 3pm x", 1, 1440), None);
    }

    #[test]
    fn long_attached_durations_are_validated_without_recursion() {
        check(&format!("timer {}1s", "0m".repeat(10_000)), [2, 1, 0, 2]);
        let huge = "999999h".repeat(10_000);
        assert_eq!(parse(&format!("timer {huge}"), 1, 0), None);
        check(&format!("timer 1s {huge}?"), [2, 1, 0, 2]);
    }
}
