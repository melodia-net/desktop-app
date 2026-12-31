//! Melodia's own icons, drawn as shapes so that they stay sharp at any size.

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2, epaint::CubicBezierShape};

/// Icons are drawn on a square this wide.
const GRID: f32 = 24.0;
const LINE: f32 = 1.6;

type Point = [f32; 2];

/// One piece of an icon, in grid units.
pub(crate) enum Part {
    Line(&'static [Point]),
    /// A line this many units thick.
    Thick(f32, Point, Point),
    Curve([Point; 4]),
    /// A filled shape without dents.
    Fill(&'static [Point]),
    Dot(Point, f32),
    Ring(Point, f32),
    /// A filled notehead.
    Head(Point),
    /// An open notehead.
    OpenHead(Point),
}

use Part::{Curve, Dot, Fill, Head, Line, OpenHead, Ring, Thick};

pub(crate) type Icon = &'static [Part];

pub(crate) fn paint(painter: &Painter, area: Rect, icon: Icon, color: Color32) {
    let scale = area.width().min(area.height()) / GRID;
    let origin = area.center() - Vec2::splat(GRID * scale / 2.0);
    let at = |point: Point| -> Pos2 { origin + Vec2::from(point) * scale };
    let stroke = Stroke::new(LINE * scale, color);
    for part in icon {
        painter.add(match *part {
            Line(points) => Shape::line(points.iter().copied().map(at).collect(), stroke),
            Thick(width, from, to) => {
                Shape::line_segment([at(from), at(to)], Stroke::new(width * scale, color))
            }
            Curve(points) => Shape::CubicBezier(CubicBezierShape::from_points_stroke(
                points.map(at),
                false,
                Color32::TRANSPARENT,
                stroke,
            )),
            Fill(points) => {
                let points = points.iter().copied().map(at).collect();
                Shape::convex_polygon(points, color, Stroke::NONE)
            }
            Dot(centre, radius) => Shape::circle_filled(at(centre), radius * scale, color),
            Ring(centre, radius) => Shape::circle_stroke(at(centre), radius * scale, stroke),
            Head(centre) => {
                Shape::convex_polygon(head_outline(centre).map(at).collect(), color, Stroke::NONE)
            }
            OpenHead(centre) => Shape::closed_line(head_outline(centre).map(at).collect(), stroke),
        });
    }
}

/// A slanted ellipse.
fn head_outline([x, y]: Point) -> impl Iterator<Item = Point> {
    const STEPS: u8 = 20;
    let (tilt_sin, tilt_cos) = (-0.42_f32).sin_cos();
    (0..STEPS).map(move |step| {
        let (sin, cos) = (f32::from(step) / f32::from(STEPS) * std::f32::consts::TAU).sin_cos();
        let (along, across) = (3.7 * cos, 2.6 * sin);
        [
            x + along * tilt_cos - across * tilt_sin,
            y + along * tilt_sin + across * tilt_cos,
        ]
    })
}

// Play controls.

pub(crate) const PLAY: Icon = &[Fill(&[[7.0, 4.0], [20.0, 12.0], [7.0, 20.0]])];
pub(crate) const PAUSE: Icon = &[
    Thick(4.0, [8.0, 4.5], [8.0, 19.5]),
    Thick(4.0, [16.0, 4.5], [16.0, 19.5]),
];
pub(crate) const REWIND: Icon = &[
    Thick(2.5, [6.0, 4.5], [6.0, 19.5]),
    Fill(&[[19.0, 4.5], [19.0, 19.5], [8.5, 12.0]]),
];

// Main tools.

pub(crate) const SELECTION: Icon = &[Line(&[
    [6.0, 3.5],
    [6.0, 18.5],
    [10.0, 14.9],
    [12.8, 20.6],
    [15.4, 19.4],
    [12.7, 13.9],
    [17.8, 13.5],
    [6.0, 3.5],
    [6.0, 6.0],
])];
pub(crate) const STAFF: Icon = &[
    Line(&[[3.0, 5.0], [21.0, 5.0]]),
    Line(&[[3.0, 8.5], [21.0, 8.5]]),
    Line(&[[3.0, 12.0], [21.0, 12.0]]),
    Line(&[[3.0, 15.5], [21.0, 15.5]]),
    Line(&[[3.0, 19.0], [21.0, 19.0]]),
];
pub(crate) const KEY_SIGNATURE: Icon = &[
    // A sharp, then a lower one.
    Line(&[[5.5, 3.5], [5.5, 15.5]]),
    Line(&[[9.0, 2.5], [9.0, 14.5]]),
    Thick(2.2, [3.2, 7.8], [11.3, 5.8]),
    Thick(2.2, [3.2, 12.3], [11.3, 10.3]),
    Line(&[[15.0, 9.5], [15.0, 21.5]]),
    Line(&[[18.5, 8.5], [18.5, 20.5]]),
    Thick(2.2, [12.7, 13.8], [20.8, 11.8]),
    Thick(2.2, [12.7, 18.3], [20.8, 16.3]),
];
pub(crate) const TIME_SIGNATURE: Icon = &[
    // 3 over 4.
    Line(&[
        [8.5, 2.8],
        [14.8, 2.8],
        [11.4, 6.0],
        [14.2, 6.9],
        [15.0, 8.6],
        [13.8, 10.4],
        [11.4, 10.9],
        [8.5, 9.9],
    ]),
    Line(&[[15.8, 18.6], [7.8, 18.6], [13.2, 13.2], [13.2, 21.4]]),
];
pub(crate) const CLEF: Icon = &[
    // A bass clef.
    Dot([6.6, 9.6], 2.1),
    Curve([[4.7, 9.4], [4.6, 5.2], [7.6, 3.8], [10.4, 3.8]]),
    Curve([[10.4, 3.8], [18.6, 3.8], [17.4, 15.0], [5.0, 20.5]]),
    Dot([20.0, 7.2], 1.4),
    Dot([20.0, 12.2], 1.4),
];
pub(crate) const MEASURE: Icon = &[
    Line(&[[3.0, 6.0], [21.0, 6.0]]),
    Line(&[[3.0, 12.0], [21.0, 12.0]]),
    Line(&[[3.0, 18.0], [21.0, 18.0]]),
    Line(&[[7.0, 5.2], [7.0, 18.8]]),
    Line(&[[17.0, 5.2], [17.0, 18.8]]),
];
pub(crate) const SIMPLE_ENTRY: Icon = &[
    Head([8.6, 17.6]),
    Line(&[[11.9, 16.4], [11.9, 3.5]]),
    Line(&[[17.5, 5.0], [17.5, 11.0]]),
    Line(&[[14.5, 8.0], [20.5, 8.0]]),
];
pub(crate) const SPEEDY_ENTRY: Icon = &[
    Head([14.6, 17.6]),
    Line(&[[17.9, 16.4], [17.9, 3.5]]),
    Line(&[[5.0, 6.0], [14.0, 6.0]]),
    Line(&[[3.0, 10.0], [12.0, 10.0]]),
    Line(&[[2.0, 14.0], [9.0, 14.0]]),
];
pub(crate) const HYPERSCRIBE: Icon = &[
    // Piano keys, played live.
    Line(&[
        [3.0, 9.0],
        [21.0, 9.0],
        [21.0, 20.0],
        [3.0, 20.0],
        [3.0, 9.0],
        [4.0, 9.0],
    ]),
    Line(&[[9.0, 14.5], [9.0, 20.0]]),
    Line(&[[15.0, 14.5], [15.0, 20.0]]),
    Thick(3.0, [9.0, 9.0], [9.0, 15.0]),
    Thick(3.0, [15.0, 9.0], [15.0, 15.0]),
    Dot([12.0, 4.5], 2.2),
];
pub(crate) const TUPLET: Icon = &[
    Line(&[[3.0, 9.0], [3.0, 5.5], [7.5, 5.5]]),
    Line(&[[16.5, 5.5], [21.0, 5.5], [21.0, 9.0]]),
    Line(&[
        [9.7, 2.5],
        [14.0, 2.5],
        [11.7, 4.8],
        [13.8, 5.6],
        [14.0, 7.4],
        [12.2, 8.6],
        [9.7, 8.0],
    ]),
    Line(&[[7.0, 19.0], [7.0, 12.5], [19.0, 12.5], [19.0, 19.0]]),
    Line(&[[13.0, 12.5], [13.0, 19.0]]),
    Dot([5.4, 19.3], 1.9),
    Dot([11.4, 19.3], 1.9),
    Dot([17.4, 19.3], 1.9),
];
pub(crate) const SMART_SHAPE: Icon = &[
    // A slur over a hairpin.
    Curve([[3.0, 10.0], [7.0, 2.5], [17.0, 2.5], [21.0, 10.0]]),
    Curve([[3.0, 10.0], [7.0, 3.6], [17.0, 3.6], [21.0, 10.0]]),
    Line(&[[21.0, 13.0], [3.0, 17.0], [21.0, 21.0]]),
];

// Smart shapes.

pub(crate) const SHAPE_SLUR: Icon = &[
    Curve([[3.0, 15.0], [7.0, 7.0], [17.0, 7.0], [21.0, 15.0]]),
    Curve([[3.0, 15.0], [7.0, 8.4], [17.0, 8.4], [21.0, 15.0]]),
];
pub(crate) const SHAPE_DASHED_SLUR: Icon = &[
    Curve([[3.0, 15.0], [4.0, 12.6], [5.3, 11.0], [7.0, 10.0]]),
    Curve([[9.8, 9.1], [11.3, 8.8], [12.7, 8.8], [14.2, 9.1]]),
    Curve([[17.0, 10.0], [18.7, 11.0], [20.0, 12.6], [21.0, 15.0]]),
];
pub(crate) const SHAPE_CRESCENDO: Icon = &[Line(&[[21.0, 7.0], [3.0, 12.0], [21.0, 17.0]])];
pub(crate) const SHAPE_DIMINUENDO: Icon = &[Line(&[[3.0, 7.0], [21.0, 12.0], [3.0, 17.0]])];
pub(crate) const SHAPE_OCTAVE: Icon = &[
    Ring([6.5, 9.0], 2.2),
    Ring([6.5, 13.6], 2.5),
    Line(&[[11.0, 6.0], [14.8, 6.0]]),
    Line(&[[17.2, 6.0], [21.0, 6.0]]),
    Line(&[[21.0, 6.0], [21.0, 11.0]]),
];
pub(crate) const SHAPE_TWO_OCTAVES: Icon = &[
    Line(&[[2.5, 8.5], [4.5, 6.8], [4.5, 16.0]]),
    Line(&[[11.5, 6.8], [8.0, 6.8], [7.7, 11.0]]),
    Curve([[7.7, 11.0], [12.6, 9.2], [13.0, 16.2], [7.3, 15.7]]),
    Line(&[[15.0, 6.0], [21.0, 6.0], [21.0, 11.0]]),
];
pub(crate) const SHAPE_TRILL: Icon = &[
    Line(&[[4.5, 6.0], [4.5, 15.0], [6.5, 16.0]]),
    Line(&[[2.5, 9.0], [7.0, 9.0]]),
    Line(&[[9.0, 16.0], [9.0, 9.5], [11.5, 9.0]]),
    Curve([[13.0, 12.0], [13.8, 8.5], [14.5, 8.5], [15.2, 12.0]]),
    Curve([[15.2, 12.0], [16.0, 15.5], [16.7, 15.5], [17.5, 12.0]]),
    Curve([[17.5, 12.0], [18.3, 8.5], [19.0, 8.5], [19.8, 12.0]]),
    Curve([[19.8, 12.0], [20.5, 15.5], [21.2, 15.5], [22.0, 12.0]]),
];
pub(crate) const SHAPE_TRILL_EXTENSION: Icon = &[
    Curve([[3.0, 12.0], [4.0, 8.5], [5.0, 8.5], [6.0, 12.0]]),
    Curve([[6.0, 12.0], [7.1, 15.5], [7.9, 15.5], [9.0, 12.0]]),
    Curve([[9.0, 12.0], [10.1, 8.5], [10.9, 8.5], [12.0, 12.0]]),
    Curve([[12.0, 12.0], [13.1, 15.5], [13.9, 15.5], [15.0, 12.0]]),
    Curve([[15.0, 12.0], [16.1, 8.5], [16.9, 8.5], [18.0, 12.0]]),
    Curve([[18.0, 12.0], [19.1, 15.5], [19.9, 15.5], [21.0, 12.0]]),
];
pub(crate) const SHAPE_GLISSANDO: Icon = &[
    Head([5.5, 17.5]),
    Head([18.5, 6.5]),
    Line(&[[9.5, 14.2], [14.5, 9.8]]),
];
pub(crate) const SHAPE_PEDAL: Icon = &[
    Line(&[[5.0, 5.5], [5.0, 18.0]]),
    Curve([[5.0, 5.5], [12.0, 5.0], [12.0, 12.5], [5.0, 12.0]]),
    Line(&[[17.5, 8.0], [17.5, 18.0]]),
    Line(&[[13.2, 10.5], [21.8, 15.5]]),
    Line(&[[21.8, 10.5], [13.2, 15.5]]),
];
pub(crate) const SHAPE_LINE: Icon = &[Line(&[[3.0, 12.0], [21.0, 12.0]])];
pub(crate) const SHAPE_DASHED_LINE: Icon = &[
    Line(&[[3.0, 12.0], [7.2, 12.0]]),
    Line(&[[9.9, 12.0], [14.1, 12.0]]),
    Line(&[[16.8, 12.0], [21.0, 12.0]]),
];
pub(crate) const SHAPE_BRACKET: Icon = &[Line(&[[3.0, 9.0], [21.0, 9.0], [21.0, 15.0]])];
pub(crate) const SHAPE_DASHED_BRACKET: Icon = &[
    Line(&[[3.0, 9.0], [7.2, 9.0]]),
    Line(&[[9.9, 9.0], [14.1, 9.0]]),
    Line(&[[16.8, 9.0], [21.0, 9.0]]),
    Line(&[[21.0, 9.0], [21.0, 15.0]]),
];
pub(crate) const SHAPE_CRESCENDO_WORDS: Icon = &[
    Curve([[9.0, 9.0], [2.0, 6.5], [2.0, 17.5], [9.0, 15.0]]),
    Line(&[[12.0, 12.0], [15.8, 12.0]]),
    Line(&[[18.2, 12.0], [22.0, 12.0]]),
];
pub(crate) const SHAPE_DIMINUENDO_WORDS: Icon = &[
    Curve([[8.0, 10.5], [1.5, 7.5], [1.5, 17.5], [8.0, 15.0]]),
    Line(&[[8.0, 5.0], [8.0, 16.5]]),
    Line(&[[12.0, 12.0], [15.8, 12.0]]),
    Line(&[[18.2, 12.0], [22.0, 12.0]]),
];
pub(crate) const SHAPE_SLOWER: Icon = &[
    Line(&[[4.0, 9.0], [4.0, 16.0]]),
    Curve([[4.0, 11.5], [5.0, 9.0], [7.0, 8.7], [8.5, 9.2]]),
    Line(&[[12.0, 12.0], [15.8, 12.0]]),
    Line(&[[18.2, 12.0], [22.0, 12.0]]),
];
pub(crate) const SHAPE_FASTER: Icon = &[
    Curve([[8.5, 10.5], [1.5, 7.5], [1.5, 17.5], [8.5, 14.8]]),
    Line(&[[8.5, 9.0], [8.5, 16.5]]),
    Line(&[[12.0, 12.0], [15.8, 12.0]]),
    Line(&[[18.2, 12.0], [22.0, 12.0]]),
];

// More main tools.

pub(crate) const ARTICULATION: Icon = &[
    Line(&[[7.0, 3.0], [17.0, 6.0], [7.0, 9.0]]),
    Dot([12.0, 13.0], 1.5),
    Head([12.0, 18.8]),
];
pub(crate) const EXPRESSION: Icon = &[
    // The f of forte.
    Curve([[17.8, 4.6], [15.8, 1.6], [13.4, 3.6], [12.6, 8.0]]),
    Curve([[12.6, 8.0], [11.6, 13.4], [11.0, 21.8], [6.2, 20.0]]),
    Line(&[[8.0, 9.5], [16.6, 9.5]]),
    Dot([17.4, 5.0], 1.3),
    Dot([6.6, 19.6], 1.3),
];
pub(crate) const REPEAT: Icon = &[
    Dot([6.0, 9.0], 1.7),
    Dot([6.0, 15.0], 1.7),
    Line(&[[11.5, 3.5], [11.5, 20.5]]),
    Thick(3.6, [17.0, 3.5], [17.0, 20.5]),
];
pub(crate) const LYRICS: Icon = &[
    // Notes with a syllable and its hyphen below.
    Head([6.0, 10.5]),
    Line(&[[9.3, 9.3], [9.3, 2.0]]),
    Head([16.0, 10.5]),
    Line(&[[19.3, 9.3], [19.3, 2.0]]),
    Ring([5.2, 18.8], 2.3),
    Line(&[[7.8, 16.2], [7.8, 21.6]]),
    Line(&[[10.8, 18.8], [13.4, 18.8]]),
    Ring([17.0, 18.8], 2.3),
    Line(&[[19.6, 16.2], [19.6, 21.6]]),
];
pub(crate) const CHORD: Icon = &[
    // C7.
    Curve([[12.6, 8.0], [9.5, 3.2], [2.8, 5.6], [2.8, 12.0]]),
    Curve([[2.8, 12.0], [2.8, 18.4], [9.5, 20.8], [12.6, 16.0]]),
    Line(&[[15.0, 3.5], [21.2, 3.5], [17.2, 11.5]]),
];
pub(crate) const TEXT: Icon = &[
    Line(&[[5.0, 7.5], [5.0, 4.5], [19.0, 4.5], [19.0, 7.5]]),
    Line(&[[12.0, 4.5], [12.0, 19.5]]),
    Line(&[[9.0, 19.5], [15.0, 19.5]]),
];
pub(crate) const RESIZE: Icon = &[
    Head([7.4, 17.4]),
    Line(&[[12.0, 12.0], [20.0, 4.0]]),
    Line(&[[14.5, 4.0], [20.0, 4.0], [20.0, 9.5]]),
    Line(&[[15.5, 18.0], [20.5, 18.0]]),
];
pub(crate) const PAGE_LAYOUT: Icon = &[
    Line(&[
        [5.0, 2.5],
        [19.0, 2.5],
        [19.0, 21.5],
        [5.0, 21.5],
        [5.0, 2.5],
        [6.0, 2.5],
    ]),
    Line(&[[8.0, 7.0], [16.0, 7.0]]),
    Line(&[[8.0, 9.8], [16.0, 9.8]]),
    Line(&[[8.0, 14.5], [16.0, 14.5]]),
    Line(&[[8.0, 17.3], [16.0, 17.3]]),
];
pub(crate) const HAND: Icon = &[
    // Four arrows from a centre: move the page.
    Line(&[[12.0, 3.0], [12.0, 21.0]]),
    Line(&[[3.0, 12.0], [21.0, 12.0]]),
    Line(&[[9.3, 5.7], [12.0, 3.0], [14.7, 5.7]]),
    Line(&[[9.3, 18.3], [12.0, 21.0], [14.7, 18.3]]),
    Line(&[[5.7, 9.3], [3.0, 12.0], [5.7, 14.7]]),
    Line(&[[18.3, 9.3], [21.0, 12.0], [18.3, 14.7]]),
];
pub(crate) const ZOOM: Icon = &[
    Ring([10.0, 10.0], 6.5),
    Line(&[[14.8, 14.8], [21.0, 21.0]]),
    Line(&[[10.0, 7.2], [10.0, 12.8]]),
    Line(&[[7.2, 10.0], [12.8, 10.0]]),
];

// Note lengths and what goes with them.

pub(crate) const DOUBLE_WHOLE: Icon = &[
    OpenHead([12.0, 12.0]),
    Line(&[[5.6, 7.0], [5.6, 17.0]]),
    Line(&[[18.4, 7.0], [18.4, 17.0]]),
];
pub(crate) const WHOLE: Icon = &[OpenHead([12.0, 12.0])];
pub(crate) const HALF: Icon = &[OpenHead([10.5, 18.0]), Line(&[[14.0, 16.6], [14.0, 3.0]])];
pub(crate) const QUARTER: Icon = &[Head([10.5, 18.0]), Line(&[[13.8, 16.8], [13.8, 3.0]])];
pub(crate) const EIGHTH: Icon = &[
    Head([8.5, 18.0]),
    Line(&[[11.8, 16.8], [11.8, 3.0]]),
    Curve([[11.8, 3.6], [12.2, 7.4], [18.6, 7.8], [16.0, 13.4]]),
];
pub(crate) const SIXTEENTH: Icon = &[
    Head([8.5, 18.0]),
    Line(&[[11.8, 16.8], [11.8, 3.0]]),
    Curve([[11.8, 3.6], [12.2, 6.6], [18.0, 7.0], [16.6, 10.6]]),
    Curve([[11.8, 7.6], [12.2, 10.6], [18.0, 11.0], [16.4, 14.8]]),
];
pub(crate) const THIRTY_SECOND: Icon = &[
    Head([8.5, 18.6]),
    Line(&[[11.8, 17.4], [11.8, 2.0]]),
    Curve([[11.8, 2.6], [12.2, 5.2], [18.0, 5.6], [16.8, 8.4]]),
    Curve([[11.8, 6.2], [12.2, 8.8], [18.0, 9.2], [16.8, 12.0]]),
    Curve([[11.8, 9.8], [12.2, 12.4], [18.0, 12.8], [16.6, 16.0]]),
];
pub(crate) const SIXTY_FOURTH: Icon = &[
    Head([8.5, 19.4]),
    Line(&[[11.8, 18.2], [11.8, 1.5]]),
    Curve([[11.8, 1.8], [12.2, 4.2], [18.0, 4.4], [16.8, 6.8]]),
    Curve([[11.8, 5.0], [12.2, 7.4], [18.0, 7.6], [16.8, 10.0]]),
    Curve([[11.8, 8.2], [12.2, 10.6], [18.0, 10.8], [16.8, 13.2]]),
    Curve([[11.8, 11.4], [12.2, 13.8], [18.0, 14.0], [16.8, 16.6]]),
];
pub(crate) const AUGMENTATION_DOT: Icon = &[
    Head([7.5, 18.0]),
    Line(&[[10.8, 16.8], [10.8, 3.0]]),
    Dot([17.0, 17.0], 2.0),
];
pub(crate) const SHARP: Icon = &[
    Line(&[[9.0, 4.5], [9.0, 20.5]]),
    Line(&[[15.0, 3.5], [15.0, 19.5]]),
    Thick(2.8, [5.5, 10.2], [18.5, 7.0]),
    Thick(2.8, [5.5, 17.0], [18.5, 13.8]),
];
pub(crate) const FLAT: Icon = &[
    Line(&[[8.5, 2.5], [8.5, 20.0]]),
    Curve([[8.5, 12.4], [12.5, 8.6], [17.8, 11.4], [14.8, 15.4]]),
    Curve([[14.8, 15.4], [13.2, 17.4], [10.6, 18.8], [8.5, 20.0]]),
];
pub(crate) const NATURAL: Icon = &[
    Line(&[[8.5, 2.5], [8.5, 16.5]]),
    Line(&[[15.5, 7.5], [15.5, 21.5]]),
    Thick(2.4, [8.5, 9.6], [15.5, 7.8]),
    Thick(2.4, [8.5, 16.2], [15.5, 14.4]),
];
pub(crate) const REST: Icon = &[
    Line(&[[9.5, 3.0], [14.5, 9.0]]),
    Thick(3.0, [14.2, 8.2], [10.6, 12.4]),
    Line(&[[10.2, 11.6], [15.0, 17.2]]),
    Curve([[15.0, 17.2], [9.4, 14.6], [8.6, 19.0], [12.6, 21.4]]),
];
pub(crate) const TIE: Icon = &[
    Head([5.5, 14.0]),
    Line(&[[8.8, 12.8], [8.8, 3.0]]),
    Head([17.0, 14.0]),
    Line(&[[20.3, 12.8], [20.3, 3.0]]),
    Curve([[5.5, 18.2], [8.0, 22.4], [15.0, 22.4], [17.5, 18.2]]),
    Curve([[5.5, 18.2], [8.0, 21.4], [15.0, 21.4], [17.5, 18.2]]),
];
pub(crate) const GRACE_NOTE: Icon = &[
    Head([9.5, 17.0]),
    Line(&[[12.8, 15.8], [12.8, 5.0]]),
    Curve([[12.8, 5.4], [13.2, 8.4], [18.4, 8.8], [16.6, 13.0]]),
    Line(&[[8.0, 11.5], [18.5, 5.0]]),
];
pub(crate) const ERASER: Icon = &[
    Line(&[
        [9.0, 20.0],
        [3.5, 14.5],
        [14.0, 4.0],
        [20.5, 10.5],
        [11.0, 20.0],
        [9.0, 20.0],
    ]),
    Line(&[[8.6, 9.4], [15.1, 15.9]]),
    Line(&[[8.0, 20.0], [20.5, 20.0]]),
];

pub(crate) const DOUBLE_WHOLE_REST: Icon = &[
    Line(&[[5.0, 7.0], [19.0, 7.0]]),
    Line(&[[5.0, 17.0], [19.0, 17.0]]),
    Thick(4.0, [12.0, 7.0], [12.0, 17.0]),
];
pub(crate) const WHOLE_REST: Icon = &[
    Line(&[[4.0, 10.0], [20.0, 10.0]]),
    Thick(4.0, [8.0, 12.0], [16.0, 12.0]),
];
pub(crate) const HALF_REST: Icon = &[
    Line(&[[4.0, 14.0], [20.0, 14.0]]),
    Thick(4.0, [8.0, 12.0], [16.0, 12.0]),
];
pub(crate) const EIGHTH_REST: Icon = &[
    Line(&[[15.5, 6.5], [11.0, 21.5]]),
    Dot([9.0, 7.9], 1.7),
    Curve([[8.0, 8.7], [10.5, 10.7], [13.9, 9.5], [15.5, 6.5]]),
];
pub(crate) const SIXTEENTH_REST: Icon = &[
    Line(&[[16.0, 4.5], [10.5, 21.5]]),
    Dot([9.5, 5.9], 1.7),
    Curve([[8.5, 6.7], [11.0, 8.7], [14.4, 7.5], [16.0, 4.5]]),
    Dot([7.9, 10.9], 1.7),
    Curve([[6.9, 11.7], [9.4, 13.7], [12.8, 12.5], [14.4, 9.5]]),
];
pub(crate) const THIRTY_SECOND_REST: Icon = &[
    Line(&[[16.5, 3.0], [10.0, 21.5]]),
    Dot([10.0, 4.4], 1.7),
    Curve([[9.0, 5.2], [11.5, 7.2], [14.9, 6.0], [16.5, 3.0]]),
    Dot([8.4, 9.0], 1.7),
    Curve([[7.4, 9.8], [9.9, 11.8], [13.3, 10.6], [14.9, 7.6]]),
    Dot([6.8, 13.6], 1.7),
    Curve([[5.8, 14.4], [8.3, 16.4], [11.7, 15.2], [13.3, 12.2]]),
];
pub(crate) const SIXTY_FOURTH_REST: Icon = &[
    Line(&[[17.0, 2.5], [9.5, 21.5]]),
    Dot([10.5, 3.9], 1.7),
    Curve([[9.5, 4.7], [12.0, 6.7], [15.4, 5.5], [17.0, 2.5]]),
    Dot([8.9, 7.9], 1.7),
    Curve([[7.9, 8.7], [10.4, 10.7], [13.8, 9.5], [15.4, 6.5]]),
    Dot([7.3, 11.9], 1.7),
    Curve([[6.3, 12.7], [8.8, 14.7], [12.2, 13.5], [13.8, 10.5]]),
    Dot([5.8, 15.9], 1.7),
    Curve([[4.8, 16.7], [7.3, 18.7], [10.7, 17.5], [12.3, 14.5]]),
];

// The menus.

pub(crate) const NEW: Icon = &[
    // A sheet with a folded corner, and a plus.
    Line(&[
        [14.0, 2.5],
        [5.0, 2.5],
        [5.0, 21.5],
        [19.0, 21.5],
        [19.0, 7.5],
        [14.0, 2.5],
        [14.0, 7.5],
        [19.0, 7.5],
    ]),
    Line(&[[12.0, 10.8], [12.0, 17.8]]),
    Line(&[[8.5, 14.3], [15.5, 14.3]]),
];
pub(crate) const OPEN: Icon = &[
    // An open folder.
    Line(&[
        [3.0, 19.5],
        [3.0, 4.5],
        [9.0, 4.5],
        [11.0, 7.0],
        [18.5, 7.0],
        [18.5, 10.5],
    ]),
    Line(&[
        [3.0, 19.5],
        [6.5, 10.5],
        [21.5, 10.5],
        [18.0, 19.5],
        [3.0, 19.5],
        [4.0, 17.0],
    ]),
];
pub(crate) const SAVE: Icon = &[
    // An arrow into a tray.
    Line(&[[12.0, 3.0], [12.0, 15.0]]),
    Line(&[[7.5, 10.5], [12.0, 15.0], [16.5, 10.5]]),
    Line(&[[3.5, 14.5], [3.5, 20.5], [20.5, 20.5], [20.5, 14.5]]),
];
pub(crate) const PRINT: Icon = &[
    Line(&[[7.0, 8.0], [7.0, 2.5], [17.0, 2.5], [17.0, 8.0]]),
    Line(&[
        [7.0, 17.0],
        [3.0, 17.0],
        [3.0, 8.0],
        [21.0, 8.0],
        [21.0, 17.0],
        [17.0, 17.0],
    ]),
    Line(&[
        [7.0, 13.5],
        [17.0, 13.5],
        [17.0, 21.5],
        [7.0, 21.5],
        [7.0, 13.5],
        [8.0, 13.5],
    ]),
    Dot([17.7, 10.8], 1.0),
];
pub(crate) const UNDO: Icon = &[
    Line(&[[8.0, 4.0], [3.5, 8.5], [8.0, 13.0]]),
    Line(&[[3.5, 8.5], [14.0, 8.5]]),
    Curve([[14.0, 8.5], [22.5, 8.5], [22.5, 20.0], [14.0, 20.0]]),
    Line(&[[14.0, 20.0], [8.5, 20.0]]),
];
pub(crate) const REDO: Icon = &[
    Line(&[[16.0, 4.0], [20.5, 8.5], [16.0, 13.0]]),
    Line(&[[20.5, 8.5], [10.0, 8.5]]),
    Curve([[10.0, 8.5], [1.5, 8.5], [1.5, 20.0], [10.0, 20.0]]),
    Line(&[[10.0, 20.0], [15.5, 20.0]]),
];
pub(crate) const CUT: Icon = &[
    // Scissors.
    Ring([6.5, 18.5], 2.8),
    Ring([17.5, 18.5], 2.8),
    Line(&[[8.2, 16.2], [16.8, 3.0]]),
    Line(&[[15.8, 16.2], [7.2, 3.0]]),
];
pub(crate) const COPY: Icon = &[
    Line(&[
        [8.5, 7.5],
        [20.0, 7.5],
        [20.0, 21.5],
        [8.5, 21.5],
        [8.5, 7.5],
        [9.5, 7.5],
    ]),
    Line(&[
        [5.5, 16.5],
        [4.0, 16.5],
        [4.0, 2.5],
        [15.5, 2.5],
        [15.5, 4.5],
    ]),
];
pub(crate) const PASTE: Icon = &[
    // A clipboard.
    Line(&[
        [8.5, 4.5],
        [4.5, 4.5],
        [4.5, 21.5],
        [19.5, 21.5],
        [19.5, 4.5],
        [15.5, 4.5],
    ]),
    Thick(4.0, [8.5, 4.5], [15.5, 4.5]),
    Line(&[[8.0, 11.0], [16.0, 11.0]]),
    Line(&[[8.0, 14.5], [16.0, 14.5]]),
    Line(&[[8.0, 18.0], [13.0, 18.0]]),
];
pub(crate) const INSERT: Icon = &[
    // Something new comes between two barlines.
    Line(&[[3.5, 10.0], [3.5, 21.0]]),
    Line(&[[20.5, 10.0], [20.5, 21.0]]),
    Line(&[[12.0, 3.0], [12.0, 17.5]]),
    Line(&[[8.0, 13.5], [12.0, 17.5], [16.0, 13.5]]),
];
pub(crate) const ZOOM_OUT: Icon = &[
    Ring([10.0, 10.0], 6.5),
    Line(&[[14.8, 14.8], [21.0, 21.0]]),
    Line(&[[7.2, 10.0], [12.8, 10.0]]),
];
pub(crate) const FIT_PAGE: Icon = &[
    Line(&[
        [8.0, 6.0],
        [16.0, 6.0],
        [16.0, 18.0],
        [8.0, 18.0],
        [8.0, 6.0],
        [9.0, 6.0],
    ]),
    Line(&[[3.0, 7.0], [3.0, 2.5], [7.5, 2.5]]),
    Line(&[[16.5, 2.5], [21.0, 2.5], [21.0, 7.0]]),
    Line(&[[21.0, 17.0], [21.0, 21.5], [16.5, 21.5]]),
    Line(&[[7.5, 21.5], [3.0, 21.5], [3.0, 17.0]]),
];
pub(crate) const FIT_WIDTH: Icon = &[
    Line(&[[3.0, 4.0], [3.0, 20.0]]),
    Line(&[[21.0, 4.0], [21.0, 20.0]]),
    Line(&[[6.0, 12.0], [18.0, 12.0]]),
    Line(&[[9.0, 9.0], [6.0, 12.0], [9.0, 15.0]]),
    Line(&[[15.0, 9.0], [18.0, 12.0], [15.0, 15.0]]),
];
pub(crate) const SCROLL_VIEW: Icon = &[
    // A staff that goes on.
    Line(&[[2.5, 6.0], [15.0, 6.0]]),
    Line(&[[2.5, 10.0], [21.0, 10.0]]),
    Line(&[[2.5, 14.0], [21.0, 14.0]]),
    Line(&[[2.5, 18.0], [15.0, 18.0]]),
    Line(&[[17.5, 5.5], [22.0, 12.0], [17.5, 18.5]]),
];
