//! Linked parts, and the pages of a score or a part.

use std::collections::BTreeSet;

use melodia_model::{
    Document, Element, Handle, Ids, Insert, Layout, LayoutId, Length, MeasureId, NumberStyle,
    Offset, PageFormat, PageSide, PageText, PageTextKind, PieceId, PieceLayout, StaffId,
    SystemSettings, SystemStaff, SystemStart, Text, TextContent, TextRun,
};

use crate::Refusal;
use crate::change::Change;
use crate::enter::Written;
use crate::find;

/// The sizes that can be read, in percent.
const SIZES: std::ops::RangeInclusive<u16> = 5..=1000;
/// More empty pages than anyone means.
const MOST_BLANK_PAGES: u16 = 100;
/// As much as Finale's own parts join.
const JOINED_RESTS: u16 = 2;
/// Paper that is higher than this does not fit on a music stand or in a common
/// printer. Parts then get their own.
const HIGHEST_PART: Length = Length::from_mm(320);

/// A linked part that is about to be made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewPart {
    /// Its name.
    pub name: Text,
    /// The staves that it shows of each piece, from top to bottom. Other pieces
    /// are left out.
    pub staves: Vec<(PieceId, Vec<StaffId>)>,
}

/// A linked part in the list of all of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartEdit {
    /// The part, or nothing for a new one.
    pub layout: Option<LayoutId>,
    /// What it is called and shows from now on.
    pub part: NewPart,
}

/// A change to the score or a linked part as something on pages. The music
/// stays as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutEdit {
    /// Another name.
    Name(Text),
    /// The staves that are shown of a piece, from top to bottom. All of them
    /// without a list. An empty list leaves out the piece.
    Staves(PieceId, Option<Vec<StaffId>>),
    /// Paper, margins and size.
    Page(PageFormat),
    /// The number of the first page.
    FirstPageNumber(i32),
    /// The numbers on the pages.
    Numbering(Numbering),
    /// Shows at least this many empty measures as one long rest, or none so.
    JoinRests(Option<u16>),
    /// Puts exactly the measures between these starts on systems, and locks
    /// them. The last one ends before `until`, or with the piece.
    Systems {
        /// The first measure of each system, in order.
        starts: Vec<MeasureId>,
        /// What comes after them, and starts a system too.
        until: Option<MeasureId>,
    },
    /// Puts so many measures on each system, from a measure to another.
    FitMeasures {
        /// The first measure. It starts a system.
        from: MeasureId,
        /// The last measure.
        to: MeasureId,
        /// How many go on a line.
        count: usize,
    },
    /// Frees the systems that start at these measures, and where the next one
    /// starts unless that is locked too. Pages that were set together with a
    /// lock are freed too, other page breaks stay.
    Unlock(Vec<MeasureId>),
    /// Frees all systems and forgets their places and sizes, so that the pages
    /// are made anew. Page breaks without a lock stay.
    Redo,
    /// Whether a measure must start a system or a page.
    Break(MeasureId, SystemStart),
    /// Leaves pages empty before a measure, which then starts a page, or after
    /// the music.
    BlankPages {
        /// The measure, or nothing for the end.
        before: Option<MeasureId>,
        /// How many.
        count: u16,
    },
    /// Changes the systems that start at these measures.
    System(Vec<MeasureId>, SystemEdit),
    /// Sets the width of measures at full size, or lets it follow the music.
    MeasureWidth(Vec<MeasureId>, Option<Length>),
    /// Moves something to a distance from its automatic place. Nothing puts it
    /// back. In a part that is the place in the score.
    Move(Element, Handle, Option<Offset>),
    /// Puts things back that were moved here: in a part to their place in the
    /// score, which it then follows again.
    PutBack(Vec<Element>),
}

/// The numbers on the pages of the score or a part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Numbering {
    /// That of the first page.
    pub first: i32,
    /// How they are written.
    pub style: NumberStyle,
    /// Where they are.
    pub place: NumberPlace,
}

