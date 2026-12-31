//! The way through a piece: repeats, endings and jumps.

use melodia_model::{NavigationKind, Piece, Until};

/// More measures than any performance has. A file could ask for repeats within
/// repeats without end.
const LIMIT: usize = 100_000;

/// The measures in the order in which they are played, by their index.
pub(crate) fn route(piece: &Piece) -> Vec<usize> {
    let measures = &piece.measures;
    let mut route = Vec::with_capacity(measures.len());
    let mut taken = vec![false; measures.len()];
    // Where the current repeated passage starts, and how often it was begun.
    let mut start = 0;
    let mut pass = 1;
    // After a jump back, what to look for. Repeats are then left out.
    let mut jump: Option<Until> = None;
    let mut ending = None;
    let mut at = 0;
    while at < measures.len() && route.len() < LIMIT {
        let measure = &measures[at];
        if measure.repeat_start && at != start {
            (start, pass) = (at, 1);
        }
        if let Some(own) = Volta::at(piece, at) {
            if own.is_only_first(piece, at) && (jump.is_some() || !own.passes.contains(&pass)) {
                // The music after it takes the place of the last ending.
                (at, start, pass) = (own.end, own.end, 1);
                continue;
            }
            let is_played = if jump.is_some() {
                own.is_last(piece)
            } else {
                own.passes.contains(&pass) || (own.is_last(piece) && pass > own.last_pass(piece))
            };
            if !is_played {
                at = own.end;
                continue;
            }
            ending = Some(own);
        }
        route.push(at);

        let own = ending.take_if(|own: &mut Volta| at + 1 >= own.end);
        let own = own.or_else(|| ending.clone());
        if let (Some(times), None) = (measure.repeat_end, jump) {
            let last = own.as_ref().map_or(0, |own| own.last_pass(piece));
            if pass < times.max(last) {
                pass += 1;
                at = start;
                ending = None;
                continue;
            }
            (start, pass) = (at + 1, 1);
        } else if own.is_some_and(|own| at + 1 >= own.end && own.is_last(piece)) {
            // The passage with its endings is over.
            (start, pass) = (at + 1, 1);
        }

        let mut next = at + 1;
        for sign in &measure.navigation {
            match (sign.kind, jump) {
                (NavigationKind::Fine, Some(Until::Fine)) => return route,
                (NavigationKind::ToCoda, Some(Until::Coda)) => {
                    let coda = find(piece, NavigationKind::Coda, at + 1);
                    if let Some(coda) = coda {
                        (next, start, pass, jump) = (coda, coda, 1, None);
                        break;
                    }
                }
                (NavigationKind::DaCapo(until), _) if !taken[at] => {
                    (next, start, pass, jump) = (0, 0, 1, Some(until));
                    taken[at] = true;
                    break;
                }
                (NavigationKind::DalSegno(until), _) if !taken[at] => {
                    let segno = (0..=at)
                        .rev()
                        .find(|&index| has(piece, index, NavigationKind::Segno))
                        .unwrap_or(0);
                    (next, start, pass, jump) = (segno, segno, 1, Some(until));
                    taken[at] = true;
                    break;
                }
                _ => {}
            }
        }
        at = next;
    }
    route
}

fn has(piece: &Piece, measure: usize, kind: NavigationKind) -> bool {
    let mut signs = piece.measures[measure].navigation.iter();
    signs.any(|sign| sign.kind == kind)
}

fn find(piece: &Piece, kind: NavigationKind, from: usize) -> Option<usize> {
    (from..piece.measures.len()).find(|&index| has(piece, index, kind))
}

/// An ending with its place.
#[derive(Clone)]
struct Volta {
    passes: Vec<u8>,
    /// The measure after it.
    end: usize,
}

impl Volta {
    fn at(piece: &Piece, measure: usize) -> Option<Self> {
        let ending = piece.measures.get(measure)?.ending.as_ref()?;
        Some(Self {
            passes: ending.passes.clone(),
            end: measure + usize::from(ending.measures.max(1)),
        })
    }

    /// Whether no other ending of the same passage follows.
    fn is_last(&self, piece: &Piece) -> bool {
        Self::at(piece, self.end).is_none()
    }

    /// Whether this ending goes back and has no other ending beside it, as in
    /// scores that leave out the bracket over the last one.
    fn is_only_first(&self, piece: &Piece, at: usize) -> bool {
        let goes_back = self.end.checked_sub(1).and_then(|last| {
            let measure = piece.measures.get(last)?;
            measure.repeat_end
        });
        let has_before = || {
            (0..at)
                .filter_map(|measure| Self::at(piece, measure))
                .any(|ending| ending.end == at)
        };
        goes_back.is_some() && self.is_last(piece) && !has_before()
    }

