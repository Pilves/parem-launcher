//! The launch gate (ui/BadHabitDialogs.gateLaunch, helper/LaunchGate): Focus blocks
//! before the mindful pause or the limit warning. Focus is checked afresh after every
//! wait, never combined from two snapshots.
use super::{ID_PAUSE_ROW, bidi, duration, fill, focus, grayscale, limits, usage::Reading};
use crate::{App, Page, Result, Ui, policy, sheet::Row, wellbeing};
use std::{cell::Cell, rc::Rc};

type Action = Rc<dyn Fn(&mut Ui) -> Result>;
/// The countdown line for the seconds left.
type Waiting = Box<dyn Fn(&mut Ui, i32) -> String>;

const BLOCK: i32 = 0;
const OPEN: i32 = 1;
const LIMIT_WARNING: i32 = 2;
const PAUSE: i32 = 3;
const DELAY_SECONDS: i32 = 5;

/// One launch going through the gate.
struct Launch {
    label: String,
    package: String,
    private_user: Option<i32>,
    limit: Option<i32>,
    pause: bool,
    page: Page,
    visit: u32,
    open: Action,
}

impl Launch {
    /// isActive: the user has not left the page that asked.
    fn alive(&self, ui: &Ui) -> bool {
        ui.state.visit == self.visit
    }
    /// The drawer's onCancel: backing out returns home rather than leaving the drawer open.
    fn cancel(&self, ui: &mut Ui) -> Result {
        if self.alive(ui) && matches!(self.page, Page::Drawer | Page::Hidden) {
            ui.go(Page::Home)?;
        }
        Ok(())
    }
    /// Gesture letters pass no name; show the app's label rather than its package.
    fn name(&self, ui: &Ui) -> String {
        if !self.label.is_empty() {
            return self.label.clone();
        }
        ui.app(&self.package)
            .map_or_else(|| self.package.clone(), |app| ui.label(&app))
    }
}

/// App and shortcut taps without a pause or limit close the launch drawer
/// even if Focus refuses the launch. Package-only actions (e.g. web
/// search) and attempts already handled by a limit/pause stay in place.
fn close_on_block(page: Page, app_label: Option<&str>, configured: bool) -> bool {
    app_label.is_some() && !configured && matches!(page, Page::Drawer | Page::Hidden)
}

pub(super) fn gate(ui: &mut Ui, app: Option<&App>, package: &str, open: Action) -> Result {
    ui.cancel_launch();
    let app_label = app.map(|a| a.label.as_str());
    let own_profile = app.is_none_or(|a| a.user == ui.state.user);
    let allowed = focus::allowed(ui, package)?;
    // Usage is readable only for this profile, so another profile's copy keeps its pause
    let configured_limit = limits::limit(ui, package);
    let limit = configured_limit.filter(|_| own_profile);
    let pause = limits::has_pause(ui, package);
    let gated = limit.is_some() || pause;
    match policy::launch(allowed, gated, false, false) {
        BLOCK => {
            focus::show_blocked(ui)?;
            if close_on_block(
                ui.state.page,
                app_label,
                configured_limit.is_some() || pause,
            ) {
                ui.go(Page::Home)?;
            }
            return Ok(());
        }
        OPEN if !gated => return open(ui),
        _ => {}
    }
    let launch = Rc::new(Launch {
        label: app.map(|a| ui.label(a)).unwrap_or_default(),
        package: package.to_owned(),
        private_user: app.filter(|a| a.private).map(|a| a.user),
        limit,
        pause,
        page: ui.state.page,
        visit: ui.state.visit,
        open,
    });
    if limit.is_none() {
        // A pause-only app has no limit to measure against
        return measured(ui, &launch, None);
    }
    // A redraw of this page can keep the tap. A newer launch or a pause
    // must discard an in-flight answer, even after returning to the same page.
    let epoch = ui.state.launch_epoch;
    ui.persistent(|ui| {
        ui.read_usage(move |ui, reading| {
            if !ui.state.resumed || epoch != ui.state.launch_epoch {
                return Ok(());
            }
            measured(ui, &launch, Some(reading))
        })
    })
}

