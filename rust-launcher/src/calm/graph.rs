//! The screen-time sheet: the graph, the week's review and the top apps.
//!
//! The graph is drawn into a Bitmap shown by an ImageView. Over it lies a row of
//! plain views, one per day, which take the taps and give TalkBack and the
//! keyboard each day's value, as the Kotlin view's virtual nodes did.
use super::usage::{self, Arg, EventLog, Reading, SharedUsage, Usage};
use crate::{MATCH, Obj, Result, Ui, now_ms, wellbeing};
use jni::{JNIEnv, objects::JObject};
use std::{collections::HashMap, rc::Rc};

const DAYS: usize = 7;
const MIN_HISTORY_DAYS: usize = 3;
const TOP_APPS: usize = 7;

// View ids for this sheet.
const IMAGE: i32 = 7701;
const COLUMNS: i32 = 7702;
const AVERAGE: i32 = 7703;
const REVIEW: i32 = 7704;
const TOP: i32 = 7705;
const COLUMN: i32 = 7710;

const WELLBEING: &str = "com.google.android.apps.wellbeing";
const WELLBEING_ACTIVITY: &str =
    "com.google.android.apps.wellbeing.settings.TopLevelSettingsActivity";

#[derive(Default)]
pub(crate) struct State {
    generation: u64,
    week: Option<Rc<Week>>,
    selected: Option<usize>,
    drawn_width: i32,
}

impl State {
    fn receive(&mut self, week: Option<Week>, granted: bool) -> Option<Rc<Week>> {
        self.week = week.filter(|_| granted).map(Rc::new);
        self.selected = None;
        self.drawn_width = 0;
        self.week.clone()
    }

    fn needs_draw(&self, width: i32) -> bool {
        self.week.is_some() && width > 0 && width != self.drawn_width
    }
}

#[derive(Debug, PartialEq)]
struct Top {
    package: String,
    label: String,
    ms: i64,
}

#[derive(Default)]
struct Week {
    /// (weekday, total ms), oldest first, today last.
    days: Vec<(String, i64)>,
    top: Vec<Top>,
    per_day: Vec<Vec<Top>>,
    average: i64,
    review: Option<Review>,
    riser: Option<Top>,
    faller: Option<Top>,
}

#[derive(Debug, PartialEq)]
struct Review {
    this_avg: i64,
    last_avg: i64,
    /// Days of last week actually on record.
    last_days: i64,
    percent: i64,
    /// Apps used more per day, biggest rise first; then less, biggest drop first.
    risers: Vec<(String, i64)>,
    fallers: Vec<(String, i64)>,
}

/// WeeklyReview.compare: this week against last as daily averages. Android prunes
/// its log after about ten days, so only last week's recorded days count, and
/// today counts as the elapsed fraction of a day.
fn compare(
    this_week: &[SharedUsage],
    last_week: &[SharedUsage],
    today_fraction: f64,
) -> Option<Review> {
    if last_week.len() < MIN_HISTORY_DAYS {
        return None;
    }
    // An empty day among the last three already rules out a comparison.
    if last_week
        .iter()
        .rev()
        .take(MIN_HISTORY_DAYS)
        .any(|day| day.is_empty())
    {
        return None;
    }
    let mut ids = HashMap::new();
    let mut names = Vec::new();
    let current = pack(this_week, &mut ids, &mut names);
    let previous = pack(last_week, &mut ids, &mut names);
    let result = wellbeing::weekly_days(&current, &previous, names.len() as i32, today_fraction)?;
    let (head, changes) = result.split_at_checked(4)?;
    let (mut risers, mut fallers) = (Vec::new(), Vec::new());
    for pair in changes.chunks_exact(2) {
        let name = names.get(usize::try_from(pair[0]).ok()?)?.to_string();
        if pair[1] > 0 {
            risers.push((name, pair[1]));
        } else {
            fallers.push((name, pair[1]));
        }
    }
    // Rank by size; tied changes go by package name.
    risers.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    fallers.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    Some(Review {
        this_avg: head[0],
        last_avg: head[1],
        percent: head[2],
        last_days: head[3],
        risers,
        fallers,
    })
}

/// Days as [entry count, (package id, ms)...], keeping empty days as gaps.
fn pack<'a>(
    days: &'a [SharedUsage],
    ids: &mut HashMap<&'a str, i64>,
    names: &mut Vec<&'a str>,
) -> Vec<i64> {
    let mut records = Vec::new();
    for day in days {
        records.push(day.len() as i64);
        for (package, &ms) in day.iter() {
            let id = *ids.entry(package).or_insert_with(|| {
                names.push(package);
                names.len() as i64 - 1
            });
            records.extend([id, ms]);
        }
    }
    records
}

