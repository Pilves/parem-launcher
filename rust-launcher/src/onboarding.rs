//! Both setup steps are optional. No default role or system permission is
//! requested until the user selects its row.
use crate::{MATCH, Obj, Page, Result, Ui, WRAP, now_ms, sheet::Row};
const VERSION: i32 = 3;
const KEY: &str = "ONBOARDING_VERSION_SEEN";
const GUIDE_TOPICS: i32 = 6220;
const GUIDES: [&str; 8] = [
    "home",
    "search",
    "tools",
    "gestures",
    "calm",
    "quiet",
    "appearance",
    "data",
];

#[derive(Default)]
pub(crate) struct State {
    calm: bool,
    guide: bool,
    requested: Option<i64>,
}
const SETUP_STATE: &str = "com.parem.launcher.setup";

impl State {
    fn guide_label(&self) -> &'static str {
        if self.guide {
            "onboarding_guide_expanded"
        } else {
            "onboarding_guide_collapsed"
        }
    }

    fn flags(&self) -> i32 {
        i32::from(self.calm) | i32::from(self.guide) << 1 | i32::from(self.requested.is_some()) << 2
    }

    fn from_flags(flags: i32, default_home: bool) -> Self {
        Self {
            calm: default_home || flags & 1 != 0,
            guide: flags & 2 != 0,
            // A recreated activity can retry immediately without opening
            // the role dialog as though this were the user's first request.
            requested: (flags & 4 != 0).then_some(0),
        }
    }
}

pub fn save(ui: &mut Ui, bundle: &Obj) -> Result {
    if ui.state.page == Page::Onboarding {
        let key = ui.js(SETUP_STATE)?;
        ui.env.call_method(
            bundle,
            "putInt",
            "(Ljava/lang/String;I)V",
            &[(&key).into(), ui.state.onboarding.flags().into()],
        )?;
    }
    Ok(())
}

pub fn initialize(ui: &mut Ui, saved: &Obj) -> Result {
    if ui.boolean("FIRST_OPEN", true) {
        ui.state.choose_clock = true;
        ui.set_long("FIRST_OPEN_TIME", now_ms())?;
        ui.set_boolean("FIRST_OPEN", false)?;
    }
    if ui.int(KEY, 0) < VERSION && ui.can_be_home() {
        ui.state.page = Page::Onboarding;
        let flags = if saved.is_null() {
            0
        } else {
            let key = ui.js(SETUP_STATE)?;
            ui.env
                .call_method(saved, "getInt", "(Ljava/lang/String;)I", &[(&key).into()])?
                .i()?
        };
        ui.state.onboarding = State::from_flags(flags, ui.is_default_home());
    }
    Ok(())
}
pub fn resume(ui: &mut Ui) -> Result {
    if ui.state.page != Page::Onboarding || !ui.state.dialogs.is_empty() {
        return Ok(());
    }
    if !ui.state.onboarding.calm && ui.is_default_home() {
        return next(ui);
    }
    if ui.state.onboarding.calm && ui.state.initialized {
        refresh_rows(ui)?;
    }
    Ok(())
}
fn next(ui: &mut Ui) -> Result {
    ui.state.onboarding.calm = true;
    ui.refresh()
}
pub fn back(ui: &mut Ui) -> Result {
    if ui.state.onboarding.calm {
        finish(ui)
    } else {
        next(ui)
    }
}
fn finish(ui: &mut Ui) -> Result {
    if ui.state.page != Page::Onboarding {
        return Ok(());
    }
    ui.set_int(KEY, VERSION)?;
    let previous = ui.state.stack.pop().unwrap_or(Page::Home);
    ui.enter(previous)
}
fn request_home(ui: &mut Ui) -> Result {
    let now = now_ms();
    if let Some(last) = ui.state.onboarding.requested {
        if (0..1000).contains(&(now - last)) {
            return Ok(());
        }
        ui.state.onboarding.requested = Some(now);
        return ui.retry_home();
    }
    ui.state.onboarding.requested = Some(now);
    ui.set_default_home()
}