/// Where page numbers are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberPlace {
    /// Where they are now, which can be anywhere.
    Kept,
    /// Nowhere.
    None,
    /// In one place on all pages, or mirrored on left pages.
    At {
        /// The side of the page.
        side: PageSide,
        /// At the bottom instead of the top.
        bottom: bool,
        /// How many pages at the start have none.
        without: u32,
    },
}

/// How far page numbers are from the music, in the margin.
const NUMBER_DISTANCE: Length = Length::from_mm(8);

/// The page numbers as they are, to change and give back to
/// [`LayoutEdit::Numbering`].
#[must_use]
pub fn numbering(layout: &Layout) -> Numbering {
    let mut texts = layout.texts.iter().filter(|text| is_number(text));
    let place = match (texts.next(), texts.next()) {
        (None, _) => NumberPlace::None,
        (Some(text), None)
            if !text.from_edge && text.last_page.is_none() && text.only_on.is_none() =>
        {
            NumberPlace::At {
                side: text.side,
                bottom: text.bottom,
                without: text.first_page.saturating_sub(1),
            }
        }
        _ => NumberPlace::Kept,
    };
    Numbering {
        first: layout.first_page_number,
        style: layout.number_style,
        place,
    }
}

fn is_number(text: &PageText) -> bool {
    let is = |run: &TextRun| matches!(run.content, TextContent::Insert(Insert::PageNumber));
    text.text.runs.iter().any(is)
}

/// A place that is there already keeps its text and its exact distance.
fn set_numbering(change: &mut Change<'_>, index: usize, new: Numbering) -> Result<(), Refusal> {
    let old = numbering(&change.document().layouts[index]);
    let id = change.ids().next();
    let layout = change.layout(index);
    layout.first_page_number = new.first;
    layout.number_style = new.style;
    if new.place == old.place {
        return Ok(());
    }
    let NumberPlace::At {
        side,
        bottom,
        without,
    } = new.place
    else {
        if new.place == NumberPlace::None {
            layout.texts.retain(|text| !is_number(text));
        }
        return Ok(());
    };
    let first_page = without.checked_add(1).ok_or(Refusal::NotPossible)?;
    if let NumberPlace::At {
        side: old_side,
        bottom: old_bottom,
        ..
    } = old.place
        && (old_side, old_bottom) == (side, bottom)
        && let Some(text) = layout.texts.iter_mut().find(|text| is_number(text))
    {
        text.first_page = first_page;
        return Ok(());
    }
    // The words around a number stay, such as in "Page 3".
    let found = layout.texts.iter().find(|text| is_number(text));
    let text = found.map_or_else(|| Text::insert(Insert::PageNumber), |old| old.text.clone());
    layout.texts.retain(|text| !is_number(text));
    let y = if bottom {
        NUMBER_DISTANCE
    } else {
        -NUMBER_DISTANCE
    };
    layout.texts.push(PageText {
        id,
        text,
        kind: PageTextKind::PageNumber,
        first_page,
        last_page: None,
        only_on: None,
        side,
        bottom,
        from_edge: false,
        offset: Offset { x: Length::ZERO, y },
    });
    Ok(())
}

/// A change to a system. Nothing means automatic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemEdit {
    /// Size in percent, on top of the page's.
    Size(Option<u16>),
    /// Distance from the system above, or from the top margin.
    Distance(Option<Length>),
    /// Space between the left margin and the system.
    IndentLeft(Option<Length>),
    /// Space between the system and the right margin.
    IndentRight(Option<Length>),
    /// Distance of a staff from the first one.
    StaffDistance(StaffId, Option<Length>),
    /// Size of a staff in percent, on top of the system's.
    StaffSize(StaffId, Option<u16>),
    /// Shows or hides a staff.
    StaffVisible(StaffId, Option<bool>),
}