/// Most used first; equal times keep the map's order. A log can hold an app that was
/// never in front.
fn ranked(usage: &Usage) -> Vec<(&String, i64)> {
    let mut entries: Vec<_> = usage
        .iter()
        .map(|(p, &ms)| (p, ms))
        .filter(|&(_, ms)| ms > 0)
        .collect();
    entries.sort_by(|a, b| b.1.cmp(&a.1));
    entries
}

pub(super) fn sum(usage: &Usage) -> i64 {
    usage.values().fold(0, |total, &ms| total.wrapping_add(ms))
}

fn label_of(env: &mut JNIEnv, context: &Obj, package: &str) -> Option<String> {
    let label = env.with_local_frame(8, |env| {
        let manager = env
            .call_method(
                context,
                "getPackageManager",
                "()Landroid/content/pm/PackageManager;",
                &[],
            )?
            .l()?;
        let name = env.new_string(package)?;
        let info = env
            .call_method(
                &manager,
                "getApplicationInfo",
                "(Ljava/lang/String;I)Landroid/content/pm/ApplicationInfo;",
                &[(&name).into(), 0.into()],
            )?
            .l()?;
        let label = env
            .call_method(
                &manager,
                "getApplicationLabel",
                "(Landroid/content/pm/ApplicationInfo;)Ljava/lang/CharSequence;",
                &[(&info).into()],
            )?
            .l()?;
        let label = crate::bridge::to_string(env, &label)?;
        Ok::<_, jni::errors::Error>(label)
    });
    // An uninstalled app has no label and drops out of the lists.
    label.inspect_err(|_| usage::clear(env)).ok()
}

/// The week behind the sheet. Read today first so a revoked grant or a failed
/// query stops the worker before it reads any of the historical app labels.
fn load_week(env: &mut JNIEnv, context: &Obj, packages: i64) -> Result<Option<Week>> {
    let Reading::Available(today) = usage::read_today(env, context, packages) else {
        return Ok(None);
    };
    let now = now_ms();
    usage::check_clock(now - super::elapsed(env)?);
    let current = usage::day(env, now, 0, true)?;
    let mut log = EventLog::new(false);
    let mut days = Vec::new();
    let mut day_maps = Vec::new();
    let mut last_week = Vec::new();
    let mut weekly = Usage::new();
    let today_fraction = (now - current.start) as f64 / (current.end - current.start) as f64;
    for back in (1..DAYS as i32 * 2).rev() {
        // Scan by explicit day bounds so the cache key and the range agree across midnight.
        let day = usage::day(env, now, back, back < DAYS as i32)?;
        let Some(per_app) = usage::completed_day(day.start, current.start, || {
            let events = log.usage(env, context, day.start, day.end)?;
            // A denied query can look like an empty day. Never cache it.
            Ok((!events.is_empty() || usage::granted(env, context)).then_some(events))
        })?
        else {
            return Ok(None);
        };
        if back >= DAYS as i32 {
            last_week.push(per_app);
            continue;
        }
        days.push((day.label, sum(&per_app)));
        day_maps.push(per_app);
    }
    days.push((current.label, sum(&today)));
    day_maps.push(today);
    for per_app in &day_maps {
        for (package, &ms) in per_app.iter() {
            // Most packages recur across the week: clone a name only once.
            match weekly.get_mut(package) {
                Some(total) => *total = total.wrapping_add(ms),
                None => {
                    weekly.insert(package.clone(), ms);
                }
            }
        }
    }

    let mut labels: HashMap<String, Option<String>> = HashMap::new();
    let mut label = |env: &mut JNIEnv, package: &str| {
        if let Some(known) = labels.get(package) {
            return known.clone();
        }
        let label = label_of(env, context, package);
        labels.insert(package.to_owned(), label.clone());
        label
    };
    // Lists are resolved here so a day tap swaps them without PackageManager calls.
    let mut top = |env: &mut JNIEnv, usage: &Usage| {
        let mut list = Vec::new();
        for (package, ms) in ranked(usage) {
            if list.len() == TOP_APPS {
                break;
            }
            if let Some(label) = label(env, package) {
                list.push(Top {
                    package: package.clone(),
                    label,
                    ms,
                });
            }
        }
        list
    };
    let week_top = top(env, &weekly);
    let per_day = day_maps.iter().map(|day| top(env, day)).collect();
    let review = compare(&day_maps, &last_week, today_fraction);
    // The first change with a label wins, so an uninstalled app never shows as a package.
    let mut first_named = |env: &mut JNIEnv, changes: Option<&Vec<(String, i64)>>| {
        changes?.iter().find_map(|(package, delta)| {
            Some(Top {
                package: package.clone(),
                label: label(env, package)?,
                ms: delta.wrapping_abs(),
            })
        })
    };
    let riser = first_named(env, review.as_ref().map(|r| &r.risers));
    let faller = first_named(env, review.as_ref().map(|r| &r.fallers));
    let totals: Vec<_> = days.iter().map(|day| day.1).collect();
    Ok(Some(Week {
        average: wellbeing::daily_average(&totals, today_fraction),
        days,
        top: week_top,
        per_day,
        review,
        riser,
        faller,
    }))
}

