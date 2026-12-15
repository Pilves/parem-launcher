//! Import schema and parsers for launcher preferences. Android supplies only
//! key names, value kinds, numeric values and the registered Long/Float flags.
//! User text and sets stay in the original objects, including lone surrogates.

// Match SettingsImport.Input, plus the two flags on the same word.
const BOOLEAN: i64 = 1;
const INT: i64 = 2;
const LONG: i64 = 3;
const DOUBLE: i64 = 4;
const NUMBER: i64 = 5;
const TEXT: i64 = 6;
const STRINGS: i64 = 7;
const REGISTERED_LONG: i64 = 8;
const REGISTERED_FLOAT: i64 = 16;

// Match SettingsImport.Conversion. Rejections are reported in input order
// alongside any errors while scanning nested folder JSON on the caller.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Conversion {
    InvalidType,
    InvalidValue,
    Keep,
    Int,
    Long,
    Float,
    StringSet,
    Folder,
}

fn slot_key(key: &str) -> bool {
    let Some((field, slot)) = key.rsplit_once('_') else {
        return false;
    };
    matches!(slot.as_bytes(), [b'1'..=b'8'])
        && matches!(
            field,
            "APP_NAME" | "APP_PACKAGE" | "APP_ACTIVITY_CLASS_NAME" | "APP_USER" | "APP_URL"
        )
}