/// A part for every instrument that has none of its own among those that are
/// there already.
#[must_use]
pub fn missing_parts(document: &Document, there: &[NewPart]) -> Vec<NewPart> {
    let mut parts: Vec<NewPart> = Vec::new();
    let has_part = |piece: PieceId, staves: &[StaffId]| {
        let own = there.iter().flat_map(|part| &part.staves);
        own.into_iter()
            .any(|(id, own)| *id == piece && own == staves)
    };
    let mut names: Vec<String> = there.iter().map(|part| part.name.to_plain()).collect();
    for piece in &document.pieces {
        // Pieces of one document are mostly for the same players.
        let mut used = BTreeSet::new();
        for instrument in &piece.instruments {
            if instrument.staves.is_empty() || has_part(piece.id, &instrument.staves) {
                continue;
            }
            let plain = instrument.name.to_plain();
            let same = parts.iter().position(|part| {
                !plain.trim().is_empty() && part.name.to_plain() == plain && {
                    part.staves.iter().all(|(other, _)| *other != piece.id)
                }
            });
            if let Some(index) = same.filter(|index| used.insert(*index)) {
                parts[index]
                    .staves
                    .push((piece.id, instrument.staves.clone()));
                continue;
            }
            let base = if plain.trim().is_empty() {
                None
            } else {
                Some(plain)
            };
            let mut name = base.clone().unwrap_or_default();
            let mut number = 1;
            while name.is_empty() || names.contains(&name) {
                number += 1;
                name = match &base {
                    Some(base) => format!("{base} {number}"),
                    None => (number - 1).to_string(),
                };
            }
            // Fonts and symbols such as a flat stay, unless a number is added.
            let text = if base.as_ref() == Some(&name) {
                instrument.name.clone()
            } else {
                Text::from(name.as_str())
            };
            names.push(name);
            used.insert(parts.len());
            parts.push(NewPart {
                name: text,
                staves: vec![(piece.id, instrument.staves.clone())],
            });
        }
    }
    parts
}

/// The parts as they are, to change and give back to
/// [`Command::SetParts`](crate::Command::SetParts).
#[must_use]
pub fn parts(document: &Document) -> Vec<PartEdit> {
    let parts = document.layouts.iter().skip(1);
    parts
        .map(|layout| PartEdit {
            layout: Some(layout.id),
            part: as_part(document, layout),
        })
        .collect()
}

fn as_part(document: &Document, layout: &Layout) -> NewPart {
    let staves = document.pieces.iter().filter_map(|piece| {
        let own = layout.pieces.get(&piece.id);
        if own.is_some_and(|own| own.excluded) {
            return None;
        }
        let all = || piece.staves.iter().map(|staff| staff.id).collect();
        let chosen = own.and_then(|own| own.staves.clone());
        Some((piece.id, chosen.unwrap_or_else(all)))
    });
    NewPart {
        name: layout.name.clone(),
        staves: staves.collect(),
    }
}

pub(crate) fn set_parts(change: &mut Change<'_>, parts: &[PartEdit]) -> Result<Written, Refusal> {
    for PartEdit { part, .. } in parts {
        if part.staves.iter().all(|(_, staves)| staves.is_empty()) {
            return Err(Refusal::NotPossible);
        }
        for (piece, staves) in &part.staves {
            check_staves(change.document(), *piece, staves)?;
        }
    }
    let document = change.document();
    let score = document.score().cloned().ok_or(Refusal::Gone)?;
    let pieces: Vec<PieceId> = document.pieces.iter().map(|piece| piece.id).collect();
    let mut layouts = vec![score.clone()];
    for PartEdit { layout, part } in parts {
        let Some(id) = layout else {
            layouts.push(make(part, &score, &pieces, change.ids()));
            continue;
        };
        let document = change.document();
        let mut old = document.layout(*id).ok_or(Refusal::Gone)?.clone();
        if layouts.iter().any(|other| other.id == *id) {
            return Err(Refusal::NotPossible);
        }
        if as_part(document, &old) != *part {
            old.name = part.name.clone();
            show_staves(&mut old, part, &pieces);
        }
        layouts.push(old);
    }
    *change.layouts() = layouts;
    Ok((None, None))
}