/// ScreenTimeGraphText.barLabel: "2.3h" through Java's default-locale formatter, or "35m".
fn bar_label(ui: &mut Ui, ms: i64) -> Result<String> {
    if (1..60_000).contains(&ms) {
        return Ok("<1m".to_owned());
    }
    if ms < 3_600_000 {
        return Ok(format!("{}m", ms / 60_000));
    }
    ui.env.with_local_frame(4, |env| {
        let pattern = env.new_string("%.1fh")?;
        let hours = env
            .call_static_method(
                "java/lang/Double",
                "valueOf",
                "(D)Ljava/lang/Double;",
                &[(ms as f64 / 3_600_000.0).into()],
            )?
            .l()?;
        let values = env.new_object_array(1, "java/lang/Object", &hours)?;
        let text = env
            .call_static_method(
                "java/lang/String",
                "format",
                "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;",
                &[(&pattern).into(), (&values).into()],
            )?
            .l()?;
        Ok(usage::text(env, &text)?.unwrap_or_default())
    })
}

impl<'j> Ui<'_, 'j> {
    /// A report can remain open while the user changes usage access in Settings.
    pub(crate) fn check_screen_time_access(&mut self) -> Result {
        if self.state.calm.usage.graph.week.is_some() && !self.usage_granted() {
            self.dismiss()?;
        }
        Ok(())
    }

    /// Parem's own screen-time sheet, with Digital Wellbeing as the fallback.
    pub(crate) fn screen_time(&mut self) -> Result {
        if !self.usage_granted() {
            return self.usage_access_sheet();
        }
        if self.screen_time_sheet().is_ok() {
            return Ok(());
        }
        usage::clear(self.env);
        self.gate_package(WELLBEING, |ui| {
            let opened = ui.env.with_local_frame(4, |env| {
                let intent = env.new_object("android/content/Intent", "()V", &[])?;
                let package = env.new_string(WELLBEING)?;
                let class = env.new_string(WELLBEING_ACTIVITY)?;
                env.call_method(
                    &intent,
                    "setClassName",
                    "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
                    &[(&package).into(), (&class).into()],
                )?;
                env.call_method(
                    ui.activity,
                    "startActivity",
                    "(Landroid/content/Intent;)V",
                    &[(&intent).into()],
                )?;
                Ok::<_, jni::errors::Error>(())
            });
            // No Digital Wellbeing on this phone: nothing opens, as in Kotlin.
            if opened.is_err() {
                usage::clear(ui.env);
            }
            Ok(())
        })
    }

    fn screen_time_sheet(&mut self) -> Result {
        let title = self.s("screen_time_week_title");
        let generation = self.state.calm.usage.graph.generation.wrapping_add(1);
        self.state.calm.usage.graph = State {
            generation,
            ..State::default()
        };
        let muted = self.state.muted;
        self.sheet(|ui, sheet| {
            sheet.title(ui, &title)?;
            let graph = ui.column()?;
            ui.pad(&graph, 12, 0, 12, 0)?;
            let frame = ui.view("android/widget/FrameLayout")?;
            let image = ui.view("android/widget/ImageView")?;
            ui.set_id(&image, IMAGE)?;
            ui.on_layout(&image, resize)?;
            // The day views below speak for the picture.
            ui.env
                .call_method(&image, "setImportantForAccessibility", "(I)V", &[2.into()])?;
            ui.add(&frame, &image, MATCH, MATCH)?;
            let columns = ui.row()?;
            ui.set_id(&columns, COLUMNS)?;
            ui.pad(&columns, 12, 0, 12, 0)?;
            // The picture always runs left to right, so its tap targets must too.
            ui.env
                .call_method(&columns, "setLayoutDirection", "(I)V", &[0.into()])?;
            ui.add(&frame, &columns, MATCH, MATCH)?;
            let height = ui.dp(200);
            ui.add(&graph, &frame, MATCH, height)?;
            sheet.view(ui, &graph)?;

            let average = ui.text("", 14.0)?;
            ui.set_id(&average, AVERAGE)?;
            ui.color(&average, muted)?;
            ui.gravity(&average, 0x0080_0005)?; // END
            ui.pad(&average, 24, 2, 24, 4)?;
            sheet.view(ui, &average)?;
            let review = ui.column()?;
            ui.set_id(&review, REVIEW)?;
            sheet.view(ui, &review)?;
            let top = ui.column()?;
            ui.set_id(&top, TOP)?;
            sheet.view(ui, &top)?;
            sheet.on_dismiss(move |ui| {
                let graph = &mut ui.state.calm.usage.graph;
                if graph.generation == generation {
                    *graph = State {
                        generation,
                        ..State::default()
                    };
                }
                Ok(())
            });

            let packages = crate::apps::package_stamp();
            ui.background_work(
                move |env, context| {
                    let week = load_week(env, context, packages).unwrap_or_else(|error| {
                        crate::bridge::report(env, "screen time", Some(&error));
                        None
                    });
                    Ok(week)
                },
                move |ui, week| show_week(ui, generation, week),
            )
        })
    }
}

