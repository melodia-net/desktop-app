use serde::{Deserialize, Serialize};

/// Hands out the identities in a document. Each number is used once.
///
/// Selections, hand-made adjustments, slurs and undo all refer to things by
/// identity, so an identity must stay with its thing for as long as it exists,
/// and must never be used again.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Ids {
    last: u32,
}

impl Ids {
    /// Creates a source that has handed out every number up to `last`.
    #[must_use]
    pub const fn after(last: u32) -> Self {
        Self { last }
    }

    /// A new identity of the type that is asked for, such as [`EntryId`].
    ///
    /// # Panics
    /// Panics after four billion identities.
    #[expect(
        clippy::should_implement_trait,
        reason = "it makes many types and never ends"
    )]
    pub fn next<I: From<u32>>(&mut self) -> I {
        self.last = self
            .last
            .checked_add(1)
            .expect("a document holds at most four billion things");
        I::from(self.last)
    }

    /// The last number that was handed out, for saving.
    #[must_use]
    pub const fn last(&self) -> u32 {
        self.last
    }
}

macro_rules! ids {
    ($($(#[$doc:meta])* $name:ident;)*) => {$(
        $(#[$doc])*
        #[derive(
            Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(u32);

        impl From<u32> for $name {
            fn from(number: u32) -> Self {
                Self(number)
            }
        }

        impl $name {
            /// The number behind this identity, for saving.
            #[must_use]
            pub const fn number(self) -> u32 {
                self.0
            }
        }
    )*};
}

ids! {
    /// Identifies a [`Piece`](crate::Piece).
    PieceId;
    /// Identifies an [`Instrument`](crate::Instrument).
    InstrumentId;
    /// Identifies a [`Staff`](crate::Staff).
    StaffId;
    /// Identifies a [`StaffGroup`](crate::StaffGroup).
    GroupId;
    /// Identifies a [`Measure`](crate::Measure).
    MeasureId;
    /// Identifies an [`Entry`](crate::Entry).
    EntryId;
    /// Identifies a [`Note`](crate::Note).
    NoteId;
    /// Identifies anything attached to the music: an articulation, expression,
    /// line, chord symbol or text.
    MarkId;
    /// Identifies a [`StaffStyle`](crate::StaffStyle).
    StaffStyleId;
    /// Identifies a [`Layout`](crate::Layout).
    LayoutId;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_never_repeated_across_types() {
        let mut ids = Ids::default();
        let entry: EntryId = ids.next();
        let note: NoteId = ids.next();
        assert_ne!(entry.number(), note.number());

        let mut reopened = Ids::after(ids.last());
        assert_eq!(reopened.next::<NoteId>().number(), 3);
    }
}
