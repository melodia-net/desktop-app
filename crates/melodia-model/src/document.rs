use crate::{
    Barline, Clef, GroupSymbol, Ids, Layout, LayoutId, Piece, PieceId, StaffGroup, Styles, Text,
};

/// Everything in one file: one piece or more, its look, and its layouts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    /// Hands out identities for new things.
    pub ids: Ids,
    /// The pieces, in reading order. Most documents have one.
    pub pieces: Vec<Piece>,
    /// Fonts, thicknesses and distances.
    pub styles: Styles,
    /// The full score first, then the linked parts.
    pub layouts: Vec<Layout>,
}

impl Document {
    /// Creates a document without music. It has the layout of a score.
    #[must_use]
    pub fn empty() -> Self {
        let mut ids = Ids::default();
        let score = Layout::new(ids.next(), "Score");
        Self {
            ids,
            pieces: Vec::new(),
            styles: Styles::default(),
            layouts: vec![score],
        }
    }

    /// Creates a document with one piece for one instrument, with a staff for
    /// each clef. Two staves or more are joined like those of a piano.
    #[must_use]
    pub fn with_instrument(name: impl Into<Text>, clefs: &[Clef], measures: usize) -> Self {
        let mut document = Self::empty();
        let ids = &mut document.ids;
        let mut piece = Piece::new(ids.next());
        piece.add_instrument(ids, name, clefs);
        if let [first, .., last] = piece.staves.as_slice() {
            piece.groups.push(StaffGroup {
                id: ids.next(),
                first: first.id,
                last: last.id,
                symbol: GroupSymbol::Brace,
                joined_barlines: true,
                name: Text::default(),
                short_name: Text::default(),
            });
        }
        piece.add_measures(ids, measures);
        if let Some(last) = piece.measures.last_mut() {
            last.barline = Barline::Final;
        }
        document.pieces.push(piece);
        document
    }

    /// A piece by its identity.
    #[must_use]
    pub fn piece(&self, id: PieceId) -> Option<&Piece> {
        self.pieces.iter().find(|piece| piece.id == id)
    }

    /// The layout of the full score.
    #[must_use]
    pub fn score(&self) -> Option<&Layout> {
        self.layouts.first()
    }

    /// A layout by its identity.
    #[must_use]
    pub fn layout(&self, id: LayoutId) -> Option<&Layout> {
        self.layouts.iter().find(|layout| layout.id == id)
    }

    /// How far something was moved by hand in a layout. A part follows the
    /// score until the same thing is moved in the part.
    #[must_use]
    pub fn adjustment(
        &self,
        layout: &Layout,
        element: crate::Element,
        handle: crate::Handle,
    ) -> Option<crate::Offset> {
        layout
            .adjustments
            .get(element, handle)
            .or_else(|| self.score()?.adjustments.get(element, handle))
    }
}

impl Default for Document {
    /// One treble staff with one empty measure.
    fn default() -> Self {
        Self::with_instrument(Text::default(), &[Clef::TREBLE], 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Element, EntryId, Handle, Length, Offset};

    #[test]
    fn a_part_follows_the_score_until_it_is_moved_there() {
        let mut document = Document::default();
        let part = Layout::new(document.ids.next(), "Violin");
        document.layouts.push(part);
        let stem = Element::Stem(EntryId::from(7));
        let moved = |evpu| Offset {
            x: Length::ZERO,
            y: Length::from_evpu(evpu),
        };
        let in_part =
            |document: &Document| document.adjustment(&document.layouts[1], stem, Handle::End);
        assert_eq!(in_part(&document), None);

        document.layouts[0]
            .adjustments
            .set(stem, Handle::End, moved(12));
        assert_eq!(in_part(&document), Some(moved(12)));

        document.layouts[1]
            .adjustments
            .set(stem, Handle::End, moved(-6));
        assert_eq!(in_part(&document), Some(moved(-6)));

        document.layouts[1].adjustments.reset(stem, Handle::End);
        assert_eq!(in_part(&document), Some(moved(12)));
    }
}