fn label(ui: &mut Ui, parent: &Obj, key: &str, sp: f32, top: i32) -> Result {
    let value = ui.s(key);
    let text = if sp >= 24.0 {
        ui.title(&value, sp)?
    } else {
        ui.text(&value, sp)?
    };
    if sp >= 24.0 {
        ui.env
            .call_method(&text, "setAccessibilityHeading", "(Z)V", &[true.into()])?;
    }
    if sp < 16.0 {
        ui.color(&text, ui.state.muted)?;
    }
    ui.pad(&text, 0, top, 0, 0)?;
    ui.add(parent, &text, MATCH, WRAP)
}
fn button(
    ui: &mut Ui,
    parent: &Obj,
    key: &str,
    primary: bool,
    action: impl Fn(&mut Ui) -> Result + 'static,
) -> Result {
    let value = ui.s(key);
    let view = ui.text(&value, 18.0)?;
    ui.pad(&view, 0, 14, 0, 14)?;
    ui.color(
        &view,
        if primary {
            ui.state.accent
        } else {
            ui.state.muted
        },
    )?;
    ui.on_click(&view, action)?;
    ui.add(parent, &view, MATCH, WRAP)
}
// The five optional actions can change while a system screen or nested
// sheet is open. Keep the same rows, focus and scroll position on return.
#[derive(Clone, Copy)]
enum Step {
    Usage,
    Pause,
    Quiet,
    Lock,
    Grayscale,
    Guide,
}

const STEPS: [Step; 5] = [
    Step::Usage,
    Step::Pause,
    Step::Quiet,
    Step::Lock,
    Step::Grayscale,
];

impl Step {
    fn id(self) -> i32 {
        6200 + 2 * self as i32
    }

    fn labels(self) -> (&'static str, &'static str) {
        match self {
            Self::Usage => ("screen_time", "onboarding_screen_time_caption"),
            Self::Pause => (
                "onboarding_row_slow_down",
                "onboarding_row_slow_down_caption",
            ),
            Self::Quiet => ("onboarding_row_quiet", "onboarding_row_quiet_caption"),
            Self::Lock => ("double_tap_lock", "onboarding_lock_caption"),
            Self::Grayscale => ("grayscale", "onboarding_row_grayscale_caption"),
            Self::Guide => ("onboarding_feature_guide", ""),
        }
    }

    fn status(self, ui: &mut Ui) -> &'static str {
        match self {
            Self::Usage if ui.usage_granted() => "on",
            Self::Pause if !crate::calm::parse_set(&ui.string("MINDFUL_PAUSE_APPS")).is_empty() => {
                "on"
            }
            Self::Quiet if ui.quiet_enabled() => {
                if ui.quiet_access() {
                    "on"
                } else {
                    "quiet_needs_access"
                }
            }
            Self::Lock if ui.int("DOUBLE_TAP_ACTION", 3) == 3 && ui.lock_ready() => "on",
            Self::Grayscale if ui.grayscale_granted() => {
                if ui.boolean("GRAYSCALE_MANUAL", false) {
                    "on"
                } else if ui.boolean("GRAYSCALE_ON_FOCUS", false)
                    || ui.boolean("GRAYSCALE_ON_LIMIT", false)
                {
                    "grayscale_automatic"
                } else {
                    "off"
                }
            }
            Self::Guide => ui.state.onboarding.guide_label(),
            _ => "onboarding_set_up",
        }
    }

    fn open(self, ui: &mut Ui) -> Result {
        match self {
            Self::Usage if ui.usage_granted() => {
                explanation(ui, "screen_time", "onboarding_guide_calm_body")
            }
            Self::Usage => ui.usage_access_sheet(),
            Self::Pause => pause(ui),
            Self::Quiet => ui.quiet_settings(),
            Self::Lock if self.status(ui) == "on" => {
                explanation(ui, "double_tap_lock", "onboarding_lock_enabled_body")
            }
            Self::Lock => ui.set_lock_action("DOUBLE_TAP_ACTION"),
            Self::Grayscale => ui.grayscale_settings(),
            Self::Guide => {
                let topics = ui.find(GUIDE_TOPICS)?;
                if topics.is_null() {
                    return Ok(());
                }
                let expanded = !ui.state.onboarding.guide;
                show_guide(ui, &topics, expanded)?;
                ui.state.onboarding.guide = expanded;
                self.refresh(ui)
            }
        }
    }

    fn add(self, ui: &mut Ui, parent: &Obj) -> Result {
        let (key, subtitle) = self.labels();
        let status = self.status(ui);
        setup_row(ui, parent, key, subtitle, status, Some(self), move |ui| {
            self.open(ui)
        })
    }

    fn refresh(self, ui: &mut Ui) -> Result {
        let row = ui.find(self.id())?;
        let status = ui.find(self.id() + 1)?;
        if row.is_null() || status.is_null() {
            return Ok(());
        }
        let (key, subtitle) = self.labels();
        let value = self.status(ui);
        let state = ui.s(value);
        ui.set_text(&status, &state)?;
        describe_status(ui, &row, key, subtitle, &state)
    }
}

