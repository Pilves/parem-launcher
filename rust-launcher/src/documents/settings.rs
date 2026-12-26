//! The settings file: Prefs.exportToJson, Prefs.importFromJson and
//! SettingsImport. The JSON stays readable by the Kotlin app.
use crate::{import, preferences, prefs, prefs::Value};
use serde_json::{Map, Number, Value as Json};
use std::collections::BTreeMap;

const VERSION: &str = "__parem_export_version";
const TEXT_SIZE: &str = "TEXT_SIZE_SCALE";
const PLACE: &[&str] = &["WEATHER_LAT", "WEATHER_LNG", "WEATHER_CITY_NAME"];
// 2 MiB exceeds a ~1.18 MB stress export with 2,000 renamed or hidden apps and large folders.
pub(crate) const MAX_BYTES: usize = 2 * 1024 * 1024;

/// Registered types keep small JSON numbers from changing SharedPreferences types.
const LONG_KEYS: &[&str] = &[
    "FIRST_OPEN_TIME",
    "SCREEN_TIME_LAST_UPDATED",
    "LAUNCHER_RECREATE_TIMESTAMP",
    "WEATHER_LAST_FETCHED",
    "WEATHER_LAST_SUCCESS_MS",
    "CURRENCY_LAST_SUCCESS_MS",
    "CURRENCY_LAST_ATTEMPT_MS",
    "FOCUS_MODE_END_TIME",
    "FOCUS_SCHEDULE_SKIP_UNTIL",
    "OPEN_COUNTS_DAY",
];
const FLOAT_KEYS: &[&str] = &[TEXT_SIZE];

/// Device-specific keys, never exported and never replaced by an import.
/// prefs::device_key adds the keys that describe this phone's current state.
const EXCLUDED: &[&str] = &[
    "WIDGET_ID",
    "WIDGET_IDS",
    "WIDGET_SPACE_IDS",
    "WIDGET_BACKGROUNDS",
    "WIDGET_HEIGHTS",
    "WIDGET_PLACEMENT",
    "WIDGET_PROVIDERS",
    "CACHED_USAGE_STATS",
    "OPEN_COUNTS",
    "OPEN_COUNTS_DAY",
    "WEATHER_CACHED_TEMP",
    "WEATHER_LAST_FETCHED",
    "WEATHER_LAST_SUCCESS_MS",
    "CURRENCY_RATES",
    "CURRENCY_LAST_SUCCESS_MS",
    "CURRENCY_LAST_ATTEMPT_MS",
    "ONBOARDING_COMPLETE",
    "ONBOARDING_VERSION_SEEN",
    "PERIODIC_SELF_RECREATE_ENABLED",
    "LAUNCHER_RECREATE_TIMESTAMP",
];

/// What the Focus sheet locks while a session runs: importing them
/// mid-session would skip the end-early countdown.
const FOCUS_SESSION: &[&str] = &[
    "FOCUS_MODE_WHITELIST",
    "FOCUS_SCHEDULE",
    "FOCUS_SCHEDULE_ENABLED",
];

fn excluded(key: &str) -> bool {
    EXCLUDED.contains(&key) || prefs::device_key(key)
}

/// The file Kotlin wrote with toString(2). None if a Float is not finite,
/// which org.json refused too.
pub(crate) fn export(values: BTreeMap<String, Value>) -> Option<String> {
    let mut json = Map::new();
    json.insert(VERSION.into(), 1.into());
    for (key, value) in values.into_iter().filter(|(key, _)| !excluded(key)) {
        let value = match value {
            Value::Boolean(b) => Json::Bool(b),
            Value::Int(n) => n.into(),
            Value::Long(n) => n.into(),
            Value::String(s) => Json::String(s),
            Value::Float(f) => Json::Number(Number::from_f64(f64::from(f))?),
            Value::Strings(set) => set.into_iter().map(Json::String).collect(),
        };
        json.insert(key, value);
    }
    serde_json::to_string_pretty(&Json::Object(json)).ok()
}

/// SettingsImport.Input.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Invalid = 0,
    Boolean,
    Int,
    Long,
    Double,
    Text = 6,
    Strings,
}