fn conversion(key: &str, tag: i64, data: i64) -> Conversion {
    use Conversion::*;
    let kind = tag & 7;
    let integer = matches!(kind, INT | LONG);
    let decimal = if integer {
        data as f32
    } else {
        f32::from_bits(data as u32)
    };
    let require = |valid, result| if valid { result } else { InvalidType };
    let plan = match key {
        "HOME_GUIDANCE_INITIALIZED"
        | "HOME_GUIDANCE_NEW_INSTALL"
        | "HOME_GUIDANCE_SWIPE"
        | "HOME_GUIDANCE_LONG_PRESS"
        | "FIRST_OPEN"
        | "LOCK_MODE"
        | "CRASH_REPORTS_ENABLED"
        | "OMNIBOX_HISTORY_ENABLED"
        | "AUTO_LAUNCH_SINGLE_MATCH"
        | "AUTO_SHOW_KEYBOARD"
        | "KEYBOARD_MESSAGE"
        | "DAILY_WALLPAPER"
        | "DIM_WALLPAPER"
        | "HOME_BOTTOM_ALIGNMENT"
        | "HOME_LAYOUT_LOCKED"
        | "STATUS_BAR"
        | "SWIPE_LEFT_ENABLED"
        | "SWIPE_RIGHT_ENABLED"
        | "BOLD_FONT"
        | "HIDE_SET_DEFAULT_LAUNCHER"
        | "SHOW_ICONS"
        | "APP_DRAWER_SORT_BY_USAGE"
        | "HIDDEN_APPS_UPDATED"
        | "CONTACT_SEARCH_ENABLED"
        | "WEATHER_ENABLED"
        | "FOCUS_SCHEDULE_ENABLED"
        | "GESTURE_LETTERS_ENABLED"
        | "GRAYSCALE_ON_FOCUS"
        | "GRAYSCALE_ON_LIMIT"
        | "LOCK_SERVICE_CONNECTED"
        | "LOCK_SERVICE_OFF_EXPLAINED"
        | "FOCUS_MODE_ENABLED"
        | "GRAYSCALE_MANUAL"
        | "GRAYSCALE_APPLIED"
        | "GRAYSCALE_SUPPRESSED"
        | "GRAYSCALE_LIMIT_OVERRIDE"
        | "GRAYSCALE_LEFT_SINCE_OVERRIDE"
        | "GRAYSCALE_PREV_ENABLED"
        | "GRAYSCALE_APP_FG"
        | "ONBOARDING_COMPLETE"
        | "PERIODIC_SELF_RECREATE_ENABLED" => require(kind == BOOLEAN, Keep),
        "HOME_APPS_NUM"
        | "HOME_ALIGNMENT"
        | "APP_LABEL_ALIGNMENT"
        | "DATE_TIME_VISIBILITY"
        | "APP_THEME"
        | "SWIPE_DOWN_ACTION"
        | "SWIPE_LEFT_ACTION"
        | "SWIPE_RIGHT_ACTION"
        | "THEME_SCHEDULE_MODE"
        | "DOUBLE_TAP_ACTION"
        | "WIDGET_ID"
        | "WIDGET_PLACEMENT"
        | "ONBOARDING_VERSION_SEEN"
        | "GRAYSCALE_PREV_MODE"
        | "SEARCH_HINT_OPENS"
        | "FONT_CHOICE" => require(integer && i32::try_from(data).is_ok(), Int),
        _ if tag & REGISTERED_LONG != 0 => require(integer, Long),
        _ if tag & REGISTERED_FLOAT != 0 => require(
            matches!(kind, INT | LONG | DOUBLE | NUMBER) && decimal.is_finite(),
            Float,
        ),
        "HIDDEN_APPS" => require(kind == STRINGS, StringSet),
        "FOLDER_DATA" => require(kind == TEXT, Folder),
        "DAILY_WALLPAPER_URL"
        | "ICON_PACK_PACKAGE"
        | "APP_NAME_SWIPE_LEFT"
        | "APP_NAME_SWIPE_RIGHT"
        | "APP_PACKAGE_SWIPE_LEFT"
        | "APP_PACKAGE_SWIPE_RIGHT"
        | "APP_ACTIVITY_CLASS_NAME_SWIPE_LEFT"
        | "APP_ACTIVITY_CLASS_NAME_SWIPE_RIGHT"
        | "APP_USER_SWIPE_LEFT"
        | "APP_USER_SWIPE_RIGHT"
        | "CLOCK_APP_PACKAGE"
        | "CLOCK_APP_USER"
        | "CLOCK_APP_CLASS_NAME"
        | "CALENDAR_APP_PACKAGE"
        | "CALENDAR_APP_USER"
        | "CALENDAR_APP_CLASS_NAME"
        | "BAD_HABIT_APPS"
        | "MINDFUL_PAUSE_APPS"
        | "FOCUS_MODE_WHITELIST"
        | "FOCUS_SCHEDULE"
        | "GESTURE_LETTER_MAPPINGS"
        | "WEATHER_LAT"
        | "WEATHER_LNG"
        | "WEATHER_CITY_NAME"
        | "THEME_LIGHT_TIME"
        | "THEME_DARK_TIME"
        | "DOUBLE_TAP_APP_PACKAGE"
        | "DOUBLE_TAP_APP_ACTIVITY"
        | "DOUBLE_TAP_APP_USER"
        | "GRAYSCALE_APPS"
        | "QUIET_NOTIF_ALLOWED"
        | "WIDGET_IDS"
        | "WIDGET_HEIGHTS"
        | "WIDGET_PROVIDERS"
        | "CACHED_USAGE_STATS"
        | "OPEN_COUNTS"
        | "WEATHER_CACHED_TEMP"
        | "CURRENCY_RATES" => require(kind == TEXT, Keep),
        _ if slot_key(key) || key.starts_with("RENAME_") => require(kind == TEXT, Keep),
        // Old exports can contain unknown keys. Never admit nested objects.
        _ => match kind {
            BOOLEAN | TEXT | INT | LONG => Keep,
            DOUBLE if decimal.is_finite() => Float,
            STRINGS => StringSet,
            _ => InvalidType,
        },
    };
    if plan == InvalidType {
        return plan;
    }
    let valid = match key {
        "HOME_APPS_NUM" => (0..=8).contains(&data),
        // START, END, CENTER and legacy absolute LEFT and RIGHT.
        "HOME_ALIGNMENT" | "APP_LABEL_ALIGNMENT" => {
            matches!(data, 0x800003 | 0x800005 | 17 | 3 | 5)
        }
        "DATE_TIME_VISIBILITY" | "THEME_SCHEDULE_MODE" => (0..=2).contains(&data),
        "APP_THEME" => matches!(data, -100 | -1..=3),
        "SWIPE_DOWN_ACTION" => (1..=2).contains(&data),
        "SWIPE_LEFT_ACTION" | "SWIPE_RIGHT_ACTION" => (-1..=9).contains(&data),
        "DOUBLE_TAP_ACTION" => (0..=9).contains(&data),
        "FONT_CHOICE" => (0..=5).contains(&data),
        // Keep the full scale range accepted in pre-6.0 backups.
        "TEXT_SIZE_SCALE" => plan == Float && (0.6..=2.0).contains(&decimal),
        "FIRST_OPEN_TIME" | "SCREEN_TIME_LAST_UPDATED" | "LAUNCHER_RECREATE_TIMESTAMP" => {
            (plan == Long || (plan == Keep && kind == LONG)) && data >= 0
        }
        _ => true,
    };
    if valid { plan } else { InvalidValue }
}

/// One record per preference: byte count of the key, type and flags, and
/// either the integer value or the raw bits of the target float.
pub(crate) fn validate(mut names: &[u8], metadata: &[i64]) -> Option<Vec<i32>> {
    let (records, tail) = metadata.as_chunks::<3>();
    if !tail.is_empty() {
        return None;
    }
    let mut plans = Vec::with_capacity(records.len());
    for &[len, tag, data] in records {
        let (key, rest) = names.split_at_checked(usize::try_from(len).ok()?)?;
        let key = std::str::from_utf8(key).ok()?;
        plans.push(conversion(key, tag, data) as i32);
        names = rest;
    }
    names.is_empty().then_some(plans)
}