fn measured(ui: &mut Ui, launch: &Rc<Launch>, reading: Option<Reading>) -> Result {
    if !launch.alive(ui) {
        return Ok(());
    }
    let reading = match reading {
        Some(_) if !ui.usage_granted() => Some(Reading::NoAccess),
        other => other,
    };
    let usage_ms = match &reading {
        None => 0,
        Some(Reading::Available(usage)) => usage.get(&launch.package).copied().unwrap_or(0),
        Some(other) => return unmeasured(ui, launch, other),
    };
    let minutes = usage_ms / 60_000;
    let over = launch
        .limit
        .is_some_and(|limit| minutes >= i64::from(limit));
    // Recheck Focus after waiting for usage. Only a visible warning or
    // pause needs an app label, BidiFormatter or a continuation.
    let allowed = focus::allowed(ui, &launch.package)?;
    let decision = policy::launch(allowed, true, launch.pause, over);
    match decision {
        BLOCK => return focus::show_blocked(ui),
        LIMIT_WARNING | PAUSE => {}
        _ => return (launch.open)(ui),
    }
    let name = launch.name(ui);
    let label = bidi(ui, &name)?;
    let warning = match launch.limit {
        Some(limit) if over => {
            let used = duration(ui, minutes * 60_000)?;
            let limit = duration(ui, i64::from(limit) * 60_000)?;
            Some(fill(&ui.s("app_limit_warning"), &[&label, &used, &limit]))
        }
        _ => None,
    };
    // Opening past the limit is the "after a limit" grayscale trigger
    let open_over: Action = {
        let launch = launch.clone();
        Rc::new(move |ui| {
            if !launch.alive(ui) {
                return Ok(());
            }
            if !focus::allowed(ui, &launch.package)? {
                return focus::show_blocked(ui);
            }
            if over {
                grayscale::on_limit_override(ui)?;
            }
            (launch.open)(ui)
        })
    };
    if decision == PAUSE {
        mindful_pause(ui, launch, &label, warning, open_over)
    } else {
        limit_warning(ui, launch, warning.unwrap_or_default(), open_over)
    }
}

fn limit_warning(ui: &mut Ui, launch: &Rc<Launch>, warning: String, open_over: Action) -> Result {
    let back = ui.s("go_back");
    let anyway = ui.s("open_anyway");
    let continued = Rc::new(Cell::new(false));
    ui.sheet(|ui, sheet| {
        sheet.message(ui, &warning)?;
        sheet.row(ui, Row::new(&back), |_| Ok(()))?;
        let c = continued.clone();
        sheet.row(ui, Row::new(&anyway).dimmed().keep_open(), move |ui| {
            // Before the dismiss reaches on_dismiss
            c.set(true);
            ui.dismiss()?;
            open_over(ui)
        })?;
        let l = launch.clone();
        sheet.on_dismiss(move |ui| {
            if continued.get() {
                Ok(())
            } else {
                l.cancel(ui)
            }
        });
        Ok(())
    })
}

/// Usage could not be read: say so, and let the user go back, fix access or open anyway.
fn unmeasured(ui: &mut Ui, launch: &Rc<Launch>, reading: &Reading) -> Result {
    let message = ui.s(if *reading == Reading::NoAccess {
        "limit_usage_access_missing"
    } else {
        "limit_usage_unavailable"
    });
    let back = ui.s("go_back");
    let settings = ui.s("usage_access_open_settings");
    let anyway = ui.s("open_anyway");
    let continued = Rc::new(Cell::new(false));
    ui.sheet(|ui, sheet| {
        sheet.message(ui, &message)?;
        sheet.row(ui, Row::new(&back), |_| Ok(()))?;
        let l = launch.clone();
        sheet.row(ui, Row::new(&settings), move |ui| {
            if l.alive(ui) {
                super::open_usage_settings(ui)?;
            }
            Ok(())
        })?;
        let (l, c) = (launch.clone(), continued.clone());
        sheet.row(ui, Row::new(&anyway).dimmed().keep_open(), move |ui| {
            c.set(true);
            ui.dismiss()?;
            if !l.alive(ui) {
                return l.cancel(ui);
            }
            if !focus::allowed(ui, &l.package)? {
                return focus::show_blocked(ui);
            }
            if !l.pause {
                return (l.open)(ui);
            }
            let name = l.name(ui);
            let label = bidi(ui, &name)?;
            let after = l.clone();
            let proceed: Action = Rc::new(move |ui| {
                if !after.alive(ui) {
                    after.cancel(ui)
                } else if !focus::allowed(ui, &after.package)? {
                    focus::show_blocked(ui)
                } else {
                    (after.open)(ui)
                }
            });
            mindful_pause(ui, &l, &label, None, proceed)
        })?;
        let (l, c) = (launch.clone(), continued);
        sheet.on_dismiss(move |ui| if c.get() { Ok(()) } else { l.cancel(ui) });
        Ok(())
    })
}