/// Matches org.json on Android: an integer literal is an Integer, a Long, or
/// past Long a Double; anything with a fraction or exponent is a Double.
fn kind(value: &Json) -> (Kind, i64) {
    match value {
        Json::Bool(_) => (Kind::Boolean, 0),
        Json::String(_) => (Kind::Text, 0),
        Json::Number(n) => match n.as_i64() {
            Some(v) if i32::try_from(v).is_ok() => (Kind::Int, v),
            Some(v) => (Kind::Long, v),
            // Float.toRawBits, sign-extended as Kotlin's toLong did.
            None => (
                Kind::Double,
                i64::from((n.as_f64().unwrap_or(f64::NAN) as f32).to_bits() as i32),
            ),
        },
        Json::Array(items) if items.iter().all(Json::is_string) => (Kind::Strings, 0),
        _ => (Kind::Invalid, 0),
    }
}

/// SettingsImport.Conversion, in preferences.rs order.
const INVALID_TYPE: i32 = 0;
const INVALID_VALUE: i32 = 1;
const KEEP: i32 = 2;
const INT: i32 = 3;
const LONG: i32 = 4;
const FLOAT: i32 = 5;
const STRING_SET: i32 = 6;
const FOLDER: i32 = 7;

fn convert(plan: i32, value: Json) -> Option<Value> {
    Some(match plan {
        KEEP => match value {
            Json::Bool(b) => Value::Boolean(b),
            Json::String(s) => Value::String(s),
            Json::Number(n) => {
                let n = n.as_i64()?;
                i32::try_from(n).map_or(Value::Long(n), Value::Int)
            }
            _ => return None,
        },
        INT => Value::Int(i32::try_from(value.as_i64()?).ok()?),
        LONG => Value::Long(value.as_i64()?),
        FLOAT => Value::Float(match value.as_i64() {
            Some(n) => n as f32,
            None => value.as_f64()? as f32,
        }),
        STRING_SET => {
            let Json::Array(items) = value else {
                return None;
            };
            let strings = items.into_iter().map(|item| match item {
                Json::String(s) => Some(s),
                _ => None,
            });
            Value::Strings(strings.collect::<Option<_>>()?)
        }
        FOLDER => {
            let Json::String(text) = value else {
                return None;
            };
            // Escaped JSON is parsed again when Home loads the folders.
            if text.contains(['{', '[']) && import::scan(text.as_bytes()) != 0 {
                return None;
            }
            Value::String(text)
        }
        _ => return None,
    })
}

/// SettingsImport.validate: every type and domain is checked before
/// anything is written; one bad value rejects the file.
fn validate(values: Map<String, Json>) -> Option<BTreeMap<String, Value>> {
    let mut names = Vec::new();
    let mut metadata = Vec::with_capacity(values.len() * 3);
    for (key, value) in &values {
        let (kind, data) = kind(value);
        let mut tag = kind as i64;
        if LONG_KEYS.contains(&key.as_str()) {
            tag |= 8;
        }
        if FLOAT_KEYS.contains(&key.as_str()) {
            tag |= 16;
        }
        names.extend_from_slice(key.as_bytes());
        metadata.extend([key.len() as i64, tag, data]);
    }
    let plans = preferences::validate(&names, &metadata)?;
    let mut result = BTreeMap::new();
    for ((key, value), plan) in values.into_iter().zip(plans) {
        if plan == INVALID_TYPE || plan == INVALID_VALUE {
            return None;
        }
        result.insert(key, convert(plan, value)?);
    }
    Some(result)
}

