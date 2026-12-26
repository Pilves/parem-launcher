use std::sync::LazyLock;

const SAMPLES: usize = 64;
const MAX_DISTANCE: f64 = 0.14;
const MIN_MARGIN: f64 = 0.025;

type Point = [f64; 2];
type Path = [Point; SAMPLES];

/// Ordinals match GestureLetterRecognizer.Move. Only the current move
/// determines capture. Historical points still feed the final recognizer.
#[derive(Debug, PartialEq)]
pub(crate) enum Move {
    Wait,
    Start,
    AdvanceAnchor,
    Capture,
}

pub(crate) fn stroke_move(
    [start_x, start_y]: [f32; 2],
    [anchor_x, anchor_y]: [f32; 2],
    [x, y]: [f32; 2],
    threshold: f32,
    started: bool,
) -> Move {
    // Kotlin's Float hypot rounds the double result before each comparison.
    let length = |dx: f32, dy: f32| f64::from(dx).hypot(f64::from(dy)) as f32;
    if !started {
        return if length(x - start_x, y - start_y) >= threshold {
            Move::Start
        } else {
            Move::Wait
        };
    }

    let (bx, by) = (x - anchor_x, y - anchor_y);
    let len_b = length(bx, by);
    if len_b >= threshold * 0.7 {
        let (ax, ay) = (anchor_x - start_x, anchor_y - start_y);
        let cosine = (ax * bx + ay * by) / (length(ax, ay) * len_b);
        // Preserve the original rounded threshold, including a straight
        // swipe that changes direction by exactly 45 degrees.
        if cosine < 0.707 {
            Move::Capture
        } else {
            Move::AdvanceAnchor
        }
    } else {
        Move::Wait
    }
}

fn arc(from: f64, to: f64) -> [Point; 33] {
    std::array::from_fn(|i| {
        let angle = (from + (to - from) * i as f64 / 32.0).to_radians();
        [0.5 + 0.5 * angle.cos(), 0.5 + 0.5 * angle.sin()]
    })
}

// A, C, M and N each have two forms. They compete as one letter when deciding
// whether the best match is sufficiently far ahead of the next one.
static TEMPLATES: LazyLock<Vec<(char, Path)>> = LazyLock::new(|| {
    let path = |points: &[Point]| normalize(points, 0.0).expect("nondegenerate letter template");
    vec![
        ('A', path(&[[0., 1.], [0.5, 0.], [1., 1.]])),
        (
            'A',
            path(&[[0., 1.], [0.5, 0.], [1., 1.], [0.8, 0.6], [0.2, 0.6]]),
        ),
        ('C', path(&arc(-45., -315.))),
        (
            'C',
            path(&[
                [1., 0.],
                [0.25, 0.],
                [0., 0.25],
                [0., 0.75],
                [0.25, 1.],
                [1., 1.],
            ]),
        ),
        ('L', path(&[[0., 0.], [0., 1.], [1., 1.]])),
        (
            'M',
            path(&[[0., 1.], [0., 0.], [0.5, 0.65], [1., 0.], [1., 1.]]),
        ),
        (
            'M',
            path(&[[0., 1.], [0.25, 0.], [0.5, 0.7], [0.75, 0.], [1., 1.]]),
        ),
        ('N', path(&[[0., 1.], [0., 0.], [1., 1.], [1., 0.]])),
        (
            'N',
            path(&[[0., 0.], [0., 1.], [0., 0.], [1., 1.], [1., 0.]]),
        ),
        ('O', path(&arc(0., 360.))),
        (
            'S',
            path(&[
                [1., 0.1],
                [0.75, 0.],
                [0.25, 0.],
                [0., 0.2],
                [0.1, 0.4],
                [0.4, 0.5],
                [0.8, 0.6],
                [1., 0.8],
                [0.75, 1.],
                [0.25, 1.],
                [0., 0.9],
            ]),
        ),
        ('V', path(&[[0., 0.], [0.5, 1.], [1., 0.]])),
        (
            'W',
            path(&[[0., 0.], [0.25, 1.], [0.5, 0.3], [0.75, 1.], [1., 0.]]),
        ),
        ('Z', path(&[[0., 0.], [1., 0.], [0., 1.], [1., 1.]])),
    ]
});

