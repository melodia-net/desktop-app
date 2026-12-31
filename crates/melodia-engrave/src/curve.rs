//! The shapes of slurs and ties.

use melodia_model::Length;

use crate::ink::{Profile, sp};
use crate::{PathStep, Point};

/// A curve with one bow, from left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Curve {
    pub(crate) start: Point,
    pub(crate) control_start: Point,
    pub(crate) control_end: Point,
    pub(crate) end: Point,
}

/// Curves are measured at this many places.
const PARTS: i32 = 32;

impl Curve {
    /// A curve that rises to `height` above the line between its ends, or below
    /// it. The controls are `inset` hundredths of the width from the ends.
    pub(crate) fn new(start: Point, end: Point, height: Length, above: bool, inset: i32) -> Self {
        let width = end.x - start.x;
        // The bow of a cubic curve reaches three quarters of the way to its
        // controls.
        let bow = height.scale(4, 3);
        let bow = if above { -bow } else { bow };
        let slant = end.y - start.y;
        // A steep curve leans over, so that both halves look alike.
        let steep = slant.abs() + width;
        let lean = -bow.scale(slant.units(), steep.units().max(1)).scale(4, 5);
        let control = |hundredths| Point {
            x: start.x + width.scale(hundredths, 100) + lean,
            y: start.y + slant.scale(hundredths, 100) + bow,
        };
        Self {
            start,
            control_start: control(inset),
            control_end: control(100 - inset),
            end,
        }
    }

    /// A point on the curve, `part` of [`PARTS`] along.
    fn at(&self, part: i32) -> Point {
        let (t, s) = (i64::from(part), i64::from(PARTS - part));
        let whole = i64::from(PARTS).pow(3);
        let mix = |a: Length, b: Length, c: Length, d: Length| {
            let value = |length: Length| i64::from(length.units());
            let sum = s * s * s * value(a)
                + 3 * s * s * t * value(b)
                + 3 * s * t * t * value(c)
                + t * t * t * value(d);
            Length::from_units(i32::try_from(sum / whole).unwrap_or(0))
        };
        Point {
            x: mix(
                self.start.x,
                self.control_start.x,
                self.control_end.x,
                self.end.x,
            ),
            y: mix(
                self.start.y,
                self.control_start.y,
                self.control_end.y,
                self.end.y,
            ),
        }
    }

    /// Raises the bow until it is clear of everything in `profile`.
    pub(crate) fn clear(&mut self, profile: &Profile, above: bool, gap: Length, most: Length) {
        let sign = if above { -1 } else { 1 };
        let mut total = Length::ZERO;
        for _ in 0..8 {
            let mut lift = Length::ZERO;
            for part in 3..PARTS - 2 {
                let (here, next) = (self.at(part - 1), self.at(part));
                let Some(edge) = profile.edge(here.x, next.x) else {
                    continue;
                };
                let missing = (edge - next.y) * sign + gap;
                if missing > Length::ZERO {
                    // The controls move this point by three times t times s.
                    let share = 3 * part * (PARTS - part);
                    lift = lift.max(missing.scale(PARTS * PARTS, share));
                }
            }
            if lift == Length::ZERO || total >= most {
                break;
            }
            let lift = lift.min(most - total);
            total += lift;
            self.control_start.y += lift * sign;
            self.control_end.y += lift * sign;
        }
    }

    /// The outline of the curve, `middle` thick in the middle and `tip` at its
    /// ends.
    pub(crate) fn outline(&self, middle: Length, tip: Length) -> Vec<PathStep> {
        let down = |point: Point, by: Length| Point {
            x: point.x,
            y: point.y + by,
        };
        // The two edges are curves of their own, so three quarters of the
        // distance between their controls shows in the middle.
        let half = tip / 2;
        let bow = (middle - tip).scale(2, 3) + half;
        vec![
            PathStep::Move(down(self.start, -half)),
            PathStep::Curve(
                down(self.control_start, -bow),
                down(self.control_end, -bow),
                down(self.end, -half),
            ),
            PathStep::Line(down(self.end, half)),
            PathStep::Curve(
                down(self.control_end, bow),
                down(self.control_start, bow),
                down(self.start, half),
            ),
        ]
    }

    /// Short lines along the curve.
    pub(crate) fn dashes(&self, dotted: bool) -> Vec<(Point, Point)> {
        let width = (self.end.x - self.start.x).units();
        let length = if dotted { sp(35) } else { sp(110) };
        let count = (width / length.units()).max(3) | 1;
        // Each dash is straight, which is not visible at this length.
        let at = |part: i32| {
            let part = part * PARTS;
            let (before, rest) = (part / count, part % count);
            let (a, b) = (self.at(before), self.at((before + 1).min(PARTS)));
            Point {
                x: a.x + (b.x - a.x).scale(rest, count),
                y: a.y + (b.y - a.y).scale(rest, count),
            }
        };
        (0..count)
            .step_by(2)
            .map(|part| (at(part), at(part + 1)))
            .collect()
    }

    /// Boxes around parts of the curve, for keeping others clear of it.
    pub(crate) fn boxes(&self) -> Vec<crate::ink::Rect> {
        let points: Vec<Point> = (0..=PARTS / 2).map(|part| self.at(part * 2)).collect();
        points
            .windows(2)
            .map(|pair| {
                crate::ink::Rect::new(
                    pair[0].x,
                    pair[0].y.min(pair[1].y) - sp(10),
                    pair[1].x,
                    pair[0].y.max(pair[1].y) + sp(10),
                )
            })
            .collect()
    }
}

/// How high a slur of this width rises by itself: flat when it is long.
pub(crate) fn slur_height(width: Length) -> Length {
    let limit = sp(420);
    // Rises quickly at first and then ever more slowly towards the limit.
    let height = limit.scale(width.units(), (width + sp(2200)).units().max(1));
    height.max(sp(60))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ink::Rect;

    fn point(x: i32, y: i32) -> Point {
        Point { x: sp(x), y: sp(y) }
    }

    #[test]
    fn a_curve_reaches_its_height_in_the_middle() {
        let curve = Curve::new(point(0, 0), point(1000, 0), sp(150), true, 25);
        let middle = curve.at(PARTS / 2);
        assert_eq!(middle.x, sp(500));
        assert!((middle.y + sp(150)).abs() <= Length::from_units(2));
    }

    #[test]
    fn a_curve_clears_what_is_under_it() {
        let mut profile = Profile::new(true);
        profile.add(Rect::new(sp(300), sp(-300), sp(400), sp(0)));
        let mut curve = Curve::new(point(0, 0), point(1000, 0), sp(150), true, 25);
        curve.clear(&profile, true, sp(40), sp(1000));
        for part in 0..=PARTS {
            let at = curve.at(part);
            if at.x > sp(300) && at.x < sp(400) {
                assert!(at.y <= sp(-320), "{at:?}");
            }
        }
    }
}
