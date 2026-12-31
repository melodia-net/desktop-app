use std::collections::BTreeMap;

use melodia_model::{
    Insert, Layout, Length, LineSide, Margins, MeasureId, PageFormat, PageHand, PageSide, PageText,
    PageTextKind, Piece, PieceLayout, StaffId, SystemSettings, SystemStaff, SystemStart,
    TextContent,
};

use super::{Importer, evpu, offset, small, units};
use crate::exchange::{self, Page, Part};

impl Importer<'_> {
    /// The score and the linked parts.
    pub(super) fn layouts(&mut self, piece: &mut Piece, score: Layout) -> Vec<Layout> {
        let mut parts: Vec<&Part> = self.score.parts.iter().collect();
        // The score is number 0 and comes first.
        parts.sort_by_key(|part| part.id != 0);
        if parts.first().is_none_or(|part| part.id != 0) {
            return vec![score];
        }
        let mut layouts = Vec::new();
        for part in parts {
            let mut layout = if part.id == 0 {
                score.clone()
            } else {
                let mut layout = Layout::new(self.ids.next(), part.name.as_str());
                // As Finale does in the parts that it makes.
                layout.join_rests = Some(2);
                layout
            };
            self.layout(part, piece, &mut layout);
            let hidden = if part.id == 0 {
                &self.only_in_parts
            } else {
                &self.only_in_score
            };
            layout.hidden_marks = hidden.iter().copied().collect();
            let own = self.hidden_in.remove(&part.id);
            layout.hidden_marks.extend(own.unwrap_or_default());
            layout.adjustments = self.in_parts.remove(&part.id).unwrap_or_default();
            layouts.push(layout);
        }
        layouts[0].adjustments = std::mem::take(&mut self.adjustments);
        let score = self.score.parts.iter().find(|part| part.id == 0);
        let percent = score
            .and_then(|score| score.texts.first())
            .map_or(100, percent);
        name_the_piece(piece, &mut layouts[0], percent);
        layouts
    }

    fn layout(&mut self, part: &Part, piece: &Piece, layout: &mut Layout) {
        layout.concert_pitch = !self.score.options.written_pitch;
        let staves: Vec<StaffId> = part
            .staves
            .iter()
            .filter_map(|&staff| self.staff(staff))
            .collect();
        let mut in_piece = PieceLayout::default();
        if !staves.is_empty() && staves.len() != piece.staves.len() {
            in_piece.staves = Some(staves.clone());
        }
        let size = part.systems.first().map_or(100, |system| system.percent);
        let size = size.clamp(1, 1000);
        self.page_format(part, size, layout);
        if part.layout_known {
            in_piece.systems = self.systems(part, &staves, size);
            if !in_piece.systems.is_empty() {
                layout.blank_pages_after = blank_pages(part.pages.iter().rev());
            }
            in_piece.measure_widths = self.widths(part);
        }
        layout.pieces.insert(piece.id, in_piece);
        self.page_texts(part, layout);
    }

    fn widths(&self, part: &Part) -> BTreeMap<MeasureId, Length> {
        let score = self.score.measures.iter();
        let own = part.widths.iter().map(|&[measure, width]| (measure, width));
        score
            .map(|measure| (measure.id, measure.width))
            .chain(own)
            .filter(|&(_, width)| width > 0)
            .filter_map(|(measure, width)| {
                let &index = self.places.get(&measure)?;
                Some((self.measures[index].id, evpu(width)))
            })
            .collect()
    }

    fn page_format(&self, part: &Part, size: i64, layout: &mut Layout) {
        let Some(first) = part.pages.first() else {
            return;
        };
        let facing = self.score.options.facing_pages;
        // The first page is a right page. The second shows what left pages have,
        // and the third what right pages have without a title.
        let later = part.pages.get(if facing { 2 } else { 1 });
        let right = margins(later.unwrap_or(first));
        let left = part.pages.get(1).filter(|_| facing).map(margins);
        let first_top = units(first.top);
        layout.page = PageFormat {
            width: units(first.width),
            height: units(first.height),
            margins: right,
            left_pages: left.filter(|left| *left != right),
            first_page_top: (first_top != right.top).then_some(first_top),
            size: small(size),
            first_indent: Length::ZERO,
        };
    }

    fn systems(
        &self,
        part: &Part,
        staves: &[StaffId],
        page_size: i64,
    ) -> BTreeMap<MeasureId, SystemSettings> {
        let mut result = BTreeMap::new();
        let starts_page = |system: i64| {
            let mut pages = part.pages.iter();
            pages.any(|page| page.first_system == Some(system))
        };
        let blank_before = |system: i64| {
            let own = part
                .pages
                .iter()
                .position(|page| page.first_system == Some(system));
            blank_pages(part.pages[..own.unwrap_or(0)].iter().rev())
        };
        let mut above = None;
        for system in &part.systems {
            let Some(&index) = self.places.get(&system.from_measure) else {
                continue;
            };
            let new_page = starts_page(system.id);
            // The space below one system and that above the next lie together.
            let before = above.filter(|_| !new_page).unwrap_or(0);
            above = Some(system.below);
            let top = system.staves.first().map_or(0, |&[_, top, _]| top);
            let mut settings = SystemSettings {
                start: if new_page {
                    SystemStart::Page
                } else {
                    SystemStart::System
                },
                blank_pages: if new_page { blank_before(system.id) } else { 0 },
                locked: true,
                indent_left: (system.left != 0).then(|| units(system.left)),
                indent_right: (system.right != 0).then(|| units(system.right)),
                distance: Some(units(before.saturating_add(system.above))),
                size: (system.percent != page_size).then(|| {
                    small((system.percent.clamp(1, 1000) * 100 + page_size / 2) / page_size)
                }),
                staves: BTreeMap::new(),
            };
            for &[staff, distance, _] in &system.staves {
                if let Some(staff) = self.staff(staff) {
                    let distance = (distance != top).then(|| units(distance.saturating_sub(top)));
                    let visible = None;
                    settings.staves.insert(
                        staff,
                        SystemStaff {
                            distance,
                            visible,
                            ..SystemStaff::default()
                        },
                    );
                }
            }
            // Finale leaves out empty staves where that was asked for.
            for &staff in staves {
                settings.staves.entry(staff).or_insert(SystemStaff {
                    visible: Some(false),
                    ..SystemStaff::default()
                });
            }
            settings
                .staves
                .retain(|_, staff| *staff != SystemStaff::default());
            result.insert(self.measures[index].id, settings);
        }
        result
    }

    fn page_texts(&mut self, part: &Part, layout: &mut Layout) {
        let space = layout.page.height - layout.page.margins.top - layout.page.margins.bottom;
        for source in &part.texts {
            if source.hidden {
                continue;
            }
            let percent = percent(source);
            let text = self.text_at(&source.text, (percent, 100), (100, 100));
            if text.runs.is_empty() {
                continue;
            }
            let mirrored = source.right_page_horizontal.as_deref();
            let side = match (source.horizontal.as_str(), mirrored) {
                ("left", Some("right")) => PageSide::Outside,
                ("right", Some("left")) => PageSide::Inside,
                ("center", _) => PageSide::Centre,
                ("right", _) => PageSide::Right,
                _ => PageSide::Left,
            };
            let mut moved = offset(source.offset);
            moved.x = moved.x.scale(percent, 100);
            moved.y = moved.y.scale(percent, 100);
            if source.vertical == "center" {
                moved.y += space / 2;
            }
            let lines = match source.justify.as_str() {
                "right" => Some(LineSide::Right),
                "center" => Some(LineSide::Centre),
                _ => Some(LineSide::Left),
            };
            let is_usual = matches!(
                (side, lines),
                (PageSide::Left, Some(LineSide::Left))
                    | (PageSide::Centre, Some(LineSide::Centre))
                    | (PageSide::Right, Some(LineSide::Right))
            );
            let mut runs = text.runs.iter();
            // On one line it makes no difference.
            let has_lines = runs.any(|run| match &run.content {
                TextContent::Plain(text) => text.trim_end().contains('\n'),
                _ => false,
            });
            let first_page = small::<u32>(source.from_page).max(1);
            layout.texts.push(PageText {
                id: self.ids.next(),
                kind: kind(&text),
                text,
                first_page,
                last_page: source
                    .to_page
                    .map(|page| small::<u32>(page).max(first_page)),
                only_on: match source.pages.as_deref() {
                    Some("even") => Some(PageHand::Left),
                    Some("odd") => Some(PageHand::Right),
                    _ => None,
                },
                side,
                lines: lines.filter(|_| has_lines && !is_usual),
                line_spacing: Some(small(source.line_spacing.clamp(0, 1000)))
                    .filter(|percent| has_lines && !matches!(percent, 0 | 100)),
                bottom: source.vertical == "bottom",
                from_edge: source.from_page_edge_x || source.from_page_edge_y,
                offset: moved,
            });
        }
    }
}