    /// The highest pass of this ending and those after it.
    fn last_pass(&self, piece: &Piece) -> u8 {
        let mut last = self.passes.iter().copied().max().unwrap_or(1);
        let mut at = self.end;
        while let Some(next) = Self::at(piece, at) {
            last = last.max(next.passes.iter().copied().max().unwrap_or(1));
            at = next.end;
        }
        last
    }
}

#[cfg(test)]
mod tests {
    use melodia_model::{Clef, Document, Ending, Navigation};

    use super::*;

    /// A piece whose measures are changed by `change`. The route counts from 1.
    fn play(measures: usize, change: impl FnOnce(&mut Builder)) -> Vec<usize> {
        let document = Document::with_instrument("Flute", &[Clef::TREBLE], measures);
        let mut builder = Builder(document);
        change(&mut builder);
        let route = route(&builder.0.pieces[0]);
        route.iter().map(|index| index + 1).collect()
    }

    struct Builder(Document);

    impl Builder {
        fn repeat(&mut self, from: usize, to: usize, times: u8) {
            let measures = &mut self.0.pieces[0].measures;
            measures[from - 1].repeat_start = true;
            measures[to - 1].repeat_end = Some(times);
        }

        fn ending(&mut self, at: usize, measures: u16, passes: &[u8]) {
            self.0.pieces[0].measures[at - 1].ending = Some(Ending {
                id: self.0.ids.next(),
                passes: passes.to_vec(),
                text: None,
                measures,
                closed: true,
            });
        }

        fn sign(&mut self, at: usize, kind: NavigationKind) {
            let id = self.0.ids.next();
            let sign = Navigation {
                id,
                kind,
                text: None,
            };
            self.0.pieces[0].measures[at - 1].navigation.push(sign);
        }
    }

    #[test]
    fn repeats_go_back_to_their_start() {
        assert_eq!(play(3, |_| {}), [1, 2, 3]);
        assert_eq!(play(4, |piece| piece.repeat(2, 3, 2)), [1, 2, 3, 2, 3, 4]);
        assert_eq!(play(2, |piece| piece.repeat(1, 1, 3)), [1, 1, 1, 2]);
        // The second repeat goes back to the end of the first.
        let two = play(3, |piece| {
            piece.0.pieces[0].measures[0].repeat_end = Some(2);
            piece.0.pieces[0].measures[2].repeat_end = Some(2);
        });
        assert_eq!(two, [1, 1, 2, 3, 2, 3]);
    }

    #[test]
    fn each_ending_has_its_pass() {
        let two = play(5, |piece| {
            piece.repeat(1, 3, 2);
            piece.ending(3, 1, &[1]);
            piece.ending(4, 1, &[2]);
        });
        assert_eq!(two, [1, 2, 3, 1, 2, 4, 5]);
        let three = play(4, |piece| {
            piece.repeat(1, 2, 2);
            piece.ending(2, 1, &[1, 2]);
            piece.ending(3, 1, &[3]);
        });
        assert_eq!(three, [1, 2, 1, 2, 1, 3, 4]);
    }

    #[test]
    fn a_first_ending_can_stand_alone() {
        let route = play(4, |piece| {
            piece.repeat(1, 2, 2);
            piece.ending(2, 1, &[1]);
            piece.sign(4, NavigationKind::DaCapo(Until::End));
        });
        assert_eq!(route, [1, 2, 1, 3, 4, 1, 3, 4]);
    }

    #[test]
    fn a_later_repeat_starts_after_the_endings() {
        let route = play(6, |piece| {
            piece.repeat(1, 3, 2);
            piece.ending(2, 2, &[1]);
            piece.ending(4, 1, &[2]);
            piece.0.pieces[0].measures[5].repeat_end = Some(2);
        });
        assert_eq!(route, [1, 2, 3, 1, 4, 5, 6, 5, 6]);
    }

    #[test]
    fn a_da_capo_leaves_repeats_out() {
        let route = play(4, |piece| {
            piece.repeat(1, 1, 2);
            piece.sign(2, NavigationKind::Fine);
            piece.sign(4, NavigationKind::DaCapo(Until::Fine));
        });
        assert_eq!(route, [1, 1, 2, 3, 4, 1, 2]);
    }

    #[test]
    fn a_da_capo_takes_the_last_ending() {
        let route = play(4, |piece| {
            piece.repeat(1, 2, 2);
            piece.ending(2, 1, &[1]);
            piece.ending(3, 1, &[2]);
            piece.sign(4, NavigationKind::DaCapo(Until::End));
        });
        assert_eq!(route, [1, 2, 1, 3, 4, 1, 3, 4]);
    }

    #[test]
    fn a_dal_segno_finds_the_coda() {
        let route = play(6, |piece| {
            piece.sign(2, NavigationKind::Segno);
            piece.sign(3, NavigationKind::ToCoda);
            piece.sign(4, NavigationKind::DalSegno(Until::Coda));
            piece.sign(6, NavigationKind::Coda);
        });
        assert_eq!(route, [1, 2, 3, 4, 2, 3, 6]);
    }
}