fn show_week(ui: &mut Ui, generation: u64, week: Option<Week>) -> Result {
    if ui.state.calm.usage.graph.generation != generation || ui.find(IMAGE)?.is_null() {
        return Ok(());
    }
    // Access can be withdrawn during a scan even when every day was cached.
    let granted = ui.usage_granted();
    let Some(week) = ui.state.calm.usage.graph.receive(week, granted) else {
        ui.dismiss()?;
        if !ui.state.resumed {
            return Ok(());
        }
        if !granted {
            return ui.usage_access_sheet();
        }
        let message = ui.s("screen_time_unavailable");
        return ui.toast(&message);
    };
    resize(ui)?;

    let average = ui.time_spent(week.average)?;
    let average = ui.format("daily_average", &[Arg::Text(&average)])?;
    let view = ui.find(AVERAGE)?;
    ui.set_text(&view, &average)?;
    show_review(ui, &week)?;
    show_top(ui, &week, None)?;
    show_columns(ui, &week)
}

/// Layout and the worker can finish in either order. The second one draws,
/// and subsequent layout passes only redraw if the image changed width.
fn resize(ui: &mut Ui) -> Result {
    let image = ui.find(IMAGE)?;
    if image.is_null() {
        return Ok(());
    }
    let width = ui.env.call_method(&image, "getWidth", "()I", &[])?.i()?;
    if ui.state.calm.usage.graph.needs_draw(width) {
        draw(ui, &image, width)?;
    }
    Ok(())
}

fn header<'j>(ui: &mut Ui<'_, 'j>, text: &str, bottom: i32) -> Result<Obj<'j>> {
    let view = ui.text(text, 14.0)?;
    let muted = ui.state.muted;
    ui.color(&view, muted)?;
    let typeface = ui
        .env
        .call_method(&view, "getTypeface", "()Landroid/graphics/Typeface;", &[])?
        .l()?;
    ui.env.call_method(
        &view,
        "setTypeface",
        "(Landroid/graphics/Typeface;I)V",
        &[(&typeface).into(), 1.into()],
    )?;
    ui.pad(&view, 24, 12, 24, bottom)?;
    Ok(view)
}

/// The name the user sees elsewhere. The worker behind the sheet knows only Android's.
fn name(ui: &Ui, app: &Top) -> String {
    ui.app(&app.package)
        .map_or_else(|| app.label.clone(), |installed| ui.label(&installed))
}

fn show_review(ui: &mut Ui, week: &Week) -> Result {
    let column = ui.find(REVIEW)?;
    if column.is_null() {
        return Ok(());
    }
    let title = ui.s("weekly_review_title");
    let title = header(ui, &title, 4)?;
    ui.add(&column, &title, MATCH, crate::WRAP)?;

    let mut lines = Vec::new();
    match &week.review {
        None => lines.push(ui.s("weekly_review_no_history")),
        Some(review) => {
            let last = ui.time_spent(review.last_avg)?;
            let line = match review.percent {
                p if p > 0 => ui.format("weekly_review_up", &[Arg::Number(p), Arg::Text(&last)])?,
                p if p < 0 => {
                    ui.format("weekly_review_down", &[Arg::Number(-p), Arg::Text(&last)])?
                }
                _ => ui.format("weekly_review_same", &[Arg::Text(&last)])?,
            };
            lines.push(line);
            if review.last_days < DAYS as i64 {
                lines.push(ui.format("weekly_review_partial", &[Arg::Number(review.last_days)])?);
            }
        }
    }
    for (key, change) in [
        ("weekly_review_riser", &week.riser),
        ("weekly_review_faller", &week.faller),
    ] {
        if let Some(app) = change {
            let label = name(ui, app);
            let label = super::bidi(ui, &label)?;
            let delta = ui.time_spent(app.ms)?;
            lines.push(ui.format(key, &[Arg::Text(&label), Arg::Text(&delta)])?);
        }
    }
    let fg = ui.state.fg;
    for line in lines {
        let view = ui.text(&line, 14.0)?;
        ui.color(&view, fg)?;
        ui.pad(&view, 24, 4, 24, 4)?;
        ui.add(&column, &view, MATCH, crate::WRAP)?;
    }
    Ok(())
}