pub(crate) fn refresh_rows(ui: &mut Ui) -> Result {
    if ui.state.page != Page::Onboarding || !ui.state.onboarding.calm {
        return Ok(());
    }
    for step in STEPS {
        step.refresh(ui)?;
    }
    Ok(())
}

fn setup_row(
    ui: &mut Ui,
    parent: &Obj,
    key: &str,
    subtitle: &str,
    status: &str,
    step: Option<Step>,
    action: impl Fn(&mut Ui) -> Result + 'static,
) -> Result {
    let state = ui.s(status);
    let row = ui.row()?;
    ui.gravity(&row, 16)?;
    ui.pad(&row, 0, 12, 0, 12)?;
    let group = ui.column()?;
    label(ui, &group, key, 18.0, 0)?;
    if !subtitle.is_empty() {
        label(ui, &group, subtitle, 14.0, 2)?;
    }
    ui.weight(&row, &group, 0, WRAP, 1.0)?;
    let status = ui.text(&state, 15.0)?;
    ui.color(&status, ui.state.accent)?;
    ui.pad(&status, 12, 0, 0, 0)?;
    ui.add(&row, &status, WRAP, WRAP)?;
    if let Some(step) = step {
        ui.set_id(&row, step.id())?;
        ui.set_id(&status, step.id() + 1)?;
    }
    describe_status(ui, &row, key, subtitle, &state)?;
    ui.on_click(&row, action)?;
    ui.add(parent, &row, MATCH, WRAP)
}
fn describe_status(ui: &mut Ui, row: &Obj, key: &str, subtitle: &str, state: &str) -> Result {
    let mut speech = ui.s(key);
    if !subtitle.is_empty() {
        speech.push_str(". ");
        speech.push_str(&ui.s(subtitle));
    }
    if ui.state.sdk >= 30 {
        let text = ui.js(state)?;
        ui.env.call_method(
            row,
            "setStateDescription",
            "(Ljava/lang/CharSequence;)V",
            &[(&text).into()],
        )?;
    } else {
        speech.push_str(". ");
        speech.push_str(state);
    }
    ui.describe(row, &speech)
}
fn explanation(ui: &mut Ui, title: &str, body: &str) -> Result {
    ui.sheet(|ui, sheet| {
        let title = ui.s(title);
        let message = ui.s(body);
        sheet.title(ui, &title)?;
        sheet.message(ui, &message)
    })
}
fn pause(ui: &mut Ui) -> Result {
    use crate::calm::usage::Reading;
    if !ui.usage_granted() {
        return ui.usage_access_sheet();
    }
    ui.read_usage(|ui, reading| {
        if !ui.state.dialogs.is_empty() || ui.state.page != Page::Onboarding {
            return Ok(());
        }
        if reading == Reading::NoAccess {
            return ui.usage_access_sheet();
        }
        ui.sheet(|ui, sheet| {
            let title = ui.s("onboarding_row_slow_down");
            let body = ui.s("onboarding_pause_steps");
            sheet.title(ui, &title)?;
            sheet.message(ui, &body)?;
            if matches!(reading, Reading::Available(ref map) if !map.is_empty()) {
                let open = ui.s("onboarding_open_limits");
                sheet.row(ui, Row::new(&open), |ui| ui.limit_settings())?;
            } else {
                let empty = ui.s("onboarding_pause_no_usage");
                sheet.message(ui, &empty)?;
            }
            let later = ui.s("not_now");
            sheet.row(ui, Row::new(&later).dimmed(), |_| Ok(()))?;
            Ok(())
        })
    })
}
fn calm(ui: &mut Ui, parent: &Obj) -> Result {
    label(ui, parent, "onboarding_calm_title", 28.0, 0)?;
    label(ui, parent, "onboarding_calm_body", 18.0, 16)?;
    for step in STEPS {
        step.add(ui, parent)?;
    }
    label(ui, parent, "onboarding_footer", 14.0, 10)?;
    Step::Guide.add(ui, parent)?;
    let topics = ui.column()?;
    ui.set_id(&topics, GUIDE_TOPICS)?;
    show_guide(ui, &topics, ui.state.onboarding.guide)?;
    ui.add(parent, &topics, MATCH, WRAP)?;
    button(ui, parent, "onboarding_done", true, finish)
}