/// How many pages without music come first.
fn blank_pages<'a>(pages: impl Iterator<Item = &'a Page>) -> u16 {
    let blank = pages.take_while(|page| page.first_system.is_none());
    small(i64::try_from(blank.count()).unwrap_or_default())
}

fn margins(page: &Page) -> Margins {
    Margins {
        top: units(page.top),
        bottom: units(page.bottom),
        left: units(page.left),
        right: units(page.right),
    }
}

/// The size that the page gives its texts.
fn percent(text: &exchange::PageText) -> i32 {
    small(text.percent.unwrap_or(100).clamp(1, 1000))
}

fn kind(text: &melodia_model::Text) -> PageTextKind {
    let mut inserts = text.runs.iter().filter_map(|run| match run.content {
        TextContent::Insert(insert) => Some(insert),
        _ => None,
    });
    match inserts.next() {
        Some(Insert::Title) => PageTextKind::Title,
        Some(Insert::Subtitle) => PageTextKind::Subtitle,
        Some(Insert::Composer | Insert::Arranger) => PageTextKind::Composer,
        Some(Insert::Lyricist) => PageTextKind::Lyricist,
        Some(Insert::Copyright) => PageTextKind::Copyright,
        Some(Insert::PageNumber | Insert::PageCount) => PageTextKind::PageNumber,
        Some(Insert::LayoutName) => PageTextKind::RunningHead,
        Some(Insert::FileName | Insert::Date | Insert::Time) => PageTextKind::Other,
        None => PageTextKind::Other,
    }
}

/// Older files only have the title as text on the first page. The largest text
/// in the middle of its top is taken for it. The page draws texts at `percent`.
fn name_the_piece(piece: &mut Piece, score: &mut Layout, percent: i32) {
    let largest = |text: &PageText| {
        let sizes = text.text.runs.iter().filter_map(|run| run.style.size);
        sizes.max().unwrap_or_default()
    };
    let has_title = score
        .texts
        .iter()
        .any(|text| text.kind == PageTextKind::Title);
    if !piece.info.title.is_empty() || has_title {
        return;
    }
    let title = score
        .texts
        .iter_mut()
        .filter(|text| {
            let on_first_page_only = text.first_page == 1 && text.last_page == Some(1);
            let at_top = text.side == PageSide::Centre && !text.bottom;
            // What was made smaller than 14 points is no title.
            let least = evpu(14 * 4).scale(percent, 100);
            on_first_page_only && at_top && largest(text) >= least
        })
        // Of two with one size, the first.
        .rev()
        .max_by_key(|text| largest(text));
    if let Some(title) = title {
        title.kind = PageTextKind::Title;
        piece.info.title = title.text.to_plain().trim().to_owned();
    }
}