fn show_top(ui: &mut Ui, week: &Week, selected: Option<usize>) -> Result {
    let column = ui.find(TOP)?;
    if column.is_null() {
        return Ok(());
    }
    ui.clear(&column)?;
    let (title, apps) = match selected.and_then(|i| Some((week.days.get(i)?, week.per_day.get(i)?)))
    {
        Some(((day, _), apps)) => (ui.format("top_apps_day", &[Arg::Text(day)])?, apps),
        None => (ui.s("top_apps_week"), &week.top),
    };
    // The header stays even for an empty day, so a tap visibly lands.
    let title = header(ui, &title, 8)?;
    ui.add(&column, &title, MATCH, crate::WRAP)?;
    let (fg, muted, icon_size) = (ui.state.fg, ui.state.muted, ui.dp(20));
    let end = ui
        .env
        .get_static_field(
            "android/text/TextUtils$TruncateAt",
            "END",
            "Landroid/text/TextUtils$TruncateAt;",
        )?
        .l()?;
    for app in apps {
        let row = ui.row()?;
        ui.gravity(&row, 16)?; // CENTER_VERTICAL
        ui.pad(&row, 24, 8, 24, 8)?;
        let name = name(ui, app);
        let name = ui.text(&name, 16.0)?;
        let mut start = 0;
        if let Some(installed) = ui.app(&app.package) {
            let icon = ui.view("android/widget/ImageView")?;
            ui.icon(&icon, &installed)?;
            ui.add(&row, &icon, icon_size, icon_size)?;
            start = 12;
        }
        ui.pad(&name, start, 0, 8, 0)?;
        ui.color(&name, fg)?;
        ui.env
            .call_method(&name, "setSingleLine", "(Z)V", &[true.into()])?;
        ui.env.call_method(
            &name,
            "setEllipsize",
            "(Landroid/text/TextUtils$TruncateAt;)V",
            &[(&end).into()],
        )?;
        ui.weight(&row, &name, 0, crate::WRAP, 1.0)?;
        let time = ui.time_spent(app.ms)?;
        let time = ui.text(&time, 14.0)?;
        ui.color(&time, muted)?;
        ui.add(&row, &time, crate::WRAP, crate::WRAP)?;
        ui.add(&column, &row, MATCH, crate::WRAP)?;
    }
    Ok(())
}

/// One plain view per day over the picture: a tap target, and the day's value for
/// TalkBack and the keyboard, as the Kotlin view's virtual nodes were.
fn show_columns(ui: &mut Ui, week: &Week) -> Result {
    let columns = ui.find(COLUMNS)?;
    if columns.is_null() {
        return Ok(());
    }
    ui.clear(&columns)?;
    let today = week.days.len().saturating_sub(1);
    for (i, (label, ms)) in week.days.iter().enumerate() {
        let duration = ui.spoken_day(*ms)?;
        let key = if i == today {
            "screen_time_a11y_day_today"
        } else {
            "screen_time_a11y_day"
        };
        let description = ui.format(key, &[Arg::Text(label), Arg::Text(&duration)])?;
        let column = ui.view("android/view/View")?;
        ui.set_id(&column, COLUMN + i as i32)?;
        ui.describe(&column, &description)?;
        ui.on_click(&column, move |ui| toggle(ui, i))?;
        ui.weight(&columns, &column, 0, MATCH, 1.0)?;
    }
    Ok(())
}

/// Tapping a day selects it; tapping it again goes back to the week.
fn toggle(ui: &mut Ui, index: usize) -> Result {
    ui.check_screen_time_access()?;
    let graph = &mut ui.state.calm.usage.graph;
    let Some(week) = graph.week.clone() else {
        return Ok(());
    };
    graph.selected = if graph.selected == Some(index) {
        None
    } else {
        Some(index)
    };
    graph.drawn_width = 0;
    let selected = graph.selected;
    for i in 0..week.days.len() {
        let column = ui.find(COLUMN + i as i32)?;
        if !column.is_null() {
            ui.env.call_method(
                &column,
                "setSelected",
                "(Z)V",
                &[(selected == Some(i)).into()],
            )?;
        }
    }
    show_top(ui, &week, selected)?;
    resize(ui)
}

/// The Font setting's face, which ui.text gives every text view.
fn typeface<'j>(ui: &mut Ui<'_, 'j>) -> Result<Obj<'j>> {
    match &ui.state.font {
        Some(font) => ui.env.new_local_ref(font.as_obj()),
        None => ui
            .env
            .get_static_field(
                "android/graphics/Typeface",
                "DEFAULT",
                "Landroid/graphics/Typeface;",
            )?
            .l(),
    }
}

/// The theme's outlineColor, which ui.state does not carry.
fn outline(dark: bool) -> i32 {
    if dark {
        0xFF7D_786E_u32 as i32
    } else {
        0xFF85_7F74_u32 as i32
    }
}