fn show_staves(layout: &mut Layout, part: &NewPart, pieces: &[PieceId]) {
    for &piece in pieces {
        let staves = part.staves.iter().find(|(id, _)| *id == piece);
        let staves = staves.filter(|(_, staves)| !staves.is_empty());
        let own = layout.pieces.entry(piece).or_default();
        own.excluded = staves.is_none();
        own.staves = staves.map(|(_, staves)| staves.clone());
    }
}

fn make(part: &NewPart, score: &Layout, pieces: &[PieceId], ids: &mut Ids) -> Layout {
    let mut layout = Layout::new(ids.next(), part.name.clone());
    layout.concert_pitch = score.concert_pitch;
    layout.join_rests = Some(JOINED_RESTS);
    layout.page.size = score.page.size.max(PageFormat::default().size);
    if score.page.height <= HIGHEST_PART && score.page.width <= score.page.height {
        let size = layout.page.size;
        layout.page = PageFormat { size, ..score.page };
    }
    show_staves(&mut layout, part, pieces);
    layout.texts = texts(score, ids);
    layout
}

/// The texts of the score for a part, with the name of the part.
fn texts(score: &Layout, ids: &mut Ids) -> Vec<PageText> {
    let mut texts = score.texts.clone();
    for text in &mut texts {
        text.id = ids.next();
    }
    let is_name = |text: &PageText| text.text == Text::insert(Insert::LayoutName);
    if !texts.iter().any(is_name) {
        texts.push(PageText {
            id: ids.next(),
            text: Text::insert(Insert::LayoutName),
            kind: PageTextKind::RunningHead,
            first_page: 1,
            last_page: Some(1),
            only_on: None,
            side: PageSide::Left,
            bottom: false,
            from_edge: false,
            offset: Offset::default(),
        });
    }
    texts
}

fn check_staves(document: &Document, piece: PieceId, staves: &[StaffId]) -> Result<(), Refusal> {
    let piece = document.piece(piece).ok_or(Refusal::Gone)?;
    if !staves.iter().all(|&staff| piece.staff(staff).is_some()) {
        return Err(Refusal::Gone);
    }
    let different: BTreeSet<_> = staves.iter().collect();
    if different.len() == staves.len() {
        Ok(())
    } else {
        Err(Refusal::NotPossible)
    }
}

