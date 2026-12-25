//! Open-Meteo weather and place search, ported from WeatherManager,
//! WeatherPrivacy, WeatherStaleness and WeatherSettingsDialog.
use super::{http, theme};
use crate::{MATCH, Result, Ui, WRAP, now_ms, preferences, wellbeing};
use serde_json::Value;

const ENABLED: &str = "WEATHER_ENABLED";
const LAT: &str = "WEATHER_LAT";
const LNG: &str = "WEATHER_LNG";
const CITY: &str = "WEATHER_CITY_NAME";
const CACHED: &str = "WEATHER_CACHED_TEMP";
const FETCHED: &str = "WEATHER_LAST_FETCHED";
// Moves only on success; staleness is measured from it.
const SUCCESS: &str = "WEATHER_LAST_SUCCESS_MS";

const HOUR_MS: i64 = 60 * 60 * 1000;
const THROTTLE_MS: i64 = 30 * 60 * 1000;
const RETRY_AFTER_MS: i64 = 10 * 60 * 1000;
// The United States with its territories and associated states, and the
// other countries that give the weather in Fahrenheit.
const FAHRENHEIT: &[&str] = &[
    "AS", "BS", "BZ", "FM", "GU", "KY", "LR", "MH", "MP", "PR", "PW", "US", "VI",
];
// A forecast is under 1 KB, ten places with postcodes tens of KB.
const MAX_BYTES: usize = 256 * 1024;

// View ids of the weather sheet.
const SEARCH: i32 = 6101;
const STATUS: i32 = 6102;
const RESULTS: i32 = 6103;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct City {
    pub name: String,
    pub country: String,
    pub admin1: String,
    pub latitude: f64,
    pub longitude: f64,
}

impl City {
    pub(crate) fn display_name(&self) -> String {
        let mut text = self.name.clone();
        for part in [&self.admin1, &self.country] {
            if !part.is_empty() {
                text.push_str(", ");
                text.push_str(part);
            }
        }
        text
    }
}

/// A timestamp in the future, from a clock set back since, counts as due.
fn due(now: i64, last: i64, interval: i64) -> bool {
    !(0..interval).contains(&now.wrapping_sub(last))
}

/// LocaleList.toLanguageTags: the phone's languages in the user's order, with
/// a language chosen only for Parem in front. The list in the resources would
/// move the first translated language up instead. Empty on any failure.
fn language_tags(env: &mut jni::JNIEnv) -> String {
    let tags = env.with_local_frame(4, |env| -> Result<String> {
        let list = env
            .call_static_method(
                "android/os/LocaleList",
                "getDefault",
                "()Landroid/os/LocaleList;",
                &[],
            )?
            .l()?;
        let tags = env
            .call_method(&list, "toLanguageTags", "()Ljava/lang/String;", &[])?
            .l()?;
        crate::bridge::to_string(env, &tags)
    });
    http::clear(env);
    tags.unwrap_or_default()
}

/// The first language, or English. Tags already have he where Java says iw.
fn language(tags: &str) -> &str {
    match tags.split(['-', ',']).next() {
        None | Some("" | "und") => "en",
        Some(code) => code,
    }
}

/// The region of a tag such as en-US, zh-Hans-CN or es-419.
fn region(tag: &str) -> Option<&str> {
    tag.split('-').skip(1).find(|part| {
        (part.len() == 2 && part.bytes().all(|b| b.is_ascii_uppercase()))
            || (part.len() == 3 && part.bytes().all(|b| b.is_ascii_digit()))
    })
}

fn uses_fahrenheit(tags: &str) -> bool {
    // The unit picked in Android 14's regional preferences wins over the region.
    if let Some((_, unit)) = tags.split(',').find_map(|tag| tag.split_once("-mu-")) {
        return unit.starts_with("fahrenhe");
    }
    tags.split(',')
        .find_map(region)
        .is_some_and(|region| FAHRENHEIT.contains(&region))
}

/// The saved reading in Celsius. Versions before 7.2.0 saved it rounded, as "3°".
fn saved_temperature(text: &str) -> Option<f64> {
    let celsius: f64 = text.trim_end_matches('\u{00B0}').parse().ok()?;
    celsius.is_finite().then_some(celsius)
}