/// Build the topics on first expansion (including a restored open guide).
/// The same scroll view, toggle and actions survive subsequent toggles.
fn show_guide(ui: &mut Ui, topics: &Obj, expanded: bool) -> Result {
    if expanded {
        let built = ui
            .env
            .call_method(topics, "getChildCount", "()I", &[])?
            .i()? as usize;
        for key in GUIDES.into_iter().skip(built) {
            let topic = format!("onboarding_guide_{key}");
            let label = topic.clone();
            setup_row(
                ui,
                topics,
                &label,
                "",
                "onboarding_guide_read",
                None,
                move |ui| explanation(ui, &topic, &format!("{topic}_body")),
            )?;
        }
    }
    ui.env
        .call_method(
            topics,
            "setVisibility",
            "(I)V",
            &[if expanded { 0 } else { 8 }.into()],
        )?
        .v()
}

pub fn render(ui: &mut Ui) -> Result {
    let body = ui.column()?;
    let width = (ui.state.width as f32 / ui.state.density) as i32;
    let side = 32.max((width - 560) / 2);
    let short = ui.state.height < ui.dp(630);
    ui.pad(&body, side, if short { 32 } else { 76 }, side, 32)?;
    if ui.state.onboarding.calm {
        calm(ui, &body)?;
    } else {
        label(ui, &body, "onboarding_home_screen_title", 28.0, 0)?;
        label(ui, &body, "onboarding_home_screen_body", 18.0, 16)?;
        label(ui, &body, "onboarding_home_screen_reassure", 14.0, 8)?;
        let gap = ui.view("android/view/View")?;
        ui.add(&body, &gap, MATCH, ui.dp(32))?;
        button(ui, &body, "onboarding_set_home", true, request_home)?;
        button(ui, &body, "not_now", false, next)?;
    }
    let scroll = ui.scroll(&body)?;
    ui.background(&scroll, ui.state.surface)?;
    ui.show(&scroll)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guide_label_tracks_expansion_and_restoration_independently_of_setup_actions() {
        let mut state = State::from_flags(5, false);
        for (expanded, label) in [
            (true, "onboarding_guide_expanded"),
            (false, "onboarding_guide_collapsed"),
            (true, "onboarding_guide_expanded"),
        ] {
            state.guide = !state.guide;
            assert_eq!(state.guide, expanded);
            assert_eq!(state.guide_label(), label);
            state = State::from_flags(state.flags(), false);
            assert_eq!(state.guide_label(), label);
            assert!(state.calm && state.requested.is_some());
        }
    }

    #[test]
    fn recreation_keeps_setup_and_retries_and_respects_new_home_role() {
        for flags in 0..8 {
            assert_eq!(State::from_flags(flags, false).flags(), flags);
            assert_eq!(State::from_flags(flags, true).flags(), flags | 1);
        }
    }
}