pub(crate) fn edit(
    change: &mut Change<'_>,
    id: LayoutId,
    edit: &LayoutEdit,
) -> Result<Written, Refusal> {
    let mut layouts = change.document().layouts.iter();
    let index = layouts
        .position(|layout| layout.id == id)
        .ok_or(Refusal::Gone)?;
    match edit {
        LayoutEdit::Name(name) => change.layout(index).name = name.clone(),
        LayoutEdit::Staves(piece, staves) => set_staves(change, index, *piece, staves.as_deref())?,
        LayoutEdit::Page(page) => {
            check_page(page)?;
            change.layout(index).page = *page;
        }
        LayoutEdit::FirstPageNumber(number) => change.layout(index).first_page_number = *number,
        LayoutEdit::Numbering(numbering) => set_numbering(change, index, *numbering)?,
        LayoutEdit::JoinRests(least) => change.layout(index).join_rests = *least,
        LayoutEdit::Systems { starts, until } => set_systems(change, index, starts, *until)?,
        LayoutEdit::FitMeasures { from, to, count } => {
            let (piece, first) = find::measure(change.document(), *from)?;
            let (other, last) = find::measure(change.document(), *to)?;
            if piece != other || first > last || *count == 0 {
                return Err(Refusal::NotPossible);
            }
            let measures = &change.document().pieces[piece].measures;
            let starts = measures[first..=last].iter().step_by(*count);
            let starts: Vec<MeasureId> = starts.map(|measure| measure.id).collect();
            let until = measures.get(last + 1).map(|measure| measure.id);
            set_systems(change, index, &starts, until)?;
        }
        LayoutEdit::Unlock(starts) => {
            for &start in starts {
                unlock_system(change, index, start)?;
            }
        }
        LayoutEdit::Redo => {
            for own in change.layout(index).pieces.values_mut() {
                for settings in own.systems.values_mut() {
                    unlock(settings);
                    // Whoever hides a staff or leaves a page empty means it.
                    settings.distance = None;
                    settings.size = None;
                    (settings.indent_left, settings.indent_right) = (None, None);
                    for staff in settings.staves.values_mut() {
                        (staff.distance, staff.size) = (None, None);
                    }
                }
                tidy(own);
            }
        }
        LayoutEdit::Break(measure, start) => {
            let piece = piece_of(change, *measure)?;
            with_settings(change.layout(index), piece, *measure, |settings| {
                settings.start = *start;
                if *start == SystemStart::Auto {
                    settings.blank_pages = 0;
                }
            });
        }
        LayoutEdit::BlankPages { before, count } => {
            if *count > MOST_BLANK_PAGES {
                return Err(Refusal::TooLong);
            }
            if let Some(measure) = before {
                let piece = piece_of(change, *measure)?;
                with_settings(change.layout(index), piece, *measure, |settings| {
                    settings.blank_pages = *count;
                    if *count > 0 {
                        settings.start = SystemStart::Page;
                    }
                });
            } else {
                change.layout(index).blank_pages_after = *count;
            }
        }
        LayoutEdit::System(starts, edit) => edit_systems(change, index, starts, *edit)?,
        LayoutEdit::MeasureWidth(measures, width) => {
            if width.is_some_and(|width| width <= Length::ZERO) {
                return Err(Refusal::NotPossible);
            }
            for &measure in measures {
                let piece = piece_of(change, measure)?;
                let own = change.layout(index).pieces.entry(piece).or_default();
                match width {
                    Some(width) => own.measure_widths.insert(measure, *width),
                    None => own.measure_widths.remove(&measure),
                };
            }
        }
        LayoutEdit::Move(element, handle, to) => change.move_by_hand(index, *element, *handle, *to),
        LayoutEdit::PutBack(elements) => {
            let moves = change.document().layouts[index].adjustments.iter();
            let own: Vec<_> = moves
                .filter(|(element, ..)| elements.contains(element))
                .map(|(element, handle, _)| (element, handle))
                .collect();
            for (element, handle) in own {
                change.move_by_hand(index, element, handle, None);
            }
        }
    }
    Ok((None, None))
}

pub(crate) fn set_pages(
    change: &mut Change<'_>,
    pages: &[(LayoutId, PageFormat)],
) -> Result<Written, Refusal> {
    for (id, page) in pages {
        edit(change, *id, &LayoutEdit::Page(*page))?;
    }
    Ok((None, None))
}

/// Anything smaller has no room for a staff.
const LEAST: Length = Length::from_mm(20);

fn check_page(page: &PageFormat) -> Result<(), Refusal> {
    let margins = [Some(page.margins), page.left_pages];
    let fits = margins.into_iter().flatten().all(|own| {
        let top = page
            .first_page_top
            .map_or(own.top, |first| first.max(own.top));
        page.width - own.left - own.right >= LEAST && page.height - top - own.bottom >= LEAST
    });
    if fits && SIZES.contains(&page.size) {
        Ok(())
    } else {
        Err(Refusal::NotPossible)
    }
}

fn piece_of(change: &Change<'_>, measure: MeasureId) -> Result<PieceId, Refusal> {
    let (piece, _) = find::measure(change.document(), measure)?;
    Ok(change.document().pieces[piece].id)
}