fn paint<'j>(env: &mut JNIEnv<'j>, color: i32) -> Result<JObject<'j>> {
    let paint = env.new_object("android/graphics/Paint", "(I)V", &[1.into()])?; // ANTI_ALIAS_FLAG
    env.call_method(&paint, "setColor", "(I)V", &[color.into()])?;
    Ok(paint)
}

/// The size at which the widest text fits its column, so that neighbours never touch.
fn fitted(size: f32, widest: f32, column: f32) -> f32 {
    if widest > column {
        size * column / widest
    } else {
        size
    }
}

fn draw(ui: &mut Ui, image: &Obj, width: i32) -> Result {
    let Some(week) = ui.state.calm.usage.graph.week.clone() else {
        return Ok(());
    };
    if week.days.is_empty() {
        return Ok(());
    }
    let selected = ui.state.calm.usage.graph.selected;
    let height = match ui.env.call_method(image, "getHeight", "()I", &[])?.i()? {
        h if h > 0 => h,
        _ => ui.dp(200),
    };
    let dp = ui.state.density;
    let (primary, secondary, outline) = (ui.state.fg, ui.state.muted, outline(ui.state.dark));
    // Text sizes as the app's text views get them, so the text scale applies.
    let small = ui.text("", 10.0)?;
    let small = ui.env.call_method(&small, "getTextSize", "()F", &[])?.f()?;
    let large = ui.text("", 12.0)?;
    let large = ui.env.call_method(&large, "getTextSize", "()F", &[])?.f()?;
    let regular = typeface(ui)?;
    let mut labels = Vec::with_capacity(week.days.len());
    for (_, ms) in &week.days {
        labels.push(bar_label(ui, *ms)?);
    }

    let env = &mut *ui.env;
    let bold = env
        .call_static_method(
            "android/graphics/Typeface",
            "create",
            "(Landroid/graphics/Typeface;I)Landroid/graphics/Typeface;",
            &[(&regular).into(), 1.into()],
        )?
        .l()?;
    let config = env
        .get_static_field(
            "android/graphics/Bitmap$Config",
            "ARGB_8888",
            "Landroid/graphics/Bitmap$Config;",
        )?
        .l()?;
    let bitmap = env
        .call_static_method(
            "android/graphics/Bitmap",
            "createBitmap",
            "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;",
            &[width.into(), height.into(), (&config).into()],
        )?
        .l()?;
    let canvas = env.new_object(
        "android/graphics/Canvas",
        "(Landroid/graphics/Bitmap;)V",
        &[(&bitmap).into()],
    )?;
    let center = env
        .get_static_field(
            "android/graphics/Paint$Align",
            "CENTER",
            "Landroid/graphics/Paint$Align;",
        )?
        .l()?;
    let bar_paint = paint(env, primary)?;
    let text_paint = paint(env, primary)?;
    let label_paint = paint(env, primary)?;
    for (p, size) in [(&text_paint, small), (&label_paint, large)] {
        env.call_method(p, "setTextSize", "(F)V", &[size.into()])?;
        env.call_method(
            p,
            "setTextAlign",
            "(Landroid/graphics/Paint$Align;)V",
            &[(&center).into()],
        )?;
    }
    let baseline_paint = paint(env, primary)?;
    env.call_method(&baseline_paint, "setAlpha", "(I)V", &[50.into()])?;
    let stroke = env
        .get_static_field(
            "android/graphics/Paint$Style",
            "STROKE",
            "Landroid/graphics/Paint$Style;",
        )?
        .l()?;
    env.call_method(
        &baseline_paint,
        "setStyle",
        "(Landroid/graphics/Paint$Style;)V",
        &[(&stroke).into()],
    )?;
    env.call_method(
        &baseline_paint,
        "setStrokeWidth",
        "(F)V",
        &[(1.0 * dp).trunc().into()],
    )?;

    // Kotlin's dpToPx truncates.
    let px = |v: f32| (v * dp).trunc();
    let (top, bottom, side) = (px(24.0), px(20.0), px(12.0));
    let (w, h) = (width as f32, height as f32);
    let available_width = w - side * 2.0;
    let available_height = h - top - bottom;
    let count = week.days.len();
    let slot = available_width / count as f32;
    let days: Vec<_> = week.days.iter().map(|day| day.0.clone()).collect();
    for (p, size, texts) in [(&text_paint, small, &labels), (&label_paint, large, &days)] {
        // The emphasised day is bold, and so the widest
        env.call_method(
            p,
            "setTypeface",
            "(Landroid/graphics/Typeface;)Landroid/graphics/Typeface;",
            &[(&bold).into()],
        )?;
        let mut widest = 0_f32;
        for text in texts {
            let text = env.new_string(text)?;
            let width = env
                .call_method(p, "measureText", "(Ljava/lang/String;)F", &[(&text).into()])?
                .f()?;
            env.delete_local_ref(text)?;
            widest = widest.max(width);
        }
        let size = fitted(size, widest, slot - px(4.0));
        env.call_method(p, "setTextSize", "(F)V", &[size.into()])?;
    }
    let bar_width = (slot * 0.5).min(px(32.0));
    let radius = bar_width / 2.0;
    let max = week.days.iter().map(|d| d.1).max().unwrap_or(0).max(1);
    let baseline = top + available_height;
    env.call_method(
        &canvas,
        "drawLine",
        "(FFFFLandroid/graphics/Paint;)V",
        &[
            side.into(),
            baseline.into(),
            (w - side).into(),
            baseline.into(),
            (&baseline_paint).into(),
        ],
    )?;

    // Emphasis follows the selection; with nothing selected it sits on today.
    let emphasized = selected.unwrap_or(count - 1);
    for (i, ((day, ms), label)) in week.days.iter().zip(&labels).enumerate() {
        env.with_local_frame(8, |env| {
            let strong = i == emphasized;
            env.call_method(
                &bar_paint,
                "setColor",
                "(I)V",
                &[(if strong { primary } else { outline }).into()],
            )?;
            for p in [&text_paint, &label_paint] {
                env.call_method(
                    p,
                    "setColor",
                    "(I)V",
                    &[(if strong { primary } else { secondary }).into()],
                )?;
                env.call_method(
                    p,
                    "setTypeface",
                    "(Landroid/graphics/Typeface;)Landroid/graphics/Typeface;",
                    &[(if strong { &bold } else { &regular }).into()],
                )?;
            }
            let center_x = side + slot * i as f32 + slot / 2.0;
            // A stub keeps zero-use days visible on the axis.
            let bar_height = (*ms as f32 / max as f32 * available_height).max(px(2.0));
            let bar_top = baseline - bar_height;
            let rect = env.new_object(
                "android/graphics/RectF",
                "(FFFF)V",
                &[
                    (center_x - bar_width / 2.0).into(),
                    bar_top.into(),
                    (center_x + bar_width / 2.0).into(),
                    baseline.into(),
                ],
            )?;
            env.call_method(
                &canvas,
                "drawRoundRect",
                "(Landroid/graphics/RectF;FFLandroid/graphics/Paint;)V",
                &[
                    (&rect).into(),
                    radius.into(),
                    radius.into(),
                    (&bar_paint).into(),
                ],
            )?;
            for (text, y, p) in [
                (label, bar_top - px(6.0), &text_paint),
                (day, h - px(2.0), &label_paint),
            ] {
                let text = env.new_string(text)?;
                env.call_method(
                    &canvas,
                    "drawText",
                    "(Ljava/lang/String;FFLandroid/graphics/Paint;)V",
                    &[(&text).into(), center_x.into(), y.into(), p.into()],
                )?;
            }
            Ok::<_, jni::errors::Error>(())
        })?;
    }
    env.call_method(
        image,
        "setImageBitmap",
        "(Landroid/graphics/Bitmap;)V",
        &[(&bitmap).into()],
    )?;
    ui.state.calm.usage.graph.drawn_width = width;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60_000;
    const HOUR: i64 = 60 * MIN;

    #[test]
    fn graph_waits_for_both_a_size_and_a_granted_report() {
        let mut graph = State::default();
        assert!(!graph.needs_draw(320));
        assert!(graph.receive(Some(Week::default()), true).is_some());
        assert!(!graph.needs_draw(0));
        assert!(graph.needs_draw(320));
        graph.drawn_width = 320;
        assert!(!graph.needs_draw(320));
        assert!(graph.needs_draw(480));

        // A report arriving after revocation must not expose a cached day.
        assert!(graph.receive(Some(Week::default()), false).is_none());
        assert!(!graph.needs_draw(480));
        assert!(graph.receive(None, true).is_none());
        assert!(!graph.needs_draw(480));
    }

    fn day(entries: &[(&str, i64)]) -> SharedUsage {
        entries
            .iter()
            .map(|&(k, v)| (k.to_owned(), v))
            .collect::<Usage>()
            .into()
    }
    fn same(entries: &[(&str, i64)]) -> Vec<SharedUsage> {
        vec![day(entries); 7]
    }
    fn changes(list: &[(&str, i64)]) -> Vec<(String, i64)> {
        list.iter().map(|&(k, v)| (k.to_owned(), v)).collect()
    }

    #[test]
    fn partial_today_counts_as_its_elapsed_fraction() {
        let full = [("a", 3 * HOUR)];
        let mut this_week = vec![day(&full); 6];
        this_week.push(day(&[("a", HOUR)]));
        let review = compare(&this_week, &same(&full), 1.0 / 3.0).unwrap();
        assert_eq!((review.percent, review.this_avg), (0, 3 * HOUR));
        assert!(review.risers.is_empty() && review.fallers.is_empty());
        let mut midnight = vec![day(&full); 6];
        midnight.push(day(&[]));
        assert_eq!(compare(&midnight, &same(&full), 0.0).unwrap().percent, 0);
    }

    #[test]
    fn full_weeks_compare_averages_and_round_percent() {
        let review = compare(&same(&[("a", 90 * MIN)]), &same(&[("a", 2 * HOUR)]), 1.0).unwrap();
        assert_eq!(
            (
                review.this_avg,
                review.last_avg,
                review.last_days,
                review.percent
            ),
            (90 * MIN, 2 * HOUR, 7, -25)
        );
        assert_eq!(
            compare(&same(&[("a", 100 * MIN)]), &same(&[("a", 3 * HOUR)]), 1.0)
                .unwrap()
                .percent,
            -44
        );
        assert_eq!(
            compare(&same(&[("a", 2 * HOUR)]), &same(&[("a", 90 * MIN)]), 1.0)
                .unwrap()
                .percent,
            33
        );
    }

    #[test]
    fn pruned_and_missing_history() {
        let mut last = vec![day(&[]); 4];
        last.extend(vec![day(&[("a", 2 * HOUR)]); 3]);
        let review = compare(&same(&[("a", 2 * HOUR)]), &last, 1.0).unwrap();
        assert_eq!(
            (review.last_days, review.last_avg, review.percent),
            (3, 2 * HOUR, 0)
        );
        let mut short = vec![day(&[]); 5];
        short.extend(vec![day(&[("a", HOUR)]); 2]);
        assert_eq!(compare(&same(&[("a", HOUR)]), &short, 1.0), None);
        assert_eq!(compare(&same(&[("a", HOUR)]), &same(&[]), 1.0), None);
        assert_eq!(
            compare(&same(&[("a", HOUR)]), &same(&[("a", 0)]), 1.0),
            None
        );
        let a = day(&[("a", HOUR)]);
        let gap = vec![
            a.clone(),
            a.clone(),
            a.clone(),
            day(&[]),
            a.clone(),
            a.clone(),
            a,
        ];
        assert_eq!(
            compare(&same(&[("a", HOUR)]), &gap, 1.0).unwrap().last_days,
            3
        );
    }

    #[test]
    fn signed_entries_on_recorded_days_still_count() {
        let recorded = day(&[("a", 2 * HOUR), ("adjustment", -HOUR)]);
        let previous = vec![
            day(&[("discard", 300 * HOUR)]),
            day(&[("zero", 0)]),
            recorded.clone(),
            recorded.clone(),
            recorded,
        ];
        let review = compare(&same(&[("a", HOUR)]), &previous, 1.0).unwrap();
        assert_eq!((review.last_days, review.last_avg), (3, HOUR));
        assert_eq!(review.risers, changes(&[("adjustment", HOUR)]));
        assert_eq!(review.fallers, changes(&[("a", -HOUR)]));
    }

    #[test]
    fn risers_and_fallers_rank_by_change_then_name() {
        let review = compare(
            &same(&[
                ("social", 2 * HOUR),
                ("video", 30 * MIN),
                ("maps", 20 * MIN),
                ("new", 10 * MIN),
            ]),
            &same(&[
                ("social", HOUR),
                ("video", 2 * HOUR),
                ("maps", 20 * MIN),
                ("gone", 15 * MIN),
            ]),
            1.0,
        )
        .unwrap();
        assert_eq!(
            review.risers,
            changes(&[("social", HOUR), ("new", 10 * MIN)])
        );
        assert_eq!(
            review.fallers,
            changes(&[("video", -90 * MIN), ("gone", -15 * MIN)])
        );
        let ties = compare(
            &same(&[("b", HOUR), ("a", HOUR)]),
            &same(&[("z", MIN)]),
            1.0,
        )
        .unwrap();
        assert_eq!(
            ties.risers.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
            ["a", "b"]
        );
        let small = compare(
            &same(&[("a", HOUR + 59_000), ("b", HOUR)]),
            &same(&[("a", HOUR), ("b", HOUR + 59_000)]),
            1.0,
        )
        .unwrap();
        assert!(small.risers.is_empty() && small.fallers.is_empty());
    }

    #[test]
    fn ranking_puts_the_most_used_first_and_leaves_out_unused_apps() {
        let usage = day(&[("a", 5), ("b", 9), ("c", 5), ("setup", 0)]);
        let order: Vec<_> = ranked(&usage)
            .into_iter()
            .map(|(p, _)| p.as_str())
            .collect();
        assert_eq!(order, ["b", "a", "c"]);
    }

    #[test]
    fn only_text_wider_than_its_column_shrinks() {
        assert_eq!(fitted(24.0, 40.0, 40.0), 24.0);
        assert_eq!(fitted(24.0, 60.0, 40.0), 16.0);
    }
}