// Kotlin Char.isWhitespace includes the four ASCII record separators and
// excludes NEL. Parsing code units keeps offsets valid in the original String.
pub(crate) fn whitespace(unit: u16) -> bool {
    matches!(unit, 9..=13 | 28..=32 | 0xa0 | 0x1680 | 0x2000..=0x200a | 0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000)
}

/// Four UTF-16 offsets per key/value pair. Reject a missing key *before*
/// trimming, as the widget and usage-cache readers have always done.
pub(crate) fn pairs(raw: &[u16], separator: u16, trim: bool) -> Vec<i32> {
    let bounds = |mut start: usize, mut end: usize| {
        if trim {
            while start < end && whitespace(raw[start]) {
                start += 1;
            }
            while start < end && whitespace(raw[end - 1]) {
                end -= 1;
            }
        }
        [start as i32, end as i32]
    };
    let mut result = Vec::new();
    let mut start = 0;
    for entry in raw.split(|&c| c == b',' as u16) {
        let end = start + entry.len();
        if let Some(i) = entry
            .iter()
            .position(|&c| c == separator)
            .filter(|&i| i > 0)
        {
            result.extend(bounds(start, start + i));
            result.extend(bounds(start + i + 1, end));
        }
        start = end + 1;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{Conversion::*, *};

    #[test]
    fn only_exact_slot_keys_require_text() {
        for field in ["NAME", "PACKAGE", "ACTIVITY_CLASS_NAME", "USER", "URL"] {
            for id in ["1", "8"] {
                assert_eq!(
                    conversion(&format!("APP_{field}_{id}"), INT, 1),
                    InvalidType
                );
            }
        }
        for key in [
            "APP_NAME_0",
            "APP_NAME_9",
            "APP_NAME_01",
            "APP_NAME_1\0",
            "APP_İ_1",
        ] {
            assert_eq!(conversion(key, INT, 1), Keep);
        }
        assert_eq!(conversion("RENAME_🦀", BOOLEAN, 0), InvalidType);
    }

    #[test]
    fn registered_numbers_are_checked_after_coercion() {
        assert_eq!(conversion("CUSTOM", LONG | REGISTERED_FLOAT, 5), Float);
        assert_eq!(conversion("APP_THEME", LONG | REGISTERED_LONG, 2), Int);
        assert_eq!(
            conversion("FIRST_OPEN_TIME", INT | REGISTERED_LONG, -1),
            InvalidValue
        );
        assert_eq!(conversion("APP_THEME", LONG, i64::MAX), InvalidType);
        assert_eq!(conversion("APP_THEME", LONG, 4), InvalidValue);
        assert_eq!(
            conversion(
                "TEXT_SIZE_SCALE",
                DOUBLE | REGISTERED_FLOAT,
                0.6f32.to_bits() as i64
            ),
            Float
        );
        assert_eq!(
            conversion("legacy", DOUBLE, f32::INFINITY.to_bits() as i64),
            InvalidType
        );
        assert_eq!(conversion("unknown", NUMBER, 1), InvalidType);
    }

    #[test]
    fn no_partial_plan_for_truncated_or_oversized_records() {
        let name = "HIDDEN_APPS".as_bytes();
        for metadata in [
            &[11, STRINGS][..],
            &[11, STRINGS, 0, 0],
            &[12, STRINGS, 0],
            &[10, STRINGS, 0],
            &[-1, STRINGS, 0],
        ] {
            assert_eq!(validate(name, metadata), None);
        }
        assert_eq!(
            validate(name, &[11, STRINGS, 0]),
            Some(vec![StringSet as i32])
        );
        assert_eq!(validate(&[0xff], &[1, TEXT, 0]), None);
        assert_eq!(
            validate(b"a\0bAPP_THEME", &[3, BOOLEAN, 0, 9, LONG, 1]),
            Some(vec![Keep as i32, Int as i32])
        );
    }

    #[test]
    fn comma_pairs_keep_offsets_in_utf16() {
        let raw: Vec<_> = " 🦀 : x:y ,,\u{2002}:,:bad".encode_utf16().collect();
        assert_eq!(pairs(&raw, b':' as u16, true), [1, 3, 6, 9, 13, 13, 14, 14]);
        assert_eq!(
            pairs(&raw, b':' as u16, false),
            [0, 4, 5, 10, 12, 13, 14, 14]
        );
        assert_eq!(pairs(&[0xd800, 0, 0xdfff], 0, true), [0, 1, 2, 3]);
        assert!(pairs(&raw, b',' as u16, true).is_empty());
    }
}