// An O that stops a quarter short looks like a rounded L, V or A, depending
// on where it is open.
static OPEN_LOOPS: LazyLock<[Path; 3]> = LazyLock::new(|| {
    [(-90., -360.), (-135., -405.), (135., 405.)]
        .map(|(from, to)| normalize(&arc(from, to), 0.0).expect("nondegenerate open loop"))
});

/// A full overlay buffer keeps the even-numbered samples, making room
/// for more history without losing the start or truncating the stroke.
pub(crate) fn compact(coords: &mut [f64]) -> Option<usize> {
    let (points, tail) = coords.as_chunks_mut::<2>();
    if !tail.is_empty() {
        return None;
    }
    let kept = points.len().div_ceil(2);
    for i in 1..kept {
        points[i] = points[2 * i];
    }
    Some(kept * 2)
}

/// Recognize a single stroke of interleaved x,y coordinates in screen order.
/// Reject swipes, degenerate strokes and ambiguous matches before launching.
pub(crate) fn recognize(coords: &[f64]) -> Option<char> {
    let (points, tail) = coords.as_chunks::<2>();
    if !tail.is_empty() || points.len() < 3 || coords.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let [width, height] = dimensions(points);
    let size = width.max(height);
    if size <= 0.0 || width.min(height) / size < 0.18 {
        return None;
    }
    // A diagonal swipe spans both axes but barely exceeds the endpoint distance.
    let gap = distance(points[0], points[points.len() - 1]);
    let stroke = normalize(points, gap * 1.15)?;
    let mut best = [f64::INFINITY; 26];
    let mut open = f64::INFINITY;
    // Keep letters upright so e.g. M and W cannot rotate into one another.
    for degrees in [-15.0_f64, -7.5, 0.0, 7.5, 15.0] {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let rotated = stroke.map(|[x, y]| [x * cos - y * sin, x * sin + y * cos]);
        for &(letter, ref path) in TEMPLATES.iter() {
            if letter == 'O' && gap > size * 0.3 {
                continue;
            }
            let sum = &mut best[letter as usize - 'A' as usize];
            // Only a loop may start away from the template's first sample.
            let end = if letter == 'O' { SAMPLES } else { 1 };
            for offset in (0..end).step_by(4) {
                improve(rotated.iter(), path, offset, sum);
                improve(rotated.iter().rev(), path, offset, sum);
            }
        }
        for path in OPEN_LOOPS.iter() {
            improve(rotated.iter(), path, 0, &mut open);
            improve(rotated.iter().rev(), path, 0, &mut open);
        }
    }
    let scores = best.map(|sum| sum / SAMPLES as f64);
    // Opening the wrong app is worse than a miss.
    winner(scores).filter(|&letter| {
        !matches!(letter, 'A' | 'L' | 'V')
            || open / SAMPLES as f64 - scores[letter as usize - 'A' as usize] >= MIN_MARGIN
    })
}

fn winner(scores: [f64; 26]) -> Option<char> {
    let (mut best, mut second) = (f64::INFINITY, f64::INFINITY);
    let mut result = None;
    for (letter, score) in ('A'..='Z').zip(scores) {
        if score < best {
            second = best;
            best = score;
            result = Some(letter);
        } else {
            second = second.min(score);
        }
    }
    if best > MAX_DISTANCE || second - best < MIN_MARGIN {
        return None;
    }
    result
}

