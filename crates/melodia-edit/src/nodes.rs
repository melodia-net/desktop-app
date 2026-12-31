//! The entries of a voice as a tree, in which a tuplet holds its entries.
//!
//! Scores keep entries in a row, and a tuplet begins on the first one it
//! covers. That is good for reading and saving. To change one of them, it has
//! to be clear what is inside the tuplet and what is not.
//!
//! Inside a [`Group`], time is counted as it is written there. A triplet of
//! eighth notes is 3/8 long inside, and 1/4 outside.

use melodia_model::{Entry, EntryId, Fraction, Ids, Tuplet};

use crate::{Refusal, rests};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Node {
    /// Its own list of tuplets is empty.
    Entry(Box<Entry>),
    Tuplet(Tuplet, Group),
}

impl Node {
    /// The written time that it takes in its group. Nothing for a grace note.
    pub(crate) fn length(&self) -> Fraction {
        match self {
            Self::Entry(entry) if entry.grace.is_some() => Fraction::ZERO,
            Self::Entry(entry) => entry.duration.length(),
            Self::Tuplet(tuplet, group) => group.length() * tuplet.ratio(),
        }
    }

    fn first_entry(&mut self) -> Option<&mut Entry> {
        match self {
            Self::Entry(entry) => Some(entry),
            Self::Tuplet(_, group) => group.nodes.first_mut()?.first_entry(),
        }
    }

    pub(crate) fn is_plain_rest(&self) -> bool {
        match self {
            Self::Entry(entry) => {
                entry.is_rest() && entry.grace.is_none() && entry.articulations.is_empty()
            }
            Self::Tuplet(_, group) => group.is_rest(),
        }
    }
}

/// Entries and tuplets in a row, without gaps: a whole voice or the inside of a
/// tuplet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Group {
    pub(crate) nodes: Vec<Node>,
}

/// How much fits into a group, and how rests divide it.
#[derive(Clone, Copy)]
pub(crate) struct Room<'a> {
    pub(crate) length: Fraction,
    /// When the group starts in the measure.
    pub(crate) start: Fraction,
    pub(crate) beats: &'a [Fraction],
}

impl Room<'_> {
    /// The inside of a tuplet.
    pub(crate) fn of(tuplet: &Tuplet) -> Self {
        Self {
            length: tuplet.written_length(),
            start: Fraction::ZERO,
            beats: rests::no_beats(),
        }
    }

    /// Rests between two moments.
    pub(crate) fn rests(
        &self,
        from: Fraction,
        to: Fraction,
        ids: &mut Ids,
    ) -> Result<Vec<Node>, Refusal> {
        let durations = rests::fill(self.start + from, self.start + to, self.beats)
            .ok_or(Refusal::NotPossible)?;
        let rest = |duration| Node::Entry(Box::new(Entry::rest(ids.next(), duration)));
        Ok(durations.into_iter().map(rest).collect())
    }
}

impl Group {
    pub(crate) fn read(entries: Vec<Entry>) -> Self {
        // The groups that are open, from the outside in, with the time left in
        // each tuplet.
        let mut open: Vec<(Tuplet, Self, Fraction)> = Vec::new();
        let mut whole = Self::default();
        for mut entry in entries {
            let tuplets = std::mem::take(&mut entry.tuplets).into_iter();
            open.extend(
                tuplets
                    .filter(|tuplet| tuplet.count > 0)
                    .map(|tuplet| (tuplet, Self::default(), tuplet.written_length())),
            );
            let mut node = Node::Entry(Box::new(entry));
            // A node that fills its tuplet closes it, and the tuplet then goes
            // into the group around it.
            loop {
                let length = node.length();
                let Some((_, group, left)) = open.last_mut() else {
                    whole.nodes.push(node);
                    break;
                };
                group.nodes.push(node);
                *left -= length;
                if *left > Fraction::ZERO {
                    break;
                }
                let Some((tuplet, group, _)) = open.pop() else {
                    break;
                };
                node = Node::Tuplet(tuplet, group);
            }
        }
        // The measure ended within a tuplet.
        while let Some((tuplet, group, _)) = open.pop() {
            let around = open.last_mut().map_or(&mut whole, |(_, group, _)| group);
            around.nodes.push(Node::Tuplet(tuplet, group));
        }
        whole
    }