/// The file as a JSON object: strict UTF-8 with bounded nesting.
fn object(bytes: &[u8]) -> Option<Map<String, Json>> {
    let text = std::str::from_utf8(bytes).ok()?;
    if import::scan(bytes) != 0 {
        return None;
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    // Like JSONObject(String), the first value is read and the rest ignored.
    let json = serde_json::Deserializer::from_str(text)
        .into_iter::<Json>()
        .next()?
        .ok()?;
    match json {
        Json::Object(values) => Some(values),
        _ => None,
    }
}

/// Whether a refused file comes from a later Parem with another format.
pub(crate) fn newer(bytes: &[u8]) -> bool {
    object(bytes)
        .and_then(|values| values.get(VERSION)?.as_i64())
        .is_some_and(|version| version > 1)
}

/// SettingsImport.readBounded plus Prefs.importFromJson's checks: the Parem
/// version marker, then every value. The caller reads at most MAX_BYTES.
pub(crate) fn parse(bytes: &[u8]) -> Option<BTreeMap<String, Value>> {
    let mut values = object(bytes)?;
    match values.remove(VERSION)? {
        Json::Number(n) if n.as_i64() == Some(1) => {}
        _ => return None,
    }
    validate(values)
}

/// The replacement file contents: the file's values, except that this
/// phone keeps its own device keys (and, during Focus, the session's keys),
/// and an older file without a text size keeps the current one. Weather that
/// is on here keeps its place when the file has none.
pub(crate) fn merge(
    current: BTreeMap<String, Value>,
    mut imported: BTreeMap<String, Value>,
    focus: bool,
) -> BTreeMap<String, Value> {
    let place = current.get("WEATHER_ENABLED") == Some(&Value::Boolean(true))
        && !imported.contains_key("WEATHER_LAT");
    let kept = |key: &str| {
        excluded(key) || (focus && FOCUS_SESSION.contains(&key)) || (place && PLACE.contains(&key))
    };
    imported.retain(|key, _| !kept(key));
    if !imported.contains_key(TEXT_SIZE) {
        let scale = match current.get(TEXT_SIZE) {
            Some(Value::Float(f)) => *f,
            _ => 1.0,
        };
        imported.insert(TEXT_SIZE.into(), Value::Float(scale));
    }
    imported.extend(current.into_iter().filter(|(key, _)| kept(key)));
    imported.insert("SCHEDULED_JOBS_STALE".into(), Value::Boolean(true));
    imported
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn file(body: &str) -> Option<BTreeMap<String, Value>> {
        parse(format!("{{\"__parem_export_version\":1{body}}}").as_bytes())
    }

    fn one(key: &str, json: &str) -> Option<Value> {
        file(&format!(",\"{key}\":{json}")).map(|mut v| v.remove(key).unwrap())
    }

    #[test]
    fn reads_the_released_v6_0_2_export() {
        let bytes = include_bytes!("../../tests/fixtures/v6.0.2-settings.json");
        let values = parse(bytes).unwrap();
        assert_eq!(values["FIRST_OPEN_TIME"], Value::Long(1794634769572));
        assert_eq!(values["DAILY_WALLPAPER"], Value::Boolean(true));
        assert_eq!(values["HIDDEN_APPS"], Value::Strings(BTreeSet::new()));
        assert_eq!(values["SEARCH_HINT_OPENS"], Value::Int(1));
        assert_eq!(
            values["DAILY_WALLPAPER_URL"],
            Value::String(
                "https://images.unsplash.com/photo-1700564666932-49f9af98d987?w=2000&q=99".into()
            )
        );
        assert!(!values.contains_key(VERSION));
    }

    #[test]
    fn validates_known_types_and_normalizes_numbers() {
        assert_eq!(one("APP_THEME", "2"), Some(Value::Int(2)));
        assert_eq!(one("FIRST_OPEN_TIME", "1000"), Some(Value::Long(1000)));
        assert_eq!(one("TEXT_SIZE_SCALE", "2"), Some(Value::Float(2.0)));
        assert_eq!(
            one("TEXT_SIZE_SCALE", "1.149999976158142"),
            Some(Value::Float(1.15))
        );
        assert_eq!(
            one("HIDDEN_APPS", r#"["app","app"]"#),
            Some(Value::Strings(["app".to_string()].into()))
        );
        assert_eq!(one("legacy", "2.25"), Some(Value::Float(2.25)));
        assert_eq!(
            one("unknownLong", "5000000000"),
            Some(Value::Long(5_000_000_000))
        );
        assert_eq!(one("unknownInt", "50"), Some(Value::Int(50)));
        assert_eq!(
            one("WIDGET_PLACEMENT", "2147483647"),
            Some(Value::Int(i32::MAX))
        );
        assert_eq!(
            one("FOLDER_DATA", r#""not JSON""#),
            Some(Value::String("not JSON".into()))
        );
        for (key, value) in [
            ("APP_THEME", r#""x""#),
            ("WEATHER_ENABLED", "1"),
            ("APP_URL_1", "false"),
            ("HIDDEN_APPS", r#"["app",3]"#),
            ("FIRST_OPEN_TIME", "1.5"),
            ("APP_THEME", "9223372036854775807"),
            ("legacy", "1e39"),
            ("legacy", r#"{"a":"b"}"#),
            ("legacy", "null"),
            ("HOME_APPS_NUM", "9"),
            ("FONT_CHOICE", "6"),
            ("TEXT_SIZE_SCALE", "0.59"),
            ("FIRST_OPEN_TIME", "-1"),
        ] {
            assert_eq!(one(key, value), None, "{key}={value}");
        }
    }

    #[test]
    fn rejects_bad_files_before_reading_values() {
        assert!(file("").unwrap().is_empty());
        assert_eq!(parse(b"{\"APP_THEME\":2}"), None);
        assert_eq!(parse(b"{\"__parem_export_version\":2}"), None);
        assert_eq!(parse(b"{\"__parem_export_version\":1.0}"), None);
        assert_eq!(parse(b"{\"__parem_export_version\":1"), None);
        assert_eq!(parse(b"[]"), None);
        let deep = format!(
            "{{\"__parem_export_version\":1,\"x\":{}{}}}",
            "[".repeat(100),
            "]".repeat(100)
        );
        assert_eq!(parse(deep.as_bytes()), None);
        assert_eq!(parse(b"{\"x\":/*\"*/1}"), None);
        assert_eq!(parse(&[b'{', 0xC3, 0x28, b'}']), None);
        assert_eq!(parse(&[b']', 0xED, 0xA0, 0x80]), None);
        let bom = "\u{feff}{\"__parem_export_version\":1,\"APP_THEME\":2}";
        assert_eq!(parse(bom.as_bytes()).unwrap()["APP_THEME"], Value::Int(2));
        assert_eq!(parse(format!("\u{feff}{bom}").as_bytes()), None);
        let folder = format!(",\"FOLDER_DATA\":\"{}\",\"APP_THEME\":2", "[".repeat(17));
        assert_eq!(file(&folder), None);
        let safe = r##","FOLDER_DATA":"{\"1\":{\"name\":\"[safe]\",\"apps\":[]}}""##;
        assert_eq!(
            file(safe).unwrap()["FOLDER_DATA"],
            Value::String(r#"{"1":{"name":"[safe]","apps":[]}}"#.into())
        );
    }

    #[test]
    fn only_a_higher_version_marker_means_a_newer_parem() {
        assert!(newer(b"{\"__parem_export_version\":2,\"x\":{\"new\":[1]}}"));
        for other in [
            &b"{\"__parem_export_version\":1,\"APP_THEME\":99}"[..],
            b"{\"__parem_export_version\":0}",
            b"{\"__parem_export_version\":\"2\"}",
            b"{\"version\":2}",
            b"{\"__parem_export_version\":2",
            b"[2]",
            b"",
        ] {
            assert!(!newer(other));
        }
    }

    #[test]
    fn export_round_trips_and_leaves_device_keys_out() {
        let mut values = BTreeMap::new();
        values.insert("TEXT_SIZE_SCALE".to_string(), Value::Float(1.15));
        values.insert("FIRST_OPEN_TIME".to_string(), Value::Long(7));
        values.insert("APP_THEME".to_string(), Value::Int(1));
        values.insert(
            "HIDDEN_APPS".to_string(),
            Value::Strings(["a|UserHandle{0}".to_string()].into()),
        );
        values.insert(
            "RENAME_x".to_string(),
            Value::String("Ünï \"quoted\"".into()),
        );
        values.insert("SWIPE_LEFT_ACTION".to_string(), Value::Int(10));
        values.insert("WIDGET_IDS".to_string(), Value::String("1".into()));
        values.insert(
            "WIDGET_BACKGROUNDS".to_string(),
            Value::String("1:dark".into()),
        );
        values.insert("WIDGET_SPACE_IDS".to_string(), Value::String("1".into()));
        values.insert("HOME_GUIDANCE_SWIPE".to_string(), Value::Boolean(false));
        values.insert("SEARCH_HINT_OPENS".to_string(), Value::Int(8));
        let text = export(values.clone()).unwrap();
        assert!(text.contains("\"__parem_export_version\": 1"));
        assert!(
            !text.contains("WIDGET_IDS")
                && !text.contains("WIDGET_SPACE_IDS")
                && !text.contains("WIDGET_BACKGROUNDS")
                && !text.contains("HOME_GUIDANCE")
                && !text.contains("SEARCH_HINT")
        );
        let back = parse(text.as_bytes()).unwrap();
        for key in [
            "TEXT_SIZE_SCALE",
            "FIRST_OPEN_TIME",
            "APP_THEME",
            "HIDDEN_APPS",
            "RENAME_x",
            "SWIPE_LEFT_ACTION",
        ] {
            assert_eq!(back[key], values[key], "{key}");
        }
        values.insert("bad".to_string(), Value::Float(f32::NAN));
        assert_eq!(export(values), None);
    }

    #[test]
    fn large_import_moves_the_validated_text_and_preserves_device_values() {
        let folder = format!(r#"{{"1":{{"name":"{}","apps":[]}}}}"#, "õ".repeat(300_000));
        let hidden = "a".repeat(200_000);
        let stored = "b".repeat(200_000);
        let original = BTreeMap::from([
            ("FOLDER_DATA".into(), Value::String(folder)),
            ("HIDDEN_APPS".into(), Value::Strings([hidden].into())),
        ]);
        let text = export(original.clone()).unwrap();
        let imported = parse(text.as_bytes()).unwrap();
        assert_eq!(imported, original);
        let device = BTreeMap::from([("WIDGET_PROVIDERS".into(), Value::String(stored))]);
        let text_ptr = |value: &Value| match value {
            Value::String(s) => s.as_ptr(),
            Value::Strings(set) => set.first().unwrap().as_ptr(),
            _ => panic!("expected text"),
        };
        let folder = text_ptr(&imported["FOLDER_DATA"]);
        let hidden = text_ptr(&imported["HIDDEN_APPS"]);
        let widgets = text_ptr(&device["WIDGET_PROVIDERS"]);
        let merged = merge(device, imported, false);
        assert_eq!(text_ptr(&merged["FOLDER_DATA"]), folder);
        assert_eq!(text_ptr(&merged["HIDDEN_APPS"]), hidden);
        assert_eq!(text_ptr(&merged["WIDGET_PROVIDERS"]), widgets);
    }

    #[test]
    fn device_workers_preserve_their_local_state_across_transfers() {
        let local = BTreeMap::from([
            ("GRAYSCALE_APPLIED".into(), Value::Boolean(true)),
            ("GRAYSCALE_PREV_MODE".into(), Value::Int(12)),
            (
                "RUST_WIDGET_PENDING".into(),
                Value::String("local provider".into()),
            ),
            ("RUST_WIDGET_RESULT".into(), Value::Boolean(false)),
        ]);
        assert_eq!(
            parse(export(local.clone()).unwrap().as_bytes()),
            Some(BTreeMap::new())
        );
        let mut foreign = local.clone();
        foreign.insert("GRAYSCALE_PREV_MODE".into(), Value::Int(0));
        foreign.insert("RUST_WIDGET_RESULT".into(), Value::Boolean(true));
        let merged = merge(local.clone(), foreign, false);
        for (key, value) in local {
            assert_eq!(merged[&key], value);
        }
    }

    #[test]
    fn network_switches_stay_with_the_phone() {
        let on = |daily_url: &str| {
            BTreeMap::from([
                ("WEATHER_ENABLED".to_string(), Value::Boolean(true)),
                ("DAILY_WALLPAPER".to_string(), Value::Boolean(true)),
                (
                    "DAILY_WALLPAPER_URL".to_string(),
                    Value::String(daily_url.into()),
                ),
                ("WEATHER_LAT".to_string(), Value::String("59.4".into())),
            ])
        };
        let text = export(on("https://images.unsplash.com/a")).unwrap();
        assert!(!text.contains("WEATHER_ENABLED") && !text.contains("DAILY_WALLPAPER"));
        assert!(parse(text.as_bytes()).unwrap().contains_key("WEATHER_LAT"));
        // An older export still carries the switches: they must not turn on.
        let merged = merge(BTreeMap::new(), on("https://images.unsplash.com/b"), false);
        for key in ["WEATHER_ENABLED", "DAILY_WALLPAPER", "DAILY_WALLPAPER_URL"] {
            assert!(!merged.contains_key(key), "{key}");
        }
        assert_eq!(merged["WEATHER_LAT"], Value::String("59.4".into()));
        let phone = on("https://images.unsplash.com/a");
        let merged = merge(phone.clone(), BTreeMap::new(), false);
        for key in ["WEATHER_ENABLED", "DAILY_WALLPAPER", "DAILY_WALLPAPER_URL"] {
            assert_eq!(merged[key], phone[key], "{key}");
        }
    }

    #[test]
    fn weather_that_is_on_keeps_a_place() {
        let place = |lat: &str, city: &str| {
            BTreeMap::from([
                ("WEATHER_LAT".to_string(), Value::String(lat.into())),
                ("WEATHER_LNG".to_string(), Value::String("24.7".into())),
                ("WEATHER_CITY_NAME".to_string(), Value::String(city.into())),
            ])
        };
        let phone = |on| {
            let mut values = place("59.4", "Tallinn");
            values.insert("WEATHER_ENABLED".into(), Value::Boolean(on));
            values
        };
        // A file from before the city was chosen has none.
        let merged = merge(phone(true), BTreeMap::new(), false);
        for key in PLACE {
            assert_eq!(merged[*key], phone(true)[*key], "{key}");
        }
        // Another place, or a phone with weather off, takes what the file says.
        let merged = merge(phone(true), place("56.9", "Riga"), false);
        assert_eq!(merged["WEATHER_CITY_NAME"], Value::String("Riga".into()));
        let merged = merge(phone(false), BTreeMap::new(), false);
        assert!(PLACE.iter().all(|key| !merged.contains_key(*key)));
    }

    #[test]
    fn import_keeps_device_state_text_size_and_a_running_focus_session() {
        let current: BTreeMap<String, Value> = [
            ("WIDGET_ID", Value::Int(-1)),
            ("WIDGET_BACKGROUNDS", Value::String("3:dark".into())),
            ("WIDGET_SPACE_IDS", Value::String("3,4".into())),
            ("HOME_GUIDANCE_SWIPE", Value::Boolean(false)),
            ("SEARCH_HINT_OPENS", Value::Int(8)),
            ("TEXT_SIZE_SCALE", Value::Float(1.3)),
            ("FOCUS_SCHEDULE_ENABLED", Value::Boolean(true)),
            (
                "FOCUS_MODE_WHITELIST",
                Value::String("example.allowed".into()),
            ),
            ("APP_THEME", Value::Int(2)),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        let imported = file(
            r#","WIDGET_ID":-2147483648,"WIDGET_SPACE_IDS":"1,2","WIDGET_BACKGROUNDS":"3:light",
               "HOME_GUIDANCE_SWIPE":true,"SEARCH_HINT_OPENS":0,
               "FOCUS_SCHEDULE_ENABLED":false,"FOCUS_MODE_WHITELIST":"","FIRST_OPEN":true"#,
        )
        .unwrap();
        let merged = merge(current.clone(), imported.clone(), true);
        assert_eq!(merged["WIDGET_ID"], Value::Int(-1));
        assert_eq!(merged["WIDGET_BACKGROUNDS"], Value::String("3:dark".into()));
        assert_eq!(merged["WIDGET_SPACE_IDS"], Value::String("3,4".into()));
        assert_eq!(merged["HOME_GUIDANCE_SWIPE"], Value::Boolean(false));
        assert_eq!(merged["SEARCH_HINT_OPENS"], Value::Int(8));
        assert_eq!(merged["TEXT_SIZE_SCALE"], Value::Float(1.3));
        assert_eq!(merged["FOCUS_SCHEDULE_ENABLED"], Value::Boolean(true));
        assert_eq!(merged["FIRST_OPEN"], Value::Boolean(true));
        assert_eq!(merged["SCHEDULED_JOBS_STALE"], Value::Boolean(true));
        assert!(!merged.contains_key("APP_THEME"));
        let merged = merge(current, imported, false);
        assert_eq!(merged["FOCUS_SCHEDULE_ENABLED"], Value::Boolean(false));
        assert_eq!(
            merge(BTreeMap::new(), BTreeMap::new(), false)["TEXT_SIZE_SCALE"],
            Value::Float(1.0)
        );
    }
}
