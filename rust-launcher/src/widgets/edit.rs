//! A page with widgets has two states. Normally a drag that starts on a
//! widget's bar belongs to the page and nothing resizes. In edit mode the bars
//! resize and reorder until the next Back, tap, sheet, page change or stop.
//! The state is never saved.
use super::{Store, Surface, views};
use crate::{Result, Ui, home};

/// What a touch on a bar does. It is settled when the finger lands, so a
/// resize cannot turn into a swipe when edit mode ends under the finger.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Grip {
    #[default]
    Swipe,
    Resize,
    /// Edit mode ended first. The rest of the touch does nothing.
    Spent,
}

impl Grip {
    pub(super) fn next(self, action: i32, editing: bool) -> Self {
        match (action, self) {
            (0, _) if editing => Self::Resize,
            (0, _) => Self::Swipe,
            (_, Self::Resize) if !editing => Self::Spent,
            _ => self,
        }
    }
}

/// What holding a bar still does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Held {
    Options,
    Reorder,
    /// Only the drag that follows counts. A sheet would end edit mode.
    Wait,
}

pub(super) fn held(editing: bool, can_reorder: bool) -> Held {
    match (editing, can_reorder) {
        (false, _) => Held::Options,
        (true, true) => Held::Reorder,
        (true, false) => Held::Wait,
    }
}

pub(super) fn start_editing(ui: &mut Ui) -> Result {
    let Some(surface) = Surface::for_page(ui.state.page) else {
        return Ok(());
    };
    let count = Store::read(ui).visible(surface).len();
    if count == 0 {
        return Ok(());
    }
    ui.state.widgets.editing = true;
    views::style_bars(ui)?;
    // Without animations a hold cannot reorder. Do not promise it.
    let reorder = surface == Surface::Space && count > 1 && !ui.still()?;
    home::message(
        ui,
        if reorder {
            "widget_drag_hint"
        } else {
            "widget_resize_hint"
        },
    )
}

/// True if edit mode was on. A resize under the finger is undone, as when
/// Android takes the touch away.
pub(crate) fn stop_editing(ui: &mut Ui) -> Result<bool> {
    if !std::mem::take(&mut ui.state.widgets.editing) {
        return Ok(false);
    }
    // The opening sheet must not own what the page schedules here.
    ui.screen(|ui| {
        if let Some(cancel) = ui.state.widgets.resizing.take() {
            cancel(ui)?;
        }
        views::style_bars(ui)
    })?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_resizes_only_when_the_finger_lands_in_edit_mode() {
        let touch = |modes: [bool; 4]| {
            let mut grip = Grip::default();
            [0, 2, 2, 1]
                .into_iter()
                .zip(modes)
                .map(move |(action, on)| {
                    grip = grip.next(action, on);
                    grip
                })
        };
        let all = |grip: Grip| [grip; 4];
        assert!(touch([false; 4]).eq(all(Grip::Swipe)));
        assert!(touch([true; 4]).eq(all(Grip::Resize)));
        // Entering edit mode never changes a touch that is already down.
        assert!(touch([false, true, true, true]).eq(all(Grip::Swipe)));
        assert!(touch([true, true, false, false]).eq([
            Grip::Resize,
            Grip::Resize,
            Grip::Spent,
            Grip::Spent
        ]));
        // The next touch starts over.
        assert_eq!(Grip::Spent.next(0, false), Grip::Swipe);
        assert_eq!(Grip::Spent.next(0, true), Grip::Resize);
    }

    #[test]
    fn a_hold_opens_the_options_outside_edit_mode_and_never_in_it() {
        for can_reorder in [false, true] {
            assert_eq!(held(false, can_reorder), Held::Options);
        }
        assert_eq!(held(true, true), Held::Reorder);
        assert_eq!(held(true, false), Held::Wait);
    }
}