    pub(crate) fn write(self) -> Vec<Entry> {
        let mut entries = Vec::new();
        self.write_to(&mut Vec::new(), &mut entries);
        entries
    }

    fn write_to(self, starting: &mut Vec<Tuplet>, entries: &mut Vec<Entry>) {
        for node in self.nodes {
            match node {
                Node::Entry(mut entry) => {
                    // A tuplet begins on the first note that takes time.
                    if entry.grace.is_none() {
                        entry.tuplets = std::mem::take(starting);
                    }
                    entries.push(*entry);
                }
                Node::Tuplet(tuplet, group) => {
                    if !group.nodes.is_empty() {
                        starting.push(tuplet);
                        group.write_to(starting, entries);
                    }
                }
            }
        }
    }

    pub(crate) fn length(&self) -> Fraction {
        self.nodes.iter().map(Node::length).sum()
    }

    pub(crate) fn is_rest(&self) -> bool {
        self.nodes.iter().all(Node::is_plain_rest)
    }

    pub(crate) fn is_in_tuplet(&self, at: Fraction) -> bool {
        self.starts().any(|(start, node)| {
            matches!(node, Node::Tuplet(..)) && start <= at && at < start + node.length()
        })
    }

    /// The nodes with the moments at which they start.
    pub(crate) fn starts(&self) -> impl Iterator<Item = (Fraction, &Node)> {
        let mut at = Fraction::ZERO;
        self.nodes.iter().map(move |node| {
            let start = at;
            at += node.length();
            (start, node)
        })
    }