/// Kotlin roundToInt: half up, saturating.
fn format_temperature(celsius: f64, fahrenheit: bool) -> String {
    let (degrees, unit) = if fahrenheit {
        (celsius * 1.8 + 32.0, "F")
    } else {
        (celsius, "")
    };
    let floor = degrees.floor();
    let rounded = if degrees - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    };
    format!("{}\u{00B0}{unit}", rounded as i32)
}

/// BigDecimal.valueOf(x).toPlainString() for the shared 0.05° rounding.
fn round_for_request(coordinate: f64) -> Option<String> {
    if !coordinate.is_finite() {
        return None;
    }
    wellbeing::weather_coordinate(&format!("{coordinate}"))
}

fn forecast_url(lat: f64, lng: f64) -> Option<String> {
    let lat = round_for_request(lat.clamp(-84.0, 84.0))?;
    let lng = round_for_request(lng)?;
    Some(format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lng}&current_weather=true"
    ))
}

/// Kotlin trim(): Unicode whitespace at both ends.
fn trim(text: &str) -> &str {
    let white = |c: char| u16::try_from(u32::from(c)).is_ok_and(preferences::whitespace);
    text.trim_matches(white)
}

/// Open-Meteo matches names in the given language and the local one.
fn search_url(query: &str, language: &str) -> String {
    format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=10&language={language}&format=json",
        crate::omnibox::encode(trim(query))
    )
}

/// Open-Meteo matches two characters only against a complete name, and in
/// Japanese it lists most cities with their suffix: 大阪市 but not 大阪.
fn japanese_city(query: &str, language: &str) -> Option<String> {
    let query = trim(query);
    if language != "ja" || query.chars().count() != 2 {
        return None;
    }
    let suffix = if query == "東京" { '都' } else { '市' };
    Some(format!("{query}{suffix}"))
}

