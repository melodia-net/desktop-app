//! How loud each staff is at each moment of the score.

use std::collections::{BTreeMap, HashSet};

use melodia_model::{Dynamic, ExpressionKind, Fraction, LineKind, Piece, Scope, StaffId};

use crate::index::Index;

/// How loud a staff without any mark is.
const USUAL: u8 = 75;
/// How much louder or softer a hairpin gets when no mark says where it goes.
const STEP: u8 = 13;
/// A mark this close to the end of a hairpin, in whole notes, is its goal.
const NEAR: (i64, i64) = (1, 4);

/// The loudness of one staff, as MIDI velocities over written time.
#[derive(Clone, Debug, Default)]
pub(crate) struct Loudness {
    /// The levels that marks set, in order.
    marks: Vec<(Fraction, u8)>,
    pub(crate) hairpins: Vec<Hairpin>,
    /// Marks for single notes, such as sfz, with what they add.
    accents: Vec<(Fraction, u8)>,
}

/// A gradual change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Hairpin {
    pub(crate) start: Fraction,
    pub(crate) end: Fraction,
    pub(crate) from: u8,
    pub(crate) to: u8,
}

impl Hairpin {
    pub(crate) fn at(&self, moment: Fraction) -> u8 {
        let done = (moment - self.start) / (self.end - self.start);
        let change = done * (i64::from(self.to) - i64::from(self.from));
        u8::try_from(i64::from(self.from) + change.floor()).unwrap_or(self.from)
    }
}

/// What a mark means.
enum Mark {
    Level(u8),
    /// Loud, and then this level at once.
    LoudThen(u8),
    /// Adds this to one note.
    Accent(u8),
}

fn mark(dynamic: Dynamic) -> Mark {
    // The levels that Finale plays, so that a score keeps its balance.
    Mark::Level(match dynamic {
        Dynamic::Niente => 1,
        Dynamic::Pppppp | Dynamic::Ppppp => 5,
        Dynamic::Pppp => 10,
        Dynamic::Ppp => 23,
        Dynamic::Pp => 36,
        Dynamic::P => 49,
        Dynamic::Mp => 62,
        Dynamic::Mf => 75,
        Dynamic::F => 88,
        Dynamic::Ff => 101,
        Dynamic::Fff => 114,
        Dynamic::Ffff | Dynamic::Fffff | Dynamic::Ffffff => 127,
        Dynamic::Fp | Dynamic::Sfp => return Mark::LoudThen(49),
        Dynamic::Sfpp => return Mark::LoudThen(36),
        Dynamic::Fz | Dynamic::Sf | Dynamic::Rf | Dynamic::Rfz => return Mark::Accent(20),
        Dynamic::Sfz => return Mark::Accent(26),
        Dynamic::Sffz => return Mark::Accent(39),
    })
}

impl Loudness {
    /// The level at a moment, without marks for single notes.
    pub(crate) fn at(&self, moment: Fraction) -> u8 {
        let marks = self.marks.partition_point(|(at, _)| *at <= moment);
        let mark = self.marks[..marks].last();
        let hairpins = self.hairpins.partition_point(|pin| pin.start <= moment);
        match (self.hairpins[..hairpins].last(), mark) {
            (Some(hairpin), _) if moment < hairpin.end => hairpin.at(moment),
            // It stays where the hairpin went, until the next mark.
            (Some(hairpin), mark) if mark.is_none_or(|(at, _)| *at < hairpin.end) => hairpin.to,
            (_, Some((_, level))) => *level,
            (_, None) => USUAL,
        }
    }

    /// What a mark such as sfz adds to a note that starts here.
    pub(crate) fn accent(&self, moment: Fraction) -> u8 {
        let accents = self.accents.iter();
        let own = accents.filter(|(at, _)| *at == moment);
        own.map(|(_, extra)| *extra).max().unwrap_or(0)
    }

    fn add_mark(&mut self, at: Fraction, dynamic: Dynamic) {
        match mark(dynamic) {
            Mark::Level(level) => self.marks.push((at, level)),
            Mark::LoudThen(level) => {
                self.marks.push((at, level));
                self.accents.push((at, 88 - level));
            }
            Mark::Accent(extra) => self.accents.push((at, extra)),
        }
    }

    /// Works out the levels of hairpins, given as start, end and whether they
    /// get louder.
    fn add_hairpins(&mut self, mut hairpins: Vec<(Fraction, Fraction, bool)>) {
        hairpins.sort();
        for (start, end, louder) in hairpins {
            let from = self.at(start);
            let near = end + Fraction::new(NEAR.0, NEAR.1);
            let goal = self
                .marks
                .iter()
                .find(|(at, _)| *at > start && *at <= near)
                .map(|(_, level)| *level)
                .filter(|level| *level != from && (*level > from) == louder);
            let usual = if louder {
                (from + STEP).min(127)
            } else {
                from.saturating_sub(STEP).max(1)
            };
            self.hairpins.push(Hairpin {
                start,
                end,
                from,
                to: goal.unwrap_or(usual),
            });
        }
    }
}

