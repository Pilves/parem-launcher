//! Pulling a sheet down closes it, as long as its content is scrolled to the top.
use crate::Touch;

const DOWN: i32 = 0;
const UP: i32 = 1;
const MOVE: i32 = 2;
/// Pixels per second and share of the height, as in Material's BottomSheetBehavior.
const FLING: f32 = 500.;
const RELEASED_LOW: f32 = 0.5;
/// A finger that rested this long before lifting did not fling.
const REST_MS: i64 = 100;

#[derive(Default)]
pub(super) struct Drag {
    /// Where the finger went down, or last was while the content could still scroll up.
    from: Option<(f32, f32)>,
    /// Zero for the rest of a gesture that the scrolling content had already claimed.
    slop: f32,
    /// Finger height at which the sheet began to follow.
    base: Option<f32>,
    last: (i64, f32),
    speed: f32,
}

#[derive(Debug, PartialEq)]
pub(super) enum Pull {
    /// Not a pull: the touched view handles the event itself.
    Pass,
    Start,
    Move(f32),
    Settle,
    Close,
}

impl Drag {
    // Once a pull is in progress, moving it needs no more layout queries.
    pub(super) fn needs_top(&self, touch: &Touch) -> bool {
        touch.action == MOVE && self.base.is_none()
    }
    pub(super) fn needs_height(&self, touch: &Touch) -> bool {
        touch.action == UP && self.base.is_some()
    }

    pub(super) fn step(&mut self, touch: &Touch, at_top: bool, slop: f32, height: f32) -> Pull {
        let (x, y) = (touch.raw_x, touch.raw_y);
        match (touch.action, self.base) {
            (DOWN, _) => {
                *self = Self {
                    from: Some((x, y)),
                    slop,
                    ..Self::default()
                };
                Pull::Pass
            }
            (MOVE, None) => {
                let Some(from) = self.from.filter(|_| at_top) else {
                    self.from = Some((x, y));
                    return Pull::Pass;
                };
                let down = y - from.1;
                if down <= self.slop || down < (x - from.0).abs() {
                    return Pull::Pass;
                }
                self.base = Some(y);
                self.last = (touch.time, y);
                Pull::Start
            }
            (MOVE, Some(base)) => {
                let elapsed = (touch.time - self.last.0).max(1) as f32;
                self.speed = (y - self.last.1) / elapsed * 1000.;
                self.last = (touch.time, y);
                Pull::Move((y - base).max(0.))
            }
            (action, Some(base)) => {
                let flung = self.speed > FLING && touch.time - self.last.0 < REST_MS;
                let low = y - base > height * RELEASED_LOW;
                *self = Self::default();
                if action == UP && (flung || low) {
                    Pull::Close
                } else {
                    Pull::Settle
                }
            }
            _ => {
                *self = Self::default();
                Pull::Pass
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CANCEL: i32 = 3;
    fn touch(action: i32, x: f32, y: f32, time: i64) -> Touch {
        Touch {
            action,
            raw_x: x,
            raw_y: y,
            time,
        }
    }
    fn play(drag: &mut Drag, at_top: bool, steps: &[(i32, f32, f32, i64)]) -> Vec<Pull> {
        steps
            .iter()
            .map(|&(action, x, y, time)| {
                let t = touch(action, x, y, time);
                let top = drag.needs_top(&t) && at_top;
                let height = if drag.needs_height(&t) { 400. } else { 0. };
                drag.step(&t, top, 8., height)
            })
            .collect()
    }

    #[test]
    fn only_scroll_handoff_and_releasing_a_pull_query_the_view() {
        let mut drag = Drag::default();
        for (action, y, top, height) in [
            (DOWN, 0., false, false),
            (UP, 0., false, false),
            (DOWN, 0., false, false),
            (MOVE, 10., true, false),
            (MOVE, 20., false, false),
            (UP, 20., false, true),
        ] {
            let t = touch(action, 0., y, 0);
            assert_eq!(drag.needs_top(&t), top);
            assert_eq!(drag.needs_height(&t), height);
            drag.step(&t, top, 8., 400.);
        }
    }

    #[test]
    fn a_tap_and_a_sideways_or_upward_move_stay_with_the_row() {
        for (x, y) in [(0., 8.), (30., 20.), (0., -60.)] {
            let pulls = play(
                &mut Drag::default(),
                true,
                &[(DOWN, 0., 0., 0), (MOVE, x, y, 10), (UP, x, y, 20)],
            );
            assert_eq!(pulls, [Pull::Pass, Pull::Pass, Pull::Pass]);
        }
    }

    #[test]
    fn a_slow_short_pull_settles_and_a_low_or_fast_one_closes() {
        let start = [(DOWN, 0., 0., 0), (MOVE, 0., 10., 10)];
        let slow = [(MOVE, 0., 60., 1000), (UP, 0., 60., 1010)];
        let low = [(MOVE, 0., 230., 3000), (UP, 0., 230., 3010)];
        let fast = [(MOVE, 0., 60., 40), (UP, 0., 60., 45)];
        let rested = [(MOVE, 0., 60., 40), (UP, 0., 60., 900)];
        for (end, by, last) in [
            (slow, 50., Pull::Settle),
            (low, 220., Pull::Close),
            (fast, 50., Pull::Close),
            (rested, 50., Pull::Settle),
        ] {
            let mut drag = Drag::default();
            assert_eq!(play(&mut drag, true, &start), [Pull::Pass, Pull::Start]);
            assert_eq!(play(&mut drag, true, &end), [Pull::Move(by), last]);
            assert!(drag.base.is_none());
        }
    }

    #[test]
    fn a_cancelled_pull_never_closes() {
        let mut drag = Drag::default();
        play(
            &mut drag,
            true,
            &[(DOWN, 0., 0., 0), (MOVE, 0., 10., 10), (MOVE, 0., 390., 20)],
        );
        assert_eq!(
            play(&mut drag, true, &[(CANCEL, 0., 390., 21)]),
            [Pull::Settle]
        );
    }

    #[test]
    fn a_scroll_turns_into_a_pull_only_at_the_top() {
        let mut drag = Drag::default();
        // The scroll view took the gesture over, so there is no DOWN.
        let scrolling = [(MOVE, 0., 100., 0), (MOVE, 0., 140., 10)];
        assert_eq!(play(&mut drag, false, &scrolling), [Pull::Pass, Pull::Pass]);
        let pulling = [(MOVE, 0., 141., 20), (MOVE, 0., 161., 30)];
        assert_eq!(
            play(&mut drag, true, &pulling),
            [Pull::Start, Pull::Move(20.)]
        );
    }

    #[test]
    fn pushing_back_up_stops_at_the_resting_place() {
        let mut drag = Drag::default();
        play(&mut drag, true, &[(DOWN, 0., 0., 0), (MOVE, 0., 10., 10)]);
        assert_eq!(
            play(&mut drag, true, &[(MOVE, 0., -50., 20)]),
            [Pull::Move(0.)]
        );
    }
}
