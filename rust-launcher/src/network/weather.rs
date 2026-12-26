//! Open-Meteo weather and place search, ported from WeatherManager,
//! WeatherPrivacy, WeatherStaleness and WeatherSettingsDialog.
use super::{http, theme};
use crate::{MATCH, Obj, Result, Ui, WRAP, now_ms, preferences, wellbeing};
use serde_json::Value;
use std::{
    cmp::Reverse,
    sync::atomic::{AtomicU64, Ordering},
};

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
// A place this large settles a search. For a smaller one the same name is
// worth asking for in another language, where it may be a city.
const CITY_PEOPLE: i64 = 50_000;
const MAX_LANGUAGES: usize = 3;

// View ids of the weather sheet.
const SEARCH: i32 = 6101;
const STATUS: i32 = 6102;
const RESULTS: i32 = 6103;
const RESULTS_DP: i32 = 250;

/// The latest place search. An older one sends nothing more, and its reply
/// is dropped.
static LATEST_SEARCH: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct City {
    pub name: String,
    pub country: String,
    pub admin1: String,
    pub latitude: f64,
    pub longitude: f64,
    pub population: i64,
}

impl City {
    pub(crate) fn display_name(&self) -> String {
        let mut text = self.name.clone();
        for part in [&self.admin1, &self.country] {
            // Tartu lies in the region Tartu, Luxembourg in Luxembourg.
            if !part.is_empty() && *part != self.name {
                text.push_str(", ");
                text.push_str(part);
            }
        }
        text
    }

    /// The name only starts with what was typed, as Tartus does for Tartu.
    /// Munich for München does not: that is the same place by another name.
    fn longer(&self, asked: &[String]) -> bool {
        let name = self.name.to_lowercase();
        let asked: Vec<_> = asked.iter().map(|name| name.to_lowercase()).collect();
        !asked.contains(&name) && asked.iter().any(|start| name.starts_with(start))
    }
}

/// Whether the list holds a city by the name that was asked for.
fn settled(cities: &[City], asked: &[String]) -> bool {
    cities
        .iter()
        .any(|city| city.population >= CITY_PEOPLE && !city.longer(asked))
}

/// Adds the places that another language found too only once.
fn merge(cities: &mut Vec<City>, found: Vec<City>) {
    for city in found {
        let place = (city.latitude, city.longitude);
        if !cities
            .iter()
            .any(|known| (known.latitude, known.longitude) == place)
        {
            cities.push(city);
        }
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
        tags(env, &list)
    });
    http::clear(env);
    tags.unwrap_or_default()
}

fn tags(env: &mut jni::JNIEnv, list: &Obj) -> Result<String> {
    let tags = env
        .call_method(list, "toLanguageTags", "()Ljava/lang/String;", &[])?
        .l()?;
    crate::bridge::to_string(env, &tags)
}

/// The phone's languages without one chosen only for Parem: English (United
/// States) as the app's language does not move the phone out of Estonia.
fn phone_tags(ui: &mut Ui) -> String {
    // Android 13 brought both languages per app and this list.
    if ui.state.sdk < 33 {
        return language_tags(ui.env);
    }
    let activity = ui.activity;
    let tags = ui.env.with_local_frame(8, |env| -> Result<String> {
        let service = env.new_string("locale")?;
        let manager = env
            .call_method(
                activity,
                "getSystemService",
                "(Ljava/lang/String;)Ljava/lang/Object;",
                &[(&service).into()],
            )?
            .l()?;
        let list = env
            .call_method(
                &manager,
                "getSystemLocales",
                "()Landroid/os/LocaleList;",
                &[],
            )?
            .l()?;
        tags(env, &list)
    });
    http::clear(ui.env);
    tags.unwrap_or_default()
}

/// The languages to search in: the phone's own in their order, then English.
/// Tags already have he where Java says iw.
fn languages(tags: &str) -> Vec<&str> {
    let mut codes = Vec::new();
    for tag in tags.split(',') {
        let code = tag.split('-').next().unwrap_or_default();
        if !matches!(code, "" | "und") && !codes.contains(&code) {
            codes.push(code);
        }
    }
    codes.truncate(MAX_LANGUAGES);
    if !codes.contains(&"en") {
        codes.truncate(MAX_LANGUAGES - 1);
        codes.push("en");
    }
    codes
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

/// Open-Meteo matches names in the given language, and only for some places
/// the local one too.
fn search_url(query: &str, language: &str) -> String {
    format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=10&language={language}&format=json",
        crate::omnibox::encode(trim(query))
    )
}