    /// Finds the innermost group at a moment, and does something to it at that
    /// moment. Tuplets are filled up with rests afterwards.
    pub(crate) fn at_moment<T>(
        &mut self,
        at: Fraction,
        room: Room<'_>,
        ids: &mut Ids,
        act: impl FnOnce(&mut Self, Fraction, Room<'_>, &mut Ids) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        let is_here = |(start, node): (Fraction, &Node)| start <= at && at < start + node.length();
        let found = self.starts().position(is_here);
        if let Some(index) = found {
            let start: Fraction = self.nodes[..index].iter().map(Node::length).sum();
            if let Node::Tuplet(tuplet, group) = &mut self.nodes[index] {
                let inside = (at - start) / tuplet.ratio();
                let result = group.at_moment(inside, Room::of(tuplet), ids, act)?;
                group.fill(Room::of(tuplet), ids)?;
                return Ok(result);
            }
        }
        act(self, at, room, ids)
    }

    /// Finds the group that holds an entry, and does something to it at the
    /// entry's index. Tuplets are filled up with rests afterwards.
    pub(crate) fn at_entry<T>(
        &mut self,
        id: EntryId,
        room: Room<'_>,
        ids: &mut Ids,
        act: impl FnOnce(&mut Self, usize, Room<'_>, &mut Ids) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        let index = self
            .nodes
            .iter()
            .position(|node| node.holds(id))
            .ok_or(Refusal::Gone)?;
        if let Node::Tuplet(tuplet, group) = &mut self.nodes[index] {
            let result = group.at_entry(id, Room::of(tuplet), ids, act)?;
            group.fill(Room::of(tuplet), ids)?;
            return Ok(result);
        }
        act(self, index, room, ids)
    }

    /// Takes an entry out, and what is after it in its group moves earlier. A
    /// tuplet without notes goes too.
    pub(crate) fn delete(&mut self, id: EntryId, ids: &mut Ids) -> Result<(), Refusal> {
        let holds = |node: &Node| node.holds(id);
        let index = self.nodes.iter().position(holds).ok_or(Refusal::Gone)?;
        if let Node::Tuplet(tuplet, group) = &mut self.nodes[index] {
            group.delete(id, ids)?;
            if !group.is_rest() {
                return group.fill(Room::of(tuplet), ids);
            }
        }
        self.nodes.remove(index);
        Ok(())
    }

    /// Puts something over whatever is at a moment. What is only partly covered
    /// gives way to rests, so that all that follows keeps its time. A note in the
    /// place of another takes over its identity, so that slurs hold on to it.
    /// Returns the first entry that was put there.
    pub(crate) fn put(
        &mut self,
        mut new: Node,
        at: Fraction,
        room: Room<'_>,
        ids: &mut Ids,
    ) -> Result<EntryId, Refusal> {
        let end = at + new.length();
        if end > room.length {
            return Err(Refusal::TooLong);
        }
        let before = self.length();
        if before < at {
            self.nodes.extend(room.rests(before, at, ids)?);
        }
        let index = self.cut(at, room, ids)?;
        // Grace notes before the next entry that stays belong to that one.
        let mut covered = at;
        let mut last = index;
        while covered < end && last < self.nodes.len() {
            covered += self.nodes[last].length();
            last += 1;
        }
        if let Some(Node::Entry(old)) = self.nodes.get(index)
            && !old.is_rest()
            && let Some(first) = new.first_entry()
        {
            first.id = old.id;
        }
        let id = new.first_entry().ok_or(Refusal::NotPossible)?.id;
        let mut new = vec![new];
        if covered > end {
            new.extend(room.rests(end, covered, ids)?);
        }
        self.nodes.splice(index..last, new);
        Ok(id)
    }

    /// Puts something at a moment, before what is there.
    pub(crate) fn insert(
        &mut self,
        new: Node,
        at: Fraction,
        room: Room<'_>,
        ids: &mut Ids,
    ) -> Result<(), Refusal> {
        let before = self.length();
        if before < at {
            self.nodes.extend(room.rests(before, at, ids)?);
        }
        let index = self.cut(at, room, ids)?;
        self.nodes.insert(index, new);
        self.settle(room, ids)
    }

    /// The index of the entry that starts at a moment, after any grace notes.
    /// An entry that sounds on is shortened, and rests take the time that it
    /// leaves.
    fn cut(&mut self, at: Fraction, room: Room<'_>, ids: &mut Ids) -> Result<usize, Refusal> {
        let found = self
            .starts()
            .enumerate()
            .find(|(_, (start, node))| at < *start + node.length())
            .map(|(index, (start, _))| (index, start));
        let Some((index, start)) = found else {
            return Ok(self.nodes.len());
        };
        if start == at {
            return Ok(index);
        }
        let Node::Entry(entry) = &mut self.nodes[index] else {
            return Err(Refusal::NotPossible);
        };
        let end = start + entry.duration.length();
        let durations = rests::fill(room.start + start, room.start + at, room.beats)
            .ok_or(Refusal::NotPossible)?;
        let mut parts = Vec::new();
        for (number, duration) in durations.iter().enumerate() {
            let is_last = number + 1 == durations.len();
            let mut part = if number == 0 {
                (**entry).clone()
            } else {
                let mut part = Entry::rest(ids.next(), *duration);
                part.notes.clone_from(&entry.notes);
                for note in &mut part.notes {
                    note.id = ids.next();
                    note.tie_from_nowhere = false;
                }
                part
            };
            part.duration = *duration;
            for note in &mut part.notes {
                note.tie = (!is_last).then(Default::default);
            }
            parts.push(Node::Entry(Box::new(part)));
        }
        let count = parts.len();
        parts.extend(room.rests(at, end, ids)?);
        self.nodes.splice(index..=index, parts);
        Ok(index + count)
    }

    /// Makes what is in the group fit again after something grew. Only rests at
    /// the end give way.
    pub(crate) fn settle(&mut self, room: Room<'_>, ids: &mut Ids) -> Result<(), Refusal> {
        let mut length = self.length();
        let mut has_made_way = false;
        while length > room.length {
            let last = self.nodes.pop_if(|node| node.is_plain_rest());
            length -= last.ok_or(Refusal::TooLong)?.length();
            has_made_way = true;
        }
        if has_made_way {
            self.fill(room, ids)?;
        }
        Ok(())
    }

    /// Fills the group with rests to its end.
    pub(crate) fn fill(&mut self, room: Room<'_>, ids: &mut Ids) -> Result<(), Refusal> {
        let length = self.length();
        if length < room.length {
            self.nodes.extend(room.rests(length, room.length, ids)?);
        }
        Ok(())
    }
}

impl Node {
    /// Does something to each entry in it.
    pub(crate) fn each(&mut self, act: &mut impl FnMut(&mut Entry)) {
        match self {
            Self::Entry(entry) => act(entry),
            Self::Tuplet(_, group) => group.nodes.iter_mut().for_each(|node| node.each(act)),
        }
    }

    pub(crate) fn holds(&self, id: EntryId) -> bool {
        match self {
            Self::Entry(entry) => entry.id == id,
            Self::Tuplet(_, group) => group.nodes.iter().any(|node| node.holds(id)),
        }
    }
}