fn improve<'a>(
    points: impl Iterator<Item = &'a Point>,
    path: &Path,
    offset: usize,
    best: &mut f64,
) {
    // A path worse than even the weakest eligible winner plus the margin
    // cannot affect acceptance. Keep equality for the exact threshold case.
    let limit = best.min((MAX_DISTANCE + MIN_MARGIN) * SAMPLES as f64);
    let mut sum = 0.0;
    for (i, &[x, y]) in points.enumerate() {
        let [u, v] = path[(i + offset) % SAMPLES];
        let (dx, dy) = (x - u, y - v);
        // Normalized coordinates keep the squares small. All remaining
        // distances are nonnegative, so a losing path can stop here.
        sum += (dx * dx + dy * dy).sqrt();
        if sum > limit {
            return;
        }
    }
    *best = sum;
}

fn distance(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn dimensions(points: &[Point]) -> Point {
    let [mut left, mut top] = points[0];
    let [mut right, mut bottom] = points[0];
    for &[x, y] in &points[1..] {
        left = left.min(x);
        top = top.min(y);
        right = right.max(x);
        bottom = bottom.max(y);
    }
    [right - left, bottom - top]
}

// Equal arc-length samples following the $1 family's approach
// (https://depts.washington.edu/acelab/proj/dollar/), centered and scaled
// by the longest side of the sampled bounding box. A letter drawn narrower
// than it is tall also fills the width, as the templates do.
fn normalize(points: &[Point], min_length: f64) -> Option<Path> {
    let lengths: Vec<_> = points.windows(2).map(|p| distance(p[0], p[1])).collect();
    let total: f64 = lengths.iter().sum();
    // Reject even finite coordinates if computing the last target would overflow.
    if total <= 0.0 || total < min_length || !(total * (SAMPLES - 1) as f64).is_finite() {
        return None;
    }

    let mut segment = 0;
    let mut traversed = 0.0;
    let sampled: Path = std::array::from_fn(|i| {
        let target = total * i as f64 / (SAMPLES - 1) as f64;
        while segment + 1 < lengths.len() && traversed + lengths[segment] < target {
            traversed += lengths[segment];
            segment += 1;
        }
        let ratio = if lengths[segment] == 0.0 {
            0.0
        } else {
            ((target - traversed) / lengths[segment]).clamp(0.0, 1.0)
        };
        let [x, y] = points[segment];
        let [u, v] = points[segment + 1];
        [x + (u - x) * ratio, y + (v - y) * ratio]
    });

    let [width, height] = dimensions(&sampled);
    let scale = width.max(height);
    if scale <= 0.0 {
        return None;
    }
    // A stroke thinner than this is closer to a swipe. Keep its shape.
    let scale_x = if width < height * 0.4 { scale } else { width };
    let cx = sampled.iter().map(|p| p[0]).sum::<f64>() / SAMPLES as f64;
    let cy = sampled.iter().map(|p| p[1]).sum::<f64>() / SAMPLES as f64;
    if !cx.is_finite() || !cy.is_finite() {
        return None;
    }
    Some(sampled.map(|[x, y]| [(x - cx) / scale_x, (y - cy) / scale]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_keeps_xy_pairs_and_the_initial_point() {
        let mut coords = [1., 2., 3., 4., 5., 6., 7., 8., 9., 10.];
        assert_eq!(compact(&mut coords), Some(6));
        assert_eq!(&coords[..6], &[1., 2., 5., 6., 9., 10.]);
        assert_eq!(compact(&mut coords[..6]), Some(4));
        assert_eq!(&coords[..4], &[1., 2., 9., 10.]);
        assert_eq!(compact(&mut coords[..3]), None);
        assert_eq!(compact(&mut []), Some(0));
    }

    #[test]
    fn drag_starts_at_the_rounded_float_distance_and_ignores_a_stale_anchor() {
        let start = |x, y| stroke_move([0., 0.], [50., 70.], [x, y], 30., false);
        assert_eq!(start(30_f32.next_down(), 0.), Move::Wait);
        assert_eq!(start(30_f32.next_down(), 0.009), Move::Start);
        assert_eq!(start(18., 24.), Move::Start);
        assert_eq!(start(f32::NAN, 1.), Move::Wait);
    }

    #[test]
    fn only_a_long_enough_turn_takes_a_swipe_away_from_the_listener() {
        let turn = |x, y| stroke_move([-30., 0.], [0., 0.], [x, y], 30., true);
        assert_eq!(turn(0., 21_f32.next_down()), Move::Wait);
        assert_eq!(turn(0., 21.), Move::Capture);
        assert_eq!(turn(-21., 0.), Move::Capture);
        assert_eq!(turn(21., 0.), Move::AdvanceAnchor);
        assert_eq!(turn(21., 21.), Move::AdvanceAnchor);
        assert_eq!(turn(21., 21.01), Move::Capture);
        assert_eq!(turn(0., f32::NAN), Move::Wait);
    }

    #[test]
    fn handwritten_strokes_work_in_either_direction() {
        let strokes: &[(char, &[f64])] = &[
            (
                'A',
                &[12., 190., 38., 136., 91., 10., 131., 79., 185., 190.],
            ),
            (
                'C',
                &[
                    173., 28., 136., 11., 66., 19., 22., 56., 10., 105., 22., 155., 65., 188.,
                    126., 191., 181., 165.,
                ],
            ),
            (
                'L',
                &[
                    15., 11., 19., 78., 13., 177., 23., 189., 78., 192., 171., 186.,
                ],
            ),
            (
                'M',
                &[10., 188., 13., 14., 91., 132., 175., 15., 181., 190.],
            ),
            ('N', &[10., 190., 16., 12., 64., 68., 172., 188., 177., 12.]),
            // The left side downwards first, then back up.
            ('N', &[10., 12., 14., 188., 18., 14., 176., 190., 180., 12.]),
            (
                'S',
                &[
                    178., 25., 147., 10., 58., 15., 14., 47., 21., 76., 67., 99., 143., 122., 178.,
                    157., 145., 185., 51., 192., 12., 168.,
                ],
            ),
            (
                'V',
                &[
                    12., 10., 39., 69., 87., 184., 102., 187., 147., 76., 180., 12.,
                ],
            ),
            ('W', &[10., 12., 52., 187., 93., 69., 138., 190., 179., 16.]),
            (
                'Z',
                &[
                    13., 13., 89., 16., 183., 11., 107., 98., 13., 182., 89., 186., 180., 182.,
                ],
            ),
        ];
        let (sin, cos) = 12.0_f64.to_radians().sin_cos();
        for &(letter, stroke) in strokes {
            assert_eq!(recognize(stroke), Some(letter));
            let (points, _) = stroke.as_chunks::<2>();
            let reversed: Vec<_> = points
                .iter()
                .rev()
                .map(|[x, y]| [x * 0.3 + 420., y * 0.3 - 73.])
                .collect();
            assert_eq!(recognize(reversed.as_flattened()), Some(letter));
            let mut dense = Vec::new();
            for pair in points.windows(2) {
                let [x, y] = pair[0];
                let [u, v] = pair[1];
                for i in 0..=24 {
                    let t = i as f64 / 24.;
                    let (a, b) = (x + (u - x) * t, y + (v - y) * t);
                    dense.push([a * cos - b * sin, a * sin + b * cos]);
                }
            }
            assert_eq!(recognize(dense.as_flattened()), Some(letter));
            let narrow: Vec<_> = points.iter().map(|[x, y]| [x * 0.5, *y]).collect();
            assert_eq!(recognize(narrow.as_flattened()), Some(letter));
        }
    }

    #[test]
    fn upright_ovals_and_narrow_n_strokes_match_until_they_resemble_a_swipe() {
        let oval = |width: f64| -> Vec<Point> {
            (0..=64)
                .map(|i| {
                    let a = (i as f64 * 360. / 64.).to_radians();
                    [width * a.cos(), 100. * a.sin()]
                })
                .collect()
        };
        let n = |width: f64| [[0., 100.], [0., 0.], [width, 100.], [width, 0.]];
        for width in [100., 66., 50., 41.] {
            assert_eq!(recognize(oval(width).as_flattened()), Some('O'), "{width}");
            assert_eq!(recognize(n(width).as_flattened()), Some('N'), "{width}");
        }
        assert_eq!(recognize(oval(30.).as_flattened()), None);
        assert_eq!(recognize(n(30.).as_flattened()), None);
    }

    #[test]
    fn an_unfinished_o_never_opens_the_app_of_an_angular_letter() {
        for width in [60_f64, 80., 100.] {
            for sweep in (240..=320).step_by(20) {
                for start in (0..360).step_by(15) {
                    for turn in [-1_f64, 1.] {
                        let stroke: Vec<Point> = (0..=32)
                            .map(|i| {
                                let along = f64::from(sweep) * f64::from(i) / 32.;
                                let a = (f64::from(start) + turn * along).to_radians();
                                [width * a.cos(), 100. * a.sin()]
                            })
                            .collect();
                        let letter = recognize(stroke.as_flattened());
                        assert!(
                            matches!(letter, None | Some('C' | 'O')),
                            "{letter:?} {width} {sweep} {start} {turn}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn rejects_finite_coordinates_that_overflow_resampling() {
        let stroke = [
            4.23e307, -6.94e306, 4.356e307, -1.69e306, 4.479e307, -5.23e306, 4.614e307, -1.6e306,
            4.737e307, -6.82e306,
        ];
        assert_eq!(recognize(&stroke), None);
    }

    #[test]
    fn loops_allow_arbitrary_start_points_and_repeated_samples() {
        for start in [0., 37., 91., 213.] {
            let mut points: Vec<_> = (0..=512)
                .map(|i| {
                    let a = (start + (i / 2) as f64 * 360. / 256.).to_radians();
                    [80. * a.cos(), 100. * a.sin()]
                })
                .collect();
            assert_eq!(recognize(points.as_flattened()), Some('O'));
            points.reverse();
            assert_eq!(recognize(points.as_flattened()), Some('O'));
        }
    }

    #[test]
    fn rejects_swipes_scribbles_and_invalid_coordinates() {
        for stroke in [
            &[][..],
            &[0.; 60],
            &[0., 0., 1., 1.],
            &[0., 0., 1., 1., 0., 2., 3.],
            &[0., 0., 40., 41., 100., 100.],
            &[0., 0., 2., 80., 0., 200.],
            &[0., 0., 100., 100., 0., 0.],
            &[
                0., 0., 100., 100., 0., 100., 100., 0., 0., 0., 50., 100., 100., 50.,
            ],
            // Filling the width must not turn narrow scribbles into letters.
            &[
                0., 0., 60., 100., 0., 100., 60., 0., 0., 0., 30., 100., 60., 50.,
            ],
            &[0., 0., 90., 40., 0., 80., 90., 120., 0., 160., 90., 200.],
            &[0., 0., 80., 100., 0., 200.],
            &[f64::NAN, 0., 1., 1., 2., 0.],
            &[0., 0., 1., 1., 2., f64::INFINITY],
            &[f64::MAX, 0., 0., 1., -f64::MAX, 0.],
        ] {
            assert_eq!(recognize(stroke), None, "{stroke:?}");
        }
    }

    #[test]
    fn enforces_distance_and_margin_thresholds_inclusively() {
        let mut scores = [f64::INFINITY; 26];
        scores[0] = MAX_DISTANCE;
        assert_eq!(winner(scores), Some('A'));
        scores[0] += 1e-9;
        assert_eq!(winner(scores), None);
        scores[0] = 0.0;
        scores[2] = MIN_MARGIN;
        assert_eq!(winner(scores), Some('A'));
        scores[2] -= 1e-9;
        assert_eq!(winner(scores), None);
        scores[2] = 0.0;
        assert_eq!(winner(scores), None);
    }
}