/// Open-Meteo matches two characters only against a complete name, and lists
/// many East Asian cities with their suffix: 大阪市 but not 大阪.
fn full_name(query: &str, language: &str) -> Option<String> {
    if query.is_ascii() || query.chars().count() != 2 {
        return None;
    }
    let suffix = match (language, query) {
        ("ja", "東京") => "都",
        ("ja" | "zh", _) => "市",
        ("ko", "서울") => "특별시",
        ("ko", "부산" | "대구" | "인천" | "광주" | "대전" | "울산") => "광역시",
        ("ko", _) => "시",
        _ => return None,
    };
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
                population: number(o.get("population")).unwrap_or(0.0) as i64,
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

/// The places found, the likeliest first, and whether a city by that name is
/// among them. None when the service cannot be reached.
fn search(
    env: &mut jni::JNIEnv,
    query: &str,
    active: &impl Fn() -> bool,
) -> Option<(Vec<City>, bool)> {
    let query = trim(query);
    let mut cities = Vec::new();
    if query.is_empty() {
        return Some((cities, true));
    }
    let tags = language_tags(env);
    let mut asked = vec![query.to_owned()];
    'asking: for language in languages(&tags) {
        let full = full_name(query, language);
        asked.extend(full.clone());
        for name in full.into_iter().chain([query.to_owned()]) {
            // Typing on sends nothing more for the old text. A request under way
            // still finishes: dropping it could hang the next one, which gets
            // the same connection.
            if !active() {
                return None;
            }
            let url = search_url(&name, language);
            let reply = http::text(env, &url, MAX_BYTES, 10_000);
            let Some(found) = reply.and_then(|body| parse_cities(&body)) else {
                // What an earlier language found is better than an error.
                if cities.is_empty() {
                    return None;
                }
                break 'asking;
            };
            merge(&mut cities, found);
            if settled(&cities, &asked) {
                break 'asking;
            }
        }
    }
    cities.sort_by_key(|city| (city.longer(&asked), Reverse(city.population)));
    let settled = settled(&cities, &asked);
    Some((cities, settled))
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
    let fahrenheit = uses_fahrenheit(&phone_tags(ui));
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
            // A field insets its own text by 4dp, which the other views match.
            let content = ui.column()?;
            ui.pad(&content, 20, 0, 20, 0)?;
            if let Some(current) = current {
                let label = ui.text(&current, 14.0)?;
                ui.pad(&label, 4, 0, 4, 0)?;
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
            ui.pad(&status, 4, 4, 4, 4)?;
            ui.set_id(&status, STATUS)?;
            visible(ui, &status, false)?;
            ui.add(&content, &status, MATCH, WRAP)?;
            let list = ui.column()?;
            ui.set_id(&list, RESULTS)?;
            let scroll = ui.scroll(&list)?;
            let height = ui.dp(RESULTS_DP);
            ui.add(&content, &scroll, MATCH, height)?;
            sheet.view(ui, &content)?;
            ui.on_change(&edit, |ui, text| ui.search_changed(text))
        })
    }

    /// A search 300 ms after the last keystroke; a newer one supersedes it.
    fn search_changed(&mut self, query: String) -> Result {
        let generation = LATEST_SEARCH.fetch_add(1, Ordering::Relaxed) + 1;
        let active = move || LATEST_SEARCH.load(Ordering::Relaxed) == generation;
        if query.encode_utf16().count() < 2 {
            self.show_cities(&[])?;
            return self.status(None);
        }
        let searching = self.s("searching");
        self.status(Some(&searching))?;
        self.after(300, move |ui| {
            if !active() {
                return Ok(());
            }
            let query = query.clone();
            ui.background_work(
                move |env, _| Ok(search(env, &query, &active)),
                move |ui, reply| {
                    if !active() || ui.find(RESULTS)?.is_null() {
                        return Ok(());
                    }
                    let Some((cities, settled)) = reply else {
                        ui.show_cities(&[])?;
                        let text = ui.s("weather_search_failed");
                        return ui.status(Some(&text));
                    };
                    ui.show_cities(&cities)?;
                    if settled {
                        return ui.status(None);
                    }
                    let mut text = ui.s("weather_try_english");
                    if cities.is_empty() {
                        text = format!("{}\n{text}", ui.s("no_results"));
                    }
                    ui.status(Some(&text))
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
        visible(self, &view, text.is_some())?;
        // At large text sizes the field sits right above the keyboard.
        let field = self.find(SEARCH)?;
        let below = self.dp(RESULTS_DP);
        self.show_below(&field, below)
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
                ui.pad(&row, 4, 10, 4, 10)?;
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

fn visible(ui: &mut Ui, view: &Obj, shown: bool) -> Result {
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
        let body = r#"{"results":[{"name":"Tallinn","latitude":59.43696,"longitude":24.75353,"country":"Estonia","admin1":"Harjumaa","population":394024},{"name":"Tartu"}]}"#;
        let cities = parse_cities(body).unwrap();
        assert_eq!(cities[0].display_name(), "Tallinn, Harjumaa, Estonia");
        assert_eq!(cities[1].display_name(), "Tartu");
        assert_eq!((cities[1].latitude, cities[1].longitude), (0.0, 0.0));
        assert_eq!((cities[0].population, cities[1].population), (394_024, 0));
        assert_eq!(
            parse_cities(r#"{"generationtime_ms":0.5}"#),
            Some(Vec::new())
        );
        assert_eq!(parse_cities(r#"{"results":[1]}"#), None);
        assert_eq!(parse_cities("<html>"), None);
    }

    fn city(name: &str, population: i64, latitude: f64) -> City {
        City {
            name: name.into(),
            country: String::new(),
            admin1: String::new(),
            latitude,
            longitude: 0.0,
            population,
        }
    }

    #[test]
    fn a_region_or_country_named_like_the_city_is_left_out() {
        let tartu = City {
            admin1: "Tartu".into(),
            country: "Estonia".into(),
            ..city("Tartu", 0, 0.0)
        };
        assert_eq!(tartu.display_name(), "Tartu, Estonia");
        let singapore = City {
            country: "Singapore".into(),
            ..city("Singapore", 0, 0.0)
        };
        assert_eq!(singapore.display_name(), "Singapore");
    }

    #[test]
    fn a_city_by_the_typed_name_settles_the_search() {
        let asked = |name: &str| [name.to_owned()];
        // Phones in English list only small places for Wien.
        assert!(!settled(&[city("Wien", 0, 44.0)], &asked("Wien")));
        assert!(settled(&[city("Wien", 1_691_468, 48.2)], &asked("wien")));
        // Another name of the same place counts, a longer name does not.
        assert!(settled(
            &[city("Munich", 1_260_391, 48.1)],
            &asked("München")
        ));
        assert!(!settled(&[city("Tartus", 115_769, 34.9)], &asked("Tartu")));
        assert!(!settled(&[], &asked("Wien")));
        // A name sent with its suffix is the name that was meant.
        let osaka = [city("大阪市", 2_592_413, 34.7)];
        assert!(!settled(&osaka, &asked("大阪")));
        assert!(settled(&osaka, &["大阪".into(), "大阪市".into()]));
    }

    #[test]
    fn places_found_in_two_languages_are_listed_once() {
        let mut cities = vec![city("Vienna", 1_691_468, 48.2)];
        merge(
            &mut cities,
            vec![city("Wien", 1_691_468, 48.2), city("Wien", 0, 44.0)],
        );
        let names: Vec<_> = cities.iter().map(|city| city.name.as_str()).collect();
        assert_eq!(names, ["Vienna", "Wien"]);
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
    fn place_names_are_searched_in_the_phones_languages_and_english() {
        assert_eq!(languages("pl-PL,en-US"), ["pl", "en"]);
        assert_eq!(languages("en-US,de-AT"), ["en", "de"]);
        assert_eq!(languages("he"), ["he", "en"]);
        assert_eq!(languages("zh-Hans-CN,zh-Hant-TW"), ["zh", "en"]);
        assert_eq!(languages("de,en-US-u-mu-celsius"), ["de", "en"]);
        assert_eq!(languages("et,ru,fi,sv"), ["et", "ru", "en"]);
        assert_eq!(languages("et,ru,en,sv"), ["et", "ru", "en"]);
        assert_eq!(languages("et,ru,fi,en"), ["et", "ru", "en"]);
        for unknown in ["", "und", "und-US"] {
            assert_eq!(languages(unknown), ["en"], "{unknown}");
        }
    }

    #[test]
    fn short_east_asian_names_are_tried_with_their_suffix() {
        for (query, language, name) in [
            ("東京", "ja", "東京都"),
            ("大阪", "ja", "大阪市"),
            ("台北", "zh", "台北市"),
            ("서울", "ko", "서울특별시"),
            ("부산", "ko", "부산광역시"),
            ("수원", "ko", "수원시"),
        ] {
            assert_eq!(full_name(query, language).as_deref(), Some(name));
        }
        assert_eq!(full_name("名古屋", "ja"), None);
        assert_eq!(full_name("東京", "en"), None);
        assert_eq!(full_name("Oz", "ja"), None);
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