fn set_staves(
    change: &mut Change<'_>,
    index: usize,
    piece: PieceId,
    staves: Option<&[StaffId]>,
) -> Result<(), Refusal> {
    check_staves(change.document(), piece, staves.unwrap_or_default())?;
    let own = change.layout(index).pieces.entry(piece).or_default();
    own.excluded = staves.is_some_and(<[_]>::is_empty);
    if !own.excluded {
        own.staves = staves.map(<[_]>::to_vec);
    }
    Ok(())
}

/// Changes what is set at a measure, and forgets it if nothing is left.
fn with_settings(
    layout: &mut Layout,
    piece: PieceId,
    measure: MeasureId,
    edit: impl FnOnce(&mut SystemSettings),
) {
    let own = layout.pieces.entry(piece).or_default();
    edit(own.systems.entry(measure).or_default());
    tidy(own);
}

fn tidy(own: &mut PieceLayout) {
    for settings in own.systems.values_mut() {
        settings
            .staves
            .retain(|_, staff| *staff != SystemStaff::default());
    }
    own.systems
        .retain(|_, settings| *settings != SystemSettings::default());
}

fn unlock_system(change: &mut Change<'_>, index: usize, start: MeasureId) -> Result<(), Refusal> {
    let (piece, place) = find::measure(change.document(), start)?;
    let piece = &change.document().pieces[piece];
    let id = piece.id;
    let after: Vec<MeasureId> = (piece.measures[place + 1..].iter())
        .map(|measure| measure.id)
        .collect();
    let layout = change.layout(index);
    with_settings(layout, id, start, unlock);
    // A lock also needs the start of what follows it. That goes with it.
    let own = layout.pieces.entry(id).or_default();
    let mut set = after
        .iter()
        .filter_map(|id| Some((*id, own.systems.get(id)?)));
    let next = set.find(|(_, settings)| settings.start != SystemStart::Auto);
    if let Some((next, settings)) = next
        && settings.start == SystemStart::System
        && !settings.locked
    {
        with_settings(layout, id, next, unlock);
    }
    Ok(())
}

fn unlock(settings: &mut SystemSettings) {
    let is_page = settings.start == SystemStart::Page;
    let stays = is_page && (!settings.locked || settings.blank_pages > 0);
    if !stays {
        settings.start = SystemStart::Auto;
    }
    settings.locked = false;
}

fn set_systems(
    change: &mut Change<'_>,
    index: usize,
    starts: &[MeasureId],
    until: Option<MeasureId>,
) -> Result<(), Refusal> {
    let first = *starts.first().ok_or(Refusal::NothingToDo)?;
    let (piece, first) = find::measure(change.document(), first)?;
    let content = &change.document().pieces[piece];
    let places: Option<Vec<usize>> = (starts.iter().chain(&until))
        .map(|&id| content.measure_index(id))
        .collect();
    let places = places.ok_or(Refusal::NotPossible)?;
    if !places.is_sorted_by(|before, after| before < after) {
        return Err(Refusal::NotPossible);
    }
    let end = until
        .and_then(|id| content.measure_index(id))
        .unwrap_or(content.measures.len());
    let measures = content.measures[first..end].iter();
    let measures: Vec<MeasureId> = measures.map(|measure| measure.id).collect();
    let piece = content.id;
    let own = change.layout(index).pieces.entry(piece).or_default();
    for measure in measures {
        let settings = own.systems.entry(measure).or_default();
        if starts.contains(&measure) {
            settings.locked = true;
            // A page stays where it was turned.
            if settings.start == SystemStart::Auto {
                settings.start = SystemStart::System;
            }
        } else {
            // What was set for a system goes with it.
            *settings = SystemSettings::default();
        }
    }
    if let Some(until) = until {
        let settings = own.systems.entry(until).or_default();
        if settings.start == SystemStart::Auto {
            settings.start = SystemStart::System;
        }
    }
    tidy(own);
    Ok(())
}