/// A dynamic or a hairpin as it is written.
struct Written<T> {
    staff: StaffId,
    measure: usize,
    what: T,
}

/// The loudness of every staff.
pub(crate) fn loudness(piece: &Piece, index: &Index) -> BTreeMap<StaffId, Loudness> {
    let mut general = Vec::new();
    let mut marks = Vec::new();
    for (measure, start) in index.starts.iter().take(piece.measures.len()).enumerate() {
        for expression in &piece.measures[measure].expressions {
            let ExpressionKind::Dynamic { dynamic, .. } = expression.kind else {
                continue;
            };
            let what = (*start + expression.at, dynamic);
            match expression.scope {
                Scope::Piece => general.push(what),
                Scope::Staff(staff) => marks.push(Written {
                    staff,
                    measure,
                    what,
                }),
            }
        }
    }
    let mut hairpins = Vec::new();
    for line in &piece.lines {
        let louder = match line.kind {
            LineKind::Crescendo => true,
            LineKind::Diminuendo => false,
            _ => continue,
        };
        if let Some((staff, start, end)) = index.line(line)
            && start < end
        {
            let next = index.starts.partition_point(|from| *from <= start);
            hairpins.push(Written {
                staff,
                measure: next.saturating_sub(1),
                what: (start, end, louder),
            });
        }
    }
    let marked = marks.iter().map(|mark| (mark.staff, mark.measure));
    let marked = marked.chain(hairpins.iter().map(|pin| (pin.staff, pin.measure)));
    let marked: HashSet<(StaffId, usize)> = marked.collect();

    let staves = piece.staves.iter().map(|staff| {
        let staff = staff.id;
        let instrument = piece.instrument_of(staff);
        let together = instrument.map_or(&[][..], |instrument| &instrument.staves);
        // The marks between the staves of a piano are for both hands, except in
        // measures where a hand has its own.
        let counts = |other: StaffId, measure: usize| {
            other == staff || (together.contains(&other) && !marked.contains(&(staff, measure)))
        };
        let mut own = Loudness::default();
        let marks = marks.iter().filter(|mark| counts(mark.staff, mark.measure));
        for (at, dynamic) in marks.map(|mark| &mark.what).chain(&general) {
            own.add_mark(*at, *dynamic);
        }
        own.marks.sort_by_key(|(at, _)| *at);
        let hairpins = hairpins.iter().filter(|pin| counts(pin.staff, pin.measure));
        own.add_hairpins(hairpins.map(|pin| pin.what).collect());
        (staff, own)
    });
    staves.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(eighths: i64) -> Fraction {
        Fraction::new(eighths, 8)
    }

    #[test]
    fn a_hairpin_goes_to_the_next_mark() {
        let mut staff = Loudness::default();
        assert_eq!(staff.at(at(0)), USUAL);
        staff.add_mark(at(0), Dynamic::P);
        staff.add_mark(at(9), Dynamic::F);
        staff.add_hairpins(vec![(at(4), at(8), true)]);
        assert_eq!(staff.at(at(3)), 49);
        assert_eq!(staff.at(at(6)), 68);
        assert_eq!(staff.at(at(8)), 88);
        assert_eq!(staff.at(at(20)), 88);
    }

    #[test]
    fn a_hairpin_without_a_goal_goes_one_step() {
        let mut staff = Loudness::default();
        staff.add_mark(at(0), Dynamic::Mf);
        // Too far away, and in the wrong direction.
        staff.add_mark(at(20), Dynamic::Pp);
        staff.add_hairpins(vec![(at(4), at(8), true), (at(8), at(12), false)]);
        assert_eq!(staff.at(at(8)), 88);
        assert_eq!(staff.at(at(12)), 75);
        assert_eq!(staff.at(at(20)), 36);
    }

    #[test]
    fn a_sudden_accent_is_for_one_note() {
        let mut staff = Loudness::default();
        staff.add_mark(at(0), Dynamic::P);
        staff.add_mark(at(2), Dynamic::Sfz);
        staff.add_mark(at(4), Dynamic::Sfpp);
        assert_eq!((staff.at(at(2)), staff.accent(at(2))), (49, 26));
        assert_eq!((staff.at(at(3)), staff.accent(at(3))), (49, 0));
        assert_eq!((staff.at(at(4)), staff.accent(at(4))), (36, 52));
    }
}