/// JSONObject.getDouble also reads a numeric string.
fn number(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn parse_forecast(body: &str) -> Option<f64> {
    let json: Value = serde_json::from_str(body).ok()?;
    let temperature = number(json.get("current_weather")?.as_object()?.get("temperature"))?;
    temperature.is_finite().then_some(temperature)
}

/// None when the reply is not a search result; an empty list when it found nothing.
fn parse_cities(body: &str) -> Option<Vec<City>> {
    let json: Value = serde_json::from_str(body).ok()?;
    let Some(results) = json.as_object()?.get("results") else {
        return Some(Vec::new());
    };
    let text = |o: &serde_json::Map<String, Value>, key: &str| match o.get(key) {
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    };
    results
        .as_array()?
        .iter()
        .map(|item| {
            let o = item.as_object()?;
            Some(City {
                name: text(o, "name"),
                country: text(o, "country"),
                admin1: text(o, "admin1"),
                latitude: number(o.get("latitude")).unwrap_or(0.0),
                longitude: number(o.get("longitude")).unwrap_or(0.0),
            })
        })
        .collect()
}

/// Java's Double.toString, which the stored place has always used.
fn java_double(value: f64) -> String {
    let magnitude = value.abs();
    if value == 0.0 || (1e-3..1e7).contains(&magnitude) {
        return format!("{value:?}");
    }
    let sci = format!("{value:e}");
    let (mantissa, exponent) = sci.split_once('e').unwrap_or((&sci, "0"));
    let dot = if mantissa.contains('.') { "" } else { ".0" };
    format!("{mantissa}{dot}E{exponent}")
}

/// The fetch, on a worker. Some(Celsius) on success, None on failure.
fn fetch(env: &mut jni::JNIEnv, lat: f64, lng: f64) -> Option<f64> {
    let url = forecast_url(lat, lng)?;
    parse_forecast(&http::text(env, &url, MAX_BYTES, 15_000)?)
}

fn search(env: &mut jni::JNIEnv, query: &str) -> Option<Vec<City>> {
    if trim(query).is_empty() {
        return Some(Vec::new());
    }
    let tags = language_tags(env);
    let language = language(&tags);
    let mut ask = |name: &str| {
        let url = search_url(name, language);
        parse_cities(&http::text(env, &url, MAX_BYTES, 10_000)?)
    };
    if let Some(name) = japanese_city(query, language) {
        let cities = ask(&name)?;
        if !cities.is_empty() {
            return Some(cities);
        }
    }
    ask(query)
}

/// What home shows: the reading, and whether it is dimmed as stale. None when
/// there is none or it is older than a day.
pub(crate) fn reading(ui: &mut Ui) -> Option<(String, bool)> {
    if !ui.boolean(ENABLED, false) {
        return None;
    }
    let celsius = saved_temperature(&ui.string(CACHED))?;
    let level = if ui.has(SUCCESS) {
        wellbeing::weather_level(now_ms().wrapping_sub(ui.long(SUCCESS, 0)))
    } else {
        1
    };
    if level == 2 {
        return None;
    }
    let fahrenheit = uses_fahrenheit(&language_tags(ui.env));
    Some((format_temperature(celsius, fahrenheit), level == 1))
}

fn accepts_reply(
    current: Option<(f64, f64)>,
    request: (f64, f64),
    checked: i64,
    sent: i64,
) -> bool {
    checked == sent && current == Some(request)
}

impl Ui<'_, '_> {
    /// A disabled place may still be stored for local sunrise calculations.
    pub(crate) fn forecast_place(&self) -> Option<(f64, f64)> {
        if !self.boolean(ENABLED, false) {
            return None;
        }
        Some((
            self.string(LAT).parse().ok()?,
            self.string(LNG).parse().ok()?,
        ))
    }

    /// The reading and both throttle timestamps belong to a single place.
    /// Keep a disabled place only while the sunrise theme still needs it.
    pub(crate) fn reset_weather(&mut self) -> Result {
        self.state.network.weather_checked = 0;
        let sunrise = self.int("THEME_SCHEDULE_MODE", theme::MANUAL) == theme::SUNRISE_SUNSET;
        let place: &[&str] = if self.boolean(ENABLED, false) || sunrise {
            &[]
        } else {
            &[LAT, LNG, CITY]
        };
        for key in place.iter().chain(&[CACHED, FETCHED, SUCCESS]) {
            if self.has(key) {
                self.remove(key)?;
            }
        }
        Ok(())
    }

    /// MainViewModel.getWeather, on every home resume.
    pub(crate) fn refresh_weather(&mut self) -> Result {
        if !self.boolean(ENABLED, false) {
            return self.reset_weather();
        }
        // A hidden date line has no forecast consumer. Leave both clocks
        // untouched so showing the line can fetch immediately.
        if !crate::home::date_visible(self) {
            return Ok(());
        }
        let now = now_ms();
        if !due(now, self.state.network.weather_checked, THROTTLE_MS)
            || !due(now, self.long(FETCHED, 0), HOUR_MS)
        {
            return Ok(());
        }
        // A missing or unreadable place is no attempt, so no retry stamp either.
        let Some((lat, lng)) = self.forecast_place() else {
            return Ok(());
        };
        self.state.network.weather_checked = now;
        // Activity scope: Kotlin stored the reading even when home had gone.
        self.persistent(|ui| {
            ui.background_work(
                move |env, _| Ok(fetch(env, lat, lng)),
                move |ui, reading| {
                    if !accepts_reply(
                        ui.forecast_place(),
                        (lat, lng),
                        ui.state.network.weather_checked,
                        now,
                    ) {
                        return Ok(());
                    }
                    match reading {
                        Some(celsius) => {
                            use crate::prefs::Value as Pref;
                            ui.set_group([
                                (CACHED, Pref::String(celsius.to_string())),
                                (FETCHED, Pref::Long(now)),
                                (SUCCESS, Pref::Long(now)),
                            ])?;
                        }
                        // Retry in ten minutes, not an hour. The request is
                        // over, so only that stamp may hold the next one back.
                        None => {
                            ui.set_long(FETCHED, now - HOUR_MS + RETRY_AFTER_MS)?;
                            ui.state.network.weather_checked = 0;
                        }
                    }
                    if ui.state.page == crate::Page::Home {
                        crate::home::update_weather(ui)?;
                    }
                    Ok(())
                },
            )
        })
    }

    /// The Appearance weather row's value.
    pub(crate) fn weather_summary(&mut self) -> String {
        if !self.boolean(ENABLED, false) {
            return self.s("off");
        }
        let city = self.string(CITY);
        if city.is_empty() { self.s("on") } else { city }
    }

    /// The weather row: turns weather off, or opens the place search.
    pub(crate) fn weather(&mut self) -> Result {
        if self.boolean(ENABLED, false) {
            return self.sheet(|ui, sheet| {
                crate::home::option(ui, sheet, "menu_change_city", |ui| ui.weather_sheet())?;
                crate::home::option(ui, sheet, "menu_off", |ui| {
                    ui.set_boolean(ENABLED, false)?;
                    ui.reset_weather()?;
                    ui.refresh()
                })
            });
        }
        self.weather_sheet()
    }

    fn weather_sheet(&mut self) -> Result {
        let title = self.s("weather_settings");
        let disclosure = self.s("weather_disclosure");
        let credit = self.s("weather_credit");
        let city = self.string(CITY);
        let current = (!city.is_empty()).then(|| self.s("current_city").replace("%s", &city));
        let hint = self.s("search_city");
        self.sheet(|ui, sheet| {
            sheet.title(ui, &title)?;
            sheet.message(ui, &disclosure)?;
            sheet.message(ui, &credit)?;
            let content = ui.column()?;
            if let Some(current) = current {
                let label = ui.text(&current, 14.0)?;
                let muted = ui.state.muted;
                ui.color(&label, muted)?;
                ui.add(&content, &label, MATCH, WRAP)?;
            }
            let edit = ui.edit(&hint, "")?;
            ui.env
                .call_method(&edit, "setInputType", "(I)V", &[1.into()])?;
            ui.set_id(&edit, SEARCH)?;
            ui.add(&content, &edit, MATCH, WRAP)?;
            let status = ui.text("", 14.0)?;
            ui.set_id(&status, STATUS)?;
            visible(ui, &status, false)?;
            ui.add(&content, &status, MATCH, WRAP)?;
            let list = ui.column()?;
            ui.set_id(&list, RESULTS)?;
            let scroll = ui.scroll(&list)?;
            let height = ui.dp(250);
            ui.add(&content, &scroll, MATCH, height)?;
            sheet.view(ui, &content)?;
            ui.on_change(&edit, |ui, text| ui.search_changed(text))
        })
    }

    /// A search 300 ms after the last keystroke; a newer one supersedes it.
    fn search_changed(&mut self, query: String) -> Result {
        self.state.network.search = self.state.network.search.wrapping_add(1);
        let generation = self.state.network.search;
        if query.encode_utf16().count() < 2 {
            self.show_cities(&[])?;
            return self.status(None);
        }
        let searching = self.s("searching");
        self.status(Some(&searching))?;
        self.after(300, move |ui| {
            if ui.state.network.search != generation {
                return Ok(());
            }
            let query = query.clone();
            ui.background_work(
                move |env, _| Ok(search(env, &query)),
                move |ui, cities| {
                    if ui.state.network.search != generation || ui.find(RESULTS)?.is_null() {
                        return Ok(());
                    }
                    let found = cities.as_deref().unwrap_or_default();
                    ui.show_cities(found)?;
                    match cities {
                        None => {
                            let text = ui.s("weather_search_failed");
                            ui.status(Some(&text))
                        }
                        Some(list) if list.is_empty() => {
                            let text = ui.s("no_results");
                            ui.status(Some(&text))
                        }
                        Some(_) => ui.status(None),
                    }
                },
            )
        })
    }

    fn status(&mut self, text: Option<&str>) -> Result {
        let view = self.find(STATUS)?;
        if view.is_null() {
            return Ok(());
        }
        if let Some(text) = text {
            self.set_text(&view, text)?;
        }
        visible(self, &view, text.is_some())
    }

    fn show_cities(&mut self, cities: &[City]) -> Result {
        let list = self.find(RESULTS)?;
        if list.is_null() {
            return Ok(());
        }
        self.clear(&list)?;
        let (fg, muted) = (self.state.fg, self.state.muted);
        self.rows(|ui| {
            for city in cities {
                let row = ui.column()?;
                ui.pad(&row, 8, 10, 8, 10)?;
                let min = ui.dp(48);
                ui.env
                    .call_method(&row, "setMinimumHeight", "(I)V", &[min.into()])?;
                let name = ui.text(&city.name, 16.0)?;
                ui.color(&name, fg)?;
                ui.add(&row, &name, MATCH, WRAP)?;
                let display = city.display_name();
                let detail = display.strip_prefix(city.name.as_str()).unwrap_or(&display);
                let detail = detail.strip_prefix(", ").unwrap_or(detail);
                if !detail.is_empty() {
                    let text = ui.text(detail, 14.0)?;
                    ui.color(&text, muted)?;
                    ui.add(&row, &text, MATCH, WRAP)?;
                }
                ui.add(&list, &row, MATCH, WRAP)?;
                let city = city.clone();
                ui.on_click(&row, move |ui| ui.choose_city(&city))?;
                ui.env.delete_local_ref(row)?;
            }
            Ok(())
        })
    }

    fn choose_city(&mut self, city: &City) -> Result {
        self.set_string(LAT, &java_double(city.latitude))?;
        self.set_string(LNG, &java_double(city.longitude))?;
        self.set_string(CITY, &city.display_name())?;
        self.set_boolean(ENABLED, true)?;
        self.reset_weather()?;
        self.refresh()
    }
}

fn visible(ui: &mut Ui, view: &crate::Obj, shown: bool) -> Result {
    let value = if shown { 0 } else { 8 };
    ui.env
        .call_method(view, "setVisibility", "(I)V", &[value.into()])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_changed_and_superseded_forecasts_cannot_restore_old_data() {
        let city = (59.43, 24.75);
        assert!(accepts_reply(Some(city), city, 42, 42));
        assert!(!accepts_reply(None, city, 42, 42));
        assert!(!accepts_reply(Some((58.38, 26.72)), city, 42, 42));
        assert!(!accepts_reply(Some(city), city, 0, 42));
        assert!(!accepts_reply(Some(city), city, 43, 42));
    }

    #[test]
    fn requests_round_the_place_like_weather_privacy() {
        assert_eq!(round_for_request(59.43696).as_deref(), Some("59.45"));
        assert_eq!(round_for_request(24.75353).as_deref(), Some("24.75"));
        assert_eq!(round_for_request(58.38062).as_deref(), Some("58.40"));
        assert_eq!(round_for_request(59.431), round_for_request(59.469));
        assert_eq!(round_for_request(-33.86785).as_deref(), Some("-33.85"));
        assert_eq!(round_for_request(10.0).as_deref(), Some("10.00"));
        assert_eq!(
            round_for_request(12.025_f64.next_down()).as_deref(),
            Some("12.00")
        );
        assert_eq!(round_for_request(12.025).as_deref(), Some("12.05"));
        assert_eq!(round_for_request(-12.025).as_deref(), Some("-12.05"));
        assert_eq!(round_for_request(99.975).as_deref(), Some("100.00"));
        assert_eq!(round_for_request(-179.975).as_deref(), Some("-180.00"));
        assert_eq!(round_for_request(-0.0).as_deref(), Some("0.00"));
        assert_eq!(round_for_request(0.00001).as_deref(), Some("0.00"));
        assert_eq!(round_for_request(-0.00001).as_deref(), Some("0.00"));
        assert_eq!(round_for_request(179.96).as_deref(), Some("179.95"));
        assert_eq!(round_for_request(f64::NAN), None);
        assert_eq!(
            forecast_url(90.0, 24.75353).as_deref(),
            Some(
                "https://api.open-meteo.com/v1/forecast?latitude=84.00&longitude=24.75&current_weather=true"
            )
        );
        assert_eq!(
            forecast_url(-90.0, 0.0)
                .as_deref()
                .map(|u| u.contains("latitude=-84.00")),
            Some(true)
        );
        assert_eq!(
            forecast_url(83.96, 0.0)
                .as_deref()
                .map(|u| u.contains("latitude=83.95")),
            Some(true)
        );
        assert_eq!(forecast_url(10.0, f64::INFINITY), None);
    }

    #[test]
    fn forecast_replies_and_rounding() {
        // From the reply through the saved text to Home, as the app does it.
        let shown = |temperature: &str| {
            let body = format!(r#"{{"current_weather":{{"temperature":{temperature}}}}}"#);
            let saved = parse_forecast(&body).unwrap().to_string();
            format_temperature(saved_temperature(&saved).unwrap(), false)
        };
        for (temperature, text) in [
            ("2.9", "3°"),
            ("-1.9", "-2°"),
            ("-2.5", "-2°"),
            ("0.49999999999999994", "0°"),
            (r#""4.5""#, "5°"),
        ] {
            assert_eq!(shown(temperature), text);
        }
        for bad in [
            "",
            "[]",
            "{}",
            r#"{"current_weather":3}"#,
            r#"{"current_weather":{"temperature":null}}"#,
        ] {
            assert_eq!(parse_forecast(bad), None, "{bad}");
        }
    }

    #[test]
    fn regions_that_use_fahrenheit_see_it_with_its_letter() {
        assert_eq!(format_temperature(3.0, true), "37°F");
        assert_eq!(format_temperature(22.2, true), "72°F");
        assert_eq!(format_temperature(-40.0, true), "-40°F");
        for tags in [
            "en-US",
            "es-US,en-US",
            "de,en-US",
            "en-PR",
            "en-GB-u-mu-fahrenhe",
        ] {
            assert!(uses_fahrenheit(tags), "{tags}");
        }
        for tags in [
            "",
            "und",
            "en",
            "en-GB,en-US",
            "fi-FI,en-US",
            "es-419,en-US",
            "zh-Hans-CN,en-US",
            "en-MU,en-US",
            "en-US-u-fw-mon-mu-celsius",
            "de,en-US-u-mu-celsius",
        ] {
            assert!(!uses_fahrenheit(tags), "{tags}");
        }
    }

    #[test]
    fn a_reading_saved_by_an_older_version_still_shows() {
        assert_eq!(saved_temperature("3°"), Some(3.0));
        assert_eq!(saved_temperature("-2°"), Some(-2.0));
        for bad in ["", "°", "NaN", "inf", "3°F"] {
            assert_eq!(saved_temperature(bad), None, "{bad}");
        }
    }

    #[test]
    fn place_search_replies() {
        let body = r#"{"results":[{"name":"Tallinn","latitude":59.43696,"longitude":24.75353,"country":"Estonia","admin1":"Harjumaa"},{"name":"Tartu"}]}"#;
        let cities = parse_cities(body).unwrap();
        assert_eq!(cities[0].display_name(), "Tallinn, Harjumaa, Estonia");
        assert_eq!(cities[1].display_name(), "Tartu");
        assert_eq!((cities[1].latitude, cities[1].longitude), (0.0, 0.0));
        assert_eq!(
            parse_cities(r#"{"generationtime_ms":0.5}"#),
            Some(Vec::new())
        );
        assert_eq!(parse_cities(r#"{"results":[1]}"#), None);
        assert_eq!(parse_cities("<html>"), None);
    }

    #[test]
    fn search_text_is_trimmed_and_form_encoded() {
        assert_eq!(
            search_url("  São Paulo\u{3000}", "pt"),
            "https://geocoding-api.open-meteo.com/v1/search?name=S%C3%A3o+Paulo&count=10&language=pt&format=json"
        );
        assert_eq!(crate::omnibox::encode("a.b-c*d_e~f&g"), "a.b-c*d_e%7Ef%26g");
    }

    #[test]
    fn place_names_are_searched_in_the_first_language() {
        assert_eq!(language("pl-PL,en-US"), "pl");
        assert_eq!(language("he"), "he");
        assert_eq!(language("zh-Hans-CN"), "zh");
        assert_eq!(language("de,en-US-u-mu-celsius"), "de");
        for unknown in ["", "und", "und-US"] {
            assert_eq!(language(unknown), "en", "{unknown}");
        }
    }

    #[test]
    fn short_japanese_names_are_tried_as_cities_first() {
        assert_eq!(japanese_city("東京", "ja").as_deref(), Some("東京都"));
        assert_eq!(japanese_city(" 大阪 ", "ja").as_deref(), Some("大阪市"));
        assert_eq!(japanese_city("名古屋", "ja"), None);
        assert_eq!(japanese_city("北京", "zh"), None);
    }

    #[test]
    fn stored_coordinates_match_java_double_to_string() {
        assert_eq!(java_double(59.43696), "59.43696");
        assert_eq!(java_double(59.0), "59.0");
        assert_eq!(java_double(-0.0001), "-1.0E-4");
        assert_eq!(java_double(0.0), "0.0");
        for v in [59.43696, -1.0e-4, 0.0, 179.99] {
            assert_eq!(java_double(v).parse::<f64>().ok(), Some(v));
        }
    }

    #[test]
    fn due_and_throttle_windows() {
        assert!(due(10 * HOUR_MS, 0, HOUR_MS));
        assert!(!due(HOUR_MS, 1, HOUR_MS));
        assert!(due(0, 5, HOUR_MS));
        // A failure moves the next try ten minutes out.
        let now = 100 * HOUR_MS;
        let stamp = now - HOUR_MS + RETRY_AFTER_MS;
        assert!(!due(now + RETRY_AFTER_MS - 1, stamp, HOUR_MS));
        assert!(due(now + RETRY_AFTER_MS, stamp, HOUR_MS));
    }
}