fn mindful_pause(
    ui: &mut Ui,
    launch: &Rc<Launch>,
    label: &str,
    note: Option<String>,
    proceed: Action,
) -> Result {
    let question = fill(&ui.s("mindful_pause_question"), &[label]);
    let wait = ui.s("mindful_pause_wait");
    let ready = fill(&ui.s("mindful_pause_open"), &[label]);
    let name = label.to_owned();
    let l = launch.clone();
    show_pause(
        ui,
        Pause {
            question,
            note,
            waiting: Box::new(move |ui, left| {
                fill(&wait, &[&name, &super::number(ui, i64::from(left))])
            }),
            ready,
            proceed,
            cancel: Rc::new(move |ui| l.cancel(ui)),
        },
        false,
    )?;
    if let Some(user) = launch.private_user {
        crate::drawer::mark_private_sheet(ui, user)?;
    }
    Ok(())
}

/// BadHabitDialogs.showPause: a countdown, then a dimmed way through, with the calm
/// choice first. A pause, never a block.
pub(super) struct Pause {
    pub question: String,
    pub note: Option<String>,
    pub waiting: Waiting,
    pub ready: String,
    pub proceed: Action,
    /// Runs on "Go back", Back and swipe-down.
    pub cancel: Action,
}

struct Running {
    serial: u64,
    pause: Pause,
    start: Cell<Option<i64>>,
    done: Cell<bool>,
    proceeded: Cell<bool>,
}

pub(super) fn show_pause(ui: &mut Ui, pause: Pause, over_parent: bool) -> Result {
    ui.state.calm.pause += 1;
    let running = Rc::new(Running {
        serial: ui.state.calm.pause,
        pause,
        start: Cell::new(None),
        done: Cell::new(false),
        proceeded: Cell::new(false),
    });
    let back = ui.s("go_back");
    super::open_sheet(ui, over_parent, |ui, sheet| {
        let p = &running.pause;
        sheet.message(ui, &p.question)?;
        if let Some(note) = &p.note {
            sheet.message(ui, note)?;
        }
        sheet.row(ui, Row::new(&back), |_| Ok(()))?;
        // A plain row: a tap during the countdown must do nothing
        let first = (p.waiting)(ui, DELAY_SECONDS);
        let row = super::line(ui, &first, false)?;
        let muted = ui.state.muted;
        ui.color(&row, muted)?;
        ui.set_id(&row, ID_PAUSE_ROW)?;
        ui.pad(&row, 24, 14, 24, 14)?;
        let min = ui.dp(48);
        super::call_int(ui, &row, "setMinimumHeight", min)?;
        sheet.view(ui, &row)?;
        let r = running.clone();
        sheet.on_dismiss(move |ui| {
            r.done.set(true);
            if r.proceeded.get() {
                Ok(())
            } else {
                (r.pause.cancel)(ui)
            }
        });
        // Post inside the sheet scope so every tick and the eventual ready
        // button are released on dismissal, even for an activity-scoped launch.
        ui.after(0, move |ui| tick(ui, &running))
    })
}

/// The clock starts on the first main-loop turn after the sheet is shown, so a busy
/// main thread does not use up the pause before it is seen.
fn tick(ui: &mut Ui, r: &Rc<Running>) -> Result {
    if r.done.get() || r.serial != ui.state.calm.pause {
        return Ok(());
    }
    let row = ui.find(ID_PAUSE_ROW)?;
    if row.is_null() {
        return Ok(());
    }
    let now = super::elapsed(ui.env)?;
    let start = r.start.get().unwrap_or(now);
    r.start.set(Some(start));
    let elapsed = now - start;
    let left = wellbeing::pause_tick(elapsed, DELAY_SECONDS, false);
    if left > 0 {
        let text = (r.pause.waiting)(ui, left);
        ui.set_text(&row, &text)?;
        let next = r.clone();
        return ui.after(
            i64::from(wellbeing::pause_tick(elapsed, DELAY_SECONDS, true)),
            move |ui| tick(ui, &next),
        );
    }
    // Live only for this one change: the countdown ticks above stay silent
    super::call_int(ui, &row, "setAccessibilityLiveRegion", 1)?;
    ui.set_text(&row, &r.pause.ready)?;
    super::tappable(ui, &row)?;
    let r = r.clone();
    ui.on_click(&row, move |ui| {
        if r.done.get() {
            return Ok(());
        }
        // Before the dismiss reaches on_dismiss
        r.proceeded.set(true);
        ui.dismiss()?;
        (r.pause.proceed)(ui)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_returns_only_an_ungated_drawer_app_to_home() {
        for page in [Page::Drawer, Page::Hidden] {
            assert!(close_on_block(page, Some("Clock"), false));
            assert!(!close_on_block(page, Some("Clock"), true));
            assert!(!close_on_block(page, None, false));
        }
        for page in [Page::Home, Page::Picker, Page::Settings, Page::Onboarding] {
            assert!(!close_on_block(page, Some("Clock"), false));
        }
    }
}