fn edit_systems(
    change: &mut Change<'_>,
    index: usize,
    starts: &[MeasureId],
    edit: SystemEdit,
) -> Result<(), Refusal> {
    if let SystemEdit::Size(Some(size)) | SystemEdit::StaffSize(_, Some(size)) = edit
        && !SIZES.contains(&size)
    {
        return Err(Refusal::NotPossible);
    }
    let page = &change.document().layouts[index].page;
    let width = page.width - page.margins.left - page.margins.right;
    let mut fits = true;
    if let SystemEdit::Distance(Some(distance)) = edit
        && distance.abs() > page.height
    {
        return Err(Refusal::NotPossible);
    }
    for &start in starts {
        let (piece, place) = find::measure(change.document(), start)?;
        let piece = &change.document().pieces[piece];
        if let SystemEdit::StaffDistance(staff, _)
        | SystemEdit::StaffSize(staff, _)
        | SystemEdit::StaffVisible(staff, _) = edit
            && piece.staff(staff).is_none()
        {
            return Err(Refusal::Gone);
        }
        let piece = piece.id;
        with_settings(change.layout(index), piece, start, |settings| {
            let staves = &mut settings.staves;
            let is_set = match edit {
                SystemEdit::Size(size) => {
                    settings.size = size.filter(|size| *size != 100);
                    settings.size.is_some()
                }
                SystemEdit::Distance(distance) => {
                    settings.distance = distance;
                    distance.is_some()
                }
                SystemEdit::IndentLeft(indent) => {
                    settings.indent_left = indent;
                    indent.is_some()
                }
                SystemEdit::IndentRight(indent) => {
                    settings.indent_right = indent;
                    indent.is_some()
                }
                SystemEdit::StaffDistance(id, distance) => {
                    staves.entry(id).or_default().distance = distance;
                    distance.is_some()
                }
                SystemEdit::StaffSize(id, size) => {
                    staves.entry(id).or_default().size = size.filter(|size| *size != 100);
                    size.is_some()
                }
                SystemEdit::StaffVisible(id, visible) => {
                    staves.entry(id).or_default().visible = visible;
                    visible.is_some()
                }
            };
            // It only counts while a system starts here, so make sure of that.
            if is_set && place > 0 && settings.start == SystemStart::Auto {
                settings.start = SystemStart::System;
            }
            let indents = settings.indent_left.unwrap_or_default()
                + settings.indent_right.unwrap_or_default();
            fits &= settings.indent_left.is_none() && settings.indent_right.is_none()
                || width - indents >= LEAST;
        });
    }
    if fits {
        Ok(())
    } else {
        Err(Refusal::NotPossible)
    }
}

/// Hands what is set at a measure to another one, before the measure goes or is
/// no longer the first. A break that is there already stays.
pub(crate) fn hand_on(change: &mut Change<'_>, piece: usize, from: usize, to: MeasureId) {
    let piece = &change.document().pieces[piece];
    let (id, from) = (piece.id, piece.measures[from].id);
    for index in 0..change.document().layouts.len() {
        let own = change.document().layouts[index].pieces.get(&id);
        let is_set = own.is_some_and(|own| own.systems.contains_key(&from));
        if !is_set {
            continue;
        }
        let Some(own) = change.layout(index).pieces.get_mut(&id) else {
            continue;
        };
        let Some(old) = own.systems.remove(&from) else {
            continue;
        };
        match own.systems.entry(to) {
            std::collections::btree_map::Entry::Vacant(free) => {
                free.insert(old);
            }
            std::collections::btree_map::Entry::Occupied(taken) => {
                let settings = taken.into_mut();
                if old.start == SystemStart::Page {
                    settings.start = SystemStart::Page;
                }
                settings.blank_pages = settings.blank_pages.max(old.blank_pages);
            }
        }
    }
}
