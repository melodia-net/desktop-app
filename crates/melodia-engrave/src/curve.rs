//! The shapes of slurs and ties.

use melodia_model::{Element, Handle, Length, Offset, Segment};

use crate::bar::Context;
use crate::ink::{Profile, sp};
use crate::{PathStep, Point};

/// The distance between the ends of a curve that the sideways places of its
/// controls are measured against. Finale uses the same.
const CURVE_WIDTH: Length = Length::from_evpu(2048);

/// A curve with one bow, from left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Curve {
    pub(crate) start: Point,
    pub(crate) control_start: Point,
    pub(crate) control_end: Point,
    pub(crate) end: Point,
}

impl Point {
    pub(crate) fn moved(self, by: Offset) -> Self {
        Self {
            x: self.x + by.x,
            y: self.y + by.y,
        }
    }
}

/// How someone moved the parts of a curve.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ByHand {
    pub(crate) start: Option<Offset>,
    pub(crate) end: Option<Offset>,
    control_start: Option<Offset>,
    control_end: Option<Offset>,
}

/// Which part of a curve is drawn, as it can go on in the next system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CurvePart {
    Whole,
    First,
    Middle,
    Last,
}

impl ByHand {
    /// What was done to a part of a slur, a tie or another line in a layout.
    pub(crate) fn new(context: &Context<'_>, element: Element, part: CurvePart) -> Self {
        let get = |handle| context.by_hand(element, handle);
        let first = match element {
            Element::Line(id, _) => Element::Line(id, Segment(0)),
            other => other,
        };
        let own = match part {
            CurvePart::Whole => Self {
                start: get(Handle::Start),
                end: get(Handle::End),
                control_start: get(Handle::ControlStart),
                control_end: get(Handle::ControlEnd),
            },
            CurvePart::First => Self {
                start: get(Handle::Start),
                end: get(Handle::EndAtBreak),
                control_start: get(Handle::ControlStartAtBreak),
                control_end: get(Handle::ControlEndAtBreak),
            },
            CurvePart::Middle => Self::default(),
            CurvePart::Last => Self {
                start: get(Handle::Start),
                end: get(Handle::End).or_else(|| context.by_hand(first, Handle::End)),
                control_start: get(Handle::ControlStart),
                control_end: get(Handle::ControlEnd),
            },
        };
        // Controls at the ends would make a straight line. A part has them there
        // to take back the shape that the curve has in the score.
        let controls = [own.control_start, own.control_end];
        let zero = Offset::default();
        if controls.iter().flatten().any(|&by| by != zero) {
            own
        } else {
            Self {
                control_start: None,
                control_end: None,
                ..own
            }
        }
    }

    /// Whether the bow has a shape of its own.
    pub(crate) fn is_shaped(&self) -> bool {
        self.control_start.is_some() || self.control_end.is_some()
    }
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

    /// Gives the curve the shape that was made by hand. The controls are
    /// measured from the ends, along the line between them and away from it.
    pub(crate) fn shape(&mut self, by_hand: &ByHand) {
        let (dx, dy) = (self.end.x - self.start.x, self.end.y - self.start.y);
        let square = |length: Length| i64::from(length.units()).pow(2).unsigned_abs();
        let length = (square(dx) + square(dy)).isqrt();
        let Ok(length @ 1..) = i32::try_from(length) else {
            return;
        };
        let from = |end: Point, by: Offset| {
            let share = |side: Length| side.scale(by.x.units(), CURVE_WIDTH.units());
            let away = |side: Length| by.y.scale(side.units(), length);
            Point {
                x: end.x + share(dx) - away(dy),
                y: end.y + share(dy) + away(dx),
            }
        };
        if let Some(by) = by_hand.control_start {
            self.control_start = from(self.start, by);
        }
        if let Some(by) = by_hand.control_end {
            self.control_end = from(self.end, by);
        }
    }

    /// Moves the ends as it was done by hand, each with its half of the bow, and
    /// then shapes the bow.
    pub(crate) fn follow(&mut self, by_hand: &ByHand) {
        if let Some(offset) = by_hand.start {
            self.start = self.start.moved(offset);
            self.control_start = self.control_start.moved(offset);
        }
        if let Some(offset) = by_hand.end {
            self.end = self.end.moved(offset);
            self.control_end = self.control_end.moved(offset);
        }
        self.shape(by_hand);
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
            // The place that needs the most, and what the two controls do there.
            let mut worst = (Length::ZERO, 0);
            for part in 4..PARTS - 3 {
                let (here, next) = (self.at(part - 1), self.at(part));
                let Some(edge) = profile.edge(here.x, next.x) else {
                    continue;
                };
                let missing = (edge - next.y) * sign + gap;
                let share = 3 * part * (PARTS - part);
                let lift = missing.scale(PARTS * PARTS, share);
                if lift > worst.0 {
                    worst = (lift, part);
                }
            }
            let (lift, part) = worst;
            if lift == Length::ZERO || total >= most {
                break;
            }
            let lift = lift.min(most - total);
            total += lift;
            // The nearer control rises more, so that one high note does not
            // blow up the other half.
            let (near, far) = (PARTS - part, part);
            let both = near * near + far * far;
            self.control_start.y += lift.scale(near * PARTS, both) * sign;
            self.control_end.y += lift.scale(far * PARTS, both) * sign;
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
