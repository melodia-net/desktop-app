//! The Text tool: writes, changes and moves the texts on the pages, such as the
//! title, with the Text menu.

use std::collections::BTreeSet;

use egui::{
    Align, Color32, Context, Event, EventFilter, Id, Key, Margin, Pos2, Rect, TextBuffer, TextEdit,
    Ui, UiBuilder,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
    vec2,
};
use melodia_edit::{Command, LayoutEdit};
use melodia_engrave::{Instruction, Page, Point, Shape, TextPlace, text_place};
use melodia_model::{
    Element, Insert, Layout, LayoutId, Length, LineSide, MarkId, Offset, PageHand, PageSide,
    PageText, PageTextKind, PieceInfo, Text, TextContent, TextLook, TextStyle,
};

use crate::{
    App,
    action::{self, Action},
    canvas::{Gesture, Spot, Touch},
    cursor::Line,
    ink::{self, Ink},
    page,
    rich::{INSERTS, Rich, letter_of},
    tool::Tool,
};

impl TextAction {
    /// The key of its name in the translation files.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::New => "text-new",
            Self::Edit => "text-edit",
            Self::Next => "text-next",
            Self::Delete => "text-delete",
            Self::Plain => "text-plain",
            Self::Bold => "text-bold",
            Self::Italic => "text-italic",
            Self::Underline => "text-underline",
            Self::Size(_) => "text-points",
            Self::Larger => "text-larger",
            Self::Smaller => "text-smaller",
            Self::Superscript => "text-superscript",
            Self::Subscript => "text-subscript",
            Self::Raise => "text-raise",
            Self::Lower => "text-lower",
            Self::OnLine => "text-on-line",
            Self::Tracking(_) => "text-tracking-by",
            Self::Justify(LineSide::Left) => "text-justify-left",
            Self::Justify(LineSide::Centre) => "text-justify-centre",
            Self::Justify(LineSide::Right) => "text-justify-right",
            Self::Align(PageSide::Left) => "text-align-left",
            Self::Align(PageSide::Centre) => "text-align-centre",
            Self::Align(PageSide::Right) => "text-align-right",
            Self::Align(PageSide::Inside) => "text-align-inside",
            Self::Align(PageSide::Outside) => "text-align-outside",
            Self::Spacing(_) => "text-spacing-by",
            Self::OnThisPage => "text-this-page",
            Self::OnAllPages => "text-all-pages",
            Self::OnLaterPages => "text-later-pages",
            Self::OnHand(None) => "text-both-hands",
            Self::OnHand(Some(PageHand::Left)) => "text-left-hand",
            Self::OnHand(Some(PageHand::Right)) => "text-right-hand",
            Self::Insert(index) => match INSERTS[index] {
                Insert::Title => "info-title",
                Insert::Subtitle => "info-subtitle",
                Insert::Composer => "info-composer",
                Insert::Arranger => "info-arranger",
                Insert::Lyricist => "info-lyricist",
                Insert::Copyright => "info-copyright",
                Insert::PageNumber => "text-page-number",
                Insert::PageCount => "text-page-count",
                Insert::LayoutName => "text-part-name",
                Insert::FileName => "text-file-name",
                Insert::Date => "text-date",
                Insert::Time => "text-time",
            },
            Self::Symbol(index) => SYMBOLS[index].1,
        }
    }

    /// The number in its name.
    pub(crate) fn number(self) -> Option<i32> {
        match self {
            Self::Size(number) => Some(number.into()),
            Self::Tracking(number) => Some(number.into()),
            Self::Spacing(number) => Some(number.into()),
            _ => None,
        }
    }
}

/// What the Text menu can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextAction {
    New,
    Edit,
    /// Chooses the next text on the page.
    Next,
    Delete,
    Plain,
    Bold,
    Italic,
    Underline,
    /// In points.
    Size(u8),
    Larger,
    Smaller,
    Superscript,
    Subscript,
    Raise,
    Lower,
    OnLine,
    /// In thousandths of the size.
    Tracking(i16),
    /// The place of the lines beside each other.
    Justify(LineSide),
    /// The place of the text across the page.
    Align(PageSide),
    /// In percent.
    Spacing(u16),
    OnThisPage,
    OnAllPages,
    OnLaterPages,
    OnHand(Option<PageHand>),
    /// One of [`INSERTS`].
    Insert(usize),
    /// One of [`SYMBOLS`].
    Symbol(usize),
}

/// The symbols in the menu, with the keys of their names.
pub(crate) const SYMBOLS: [(char, &str); 12] = [
    ('\u{E262}', "text-symbol-sharp"),
    ('\u{E260}', "text-symbol-flat"),
    ('\u{E261}', "text-symbol-natural"),
    ('\u{ECA2}', "text-symbol-whole"),
    ('\u{ECA3}', "text-symbol-half"),
    ('\u{ECA5}', "text-symbol-quarter"),
    ('\u{ECA7}', "text-symbol-eighth"),
    ('\u{ECB7}', "text-symbol-dot"),
    ('\u{E047}', "text-symbol-segno"),
    ('\u{E048}', "text-symbol-coda"),
    ('\u{E4C0}', "text-symbol-fermata"),
    ('\u{E4CE}', "text-symbol-breath"),
];

/// Where the page number is in [`INSERTS`].
pub(crate) const PAGE_NUMBER: usize = 6;

const SIZES: [u8; 13] = [8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 36, 48];
const TRACKINGS: [i16; 6] = [-50, 0, 25, 50, 100, 200];
const SPACINGS: [u16; 6] = [80, 90, 100, 120, 150, 200];

/// The colour of the frames and of the text that is being written.
const COLOR: Color32 = Color32::from_rgb(150, 70, 0);

/// The texts that the tool works on.
#[derive(Default)]
pub(crate) struct TextTool {
    chosen: BTreeSet<MarkId>,
    writing: Option<Writing>,
    drag: Option<(Spot, Point)>,
}

/// A text that is open for writing.
struct Writing {
    layout: LayoutId,
    /// The page that shows it, counted from 0.
    page: usize,
    text: PageText,
    rich: Rich,
    /// The text is only this value, and writing changes the value itself.
    value: Option<Insert>,
    is_new: bool,
    /// How it was when it was opened.
    before: (PageText, Rich),
    wants_focus: bool,
    /// The letters that are selected, or the place of the caret.
    range: std::ops::Range<usize>,
}

fn field_id() -> Id {
    Id::unique("text on the page")
}

fn points(size: u8) -> Length {
    Length::from_evpu(i32::from(size) * 4)
}

/// The letters of a title and the like, in the details of a piece.
fn detail(info: &mut PieceInfo, insert: Insert) -> Option<&mut String> {
    Some(match insert {
        Insert::Title => &mut info.title,
        Insert::Subtitle => &mut info.subtitle,
        Insert::Composer => &mut info.composer,
        Insert::Arranger => &mut info.arranger,
        Insert::Lyricist => &mut info.lyricist,
        Insert::Copyright => &mut info.copyright,
        Insert::PageNumber
        | Insert::PageCount
        | Insert::LayoutName
        | Insert::FileName
        | Insert::Date
        | Insert::Time => return None,
    })
}

/// The texts of a layout that show on a page, with the corners of their boxes.
fn boxes(layout: &Layout, page: &Page) -> Vec<(MarkId, (Point, Point))> {
    let mut all: Vec<(MarkId, (Point, Point))> = Vec::new();
    let own: BTreeSet<MarkId> = layout.texts.iter().map(|text| text.id).collect();
    for instruction in &page.instructions {
        let Some(Element::Mark(id)) = instruction.element.filter(|element| {
            let Element::Mark(id) = element else {
                return false;
            };
            own.contains(id)
        }) else {
            continue;
        };
        let Some((from, to)) = ink::bounds(&instruction.shape) else {
            continue;
        };
        match all.iter_mut().find(|(other, _)| *other == id) {
            Some((_, (start, end))) => {
                (start.x, start.y) = (start.x.min(from.x), start.y.min(from.y));
                (end.x, end.y) = (end.x.max(to.x), end.y.max(to.y));
            }
            None => all.push((id, (from, to))),
        }
    }
    let room = Length::from_evpu(8);
    for (_, (from, to)) in &mut all {
        (from.x, from.y) = (from.x - room, from.y - room);
        (to.x, to.y) = (to.x + room, to.y + room);
    }
    all
}

/// Draws a frame around each text, as something to take hold of.
pub(crate) fn frames(tool: &TextTool, layout: Option<&Layout>, pages: &[Page]) -> Vec<Ink> {
    let Some(layout) = layout else {
        return Vec::new();
    };
    let moved = tool
        .drag
        .map_or((Length::ZERO, Length::ZERO), |(from, to)| {
            (to.x - from.at.x, to.y - from.at.y)
        });
    let mut all = Vec::new();
    for (index, page) in pages.iter().enumerate() {
        let mut instructions = Vec::new();
        let mut areas = Vec::new();
        for (id, (mut from, mut to)) in boxes(layout, page) {
            let is_chosen = tool.chosen.contains(&id);
            if is_chosen {
                (from.x, from.y) = (from.x + moved.0, from.y + moved.1);
                (to.x, to.y) = (to.x + moved.0, to.y + moved.1);
            }
            let thickness = Length::from_evpu(if is_chosen { 4 } else { 1 });
            let corners = [
                from,
                Point { x: to.x, y: from.y },
                to,
                Point { x: from.x, y: to.y },
            ];
            for side in 0..4 {
                instructions.push(Instruction {
                    element: None,
                    shape: Shape::Line {
                        from: corners[side],
                        to: corners[(side + 1) % 4],
                        thickness,
                    },
                });
            }
            // A small square to take hold of, as in Finale.
            let half = Length::from_evpu(6);
            let corner = |sign: i32| Point {
                x: from.x + half * sign,
                y: from.y + half * sign,
            };
            areas.push((corner(-1), corner(1)));
        }
        if !instructions.is_empty() {
            all.push(Ink {
                page: index,
                color: COLOR,
                areas,
                instructions,
            });
        }
    }
    all
}

impl TextTool {
    pub(crate) fn forget(&mut self) {
        *self = Self::default();
    }
}

impl App {
    /// Whether clicks choose texts on the pages.
    pub(crate) fn is_text_tool(&self) -> bool {
        self.tool == Tool::Text && self.proof.is_none()
    }

    /// The texts of the open score or part that are chosen.
    fn chosen_texts(&self) -> Vec<PageText> {
        let texts = self.open_layout().into_iter().flat_map(|own| &own.texts);
        let chosen = texts.filter(|text| self.page_text.chosen.contains(&text.id));
        chosen.cloned().collect()
    }

    fn text_at(&self, spot: Spot) -> Option<MarkId> {
        if self.in_scroll_view() {
            return None;
        }
        let page = self.pages.all().get(spot.page)?;
        let boxes = boxes(self.open_layout()?, page);
        let has = |(from, to): (Point, Point)| {
            (from.x..=to.x).contains(&spot.at.x) && (from.y..=to.y).contains(&spot.at.y)
        };
        // The last one is in front.
        let mut hits = boxes.into_iter().rev().filter(|(_, own)| has(*own));
        hits.next().map(|(id, _)| id)
    }

    pub(crate) fn touch_text(&mut self, touch: Touch) {
        if matches!(touch.gesture, Gesture::Click | Gesture::DoubleClick) {
            self.finish_page_text();
        }
        let hit = touch.spot.and_then(|spot| self.text_at(spot));
        match touch.gesture {
            Gesture::Click => {
                let chosen = &mut self.page_text.chosen;
                if !touch.modifiers.shift {
                    chosen.clear();
                }
                if let Some(id) = hit
                    && !chosen.remove(&id)
                {
                    chosen.insert(id);
                }
            }
            Gesture::DoubleClick => match (hit, touch.spot) {
                (Some(id), Some(spot)) => self.open_text(id, spot.page),
                (None, Some(spot)) if !self.in_scroll_view() => self.new_text(spot),
                _ => {}
            },
            Gesture::Start => {
                self.page_text.drag = None;
                if let Some((id, spot)) = hit.zip(touch.spot) {
                    if !self.page_text.chosen.contains(&id) {
                        self.page_text.chosen = BTreeSet::from([id]);
                    }
                    self.page_text.drag = Some((spot, spot.at));
                }
            }
            Gesture::Move | Gesture::End => {
                if let (Some((from, to)), Some(spot)) = (&mut self.page_text.drag, touch.spot)
                    && from.page == spot.page
                {
                    *to = spot.at;
                }
                if touch.gesture == Gesture::End
                    && let Some((from, to)) = self.page_text.drag.take()
                {
                    self.move_texts(to.x - from.at.x, to.y - from.at.y);
                }
            }
        }
    }

    fn move_texts(&mut self, x: Length, y: Length) {
        self.change_texts(|text| {
            text.offset = Offset {
                x: text.offset.x + x,
                y: text.offset.y + y,
            };
        });
    }

    /// Changes the text that is open, or all that are chosen.
    fn change_texts(&mut self, change: impl Fn(&mut PageText)) {
        if let Some(writing) = &mut self.page_text.writing {
            change(&mut writing.text);
            writing.wants_focus = true;
            return;
        }
        let commands = self.chosen_texts().into_iter().map(|mut text| {
            change(&mut text);
            LayoutEdit::Text(text)
        });
        self.edit_texts(commands.collect());
    }

    fn edit_texts(&mut self, edits: Vec<LayoutEdit>) {
        let layout = self.layout;
        let edits = edits.into_iter();
        self.run_texts(
            &edits
                .map(|edit| Command::EditLayout { layout, edit })
                .collect::<Vec<_>>(),
        );
    }

    fn run_texts(&mut self, commands: &[Command]) {
        if commands.is_empty() {
            return;
        }
        let result = self.editor.run_all(commands);
        self.refusal = result.as_ref().err().copied();
        if let Ok(done) = result {
            self.score_changed(done.changed);
        }
    }

    fn open_text(&mut self, id: MarkId, page: usize) {
        self.finish_page_text();
        let Some(layout) = self.open_layout() else {
            return;
        };
        let Some(text) = layout.texts.iter().find(|text| text.id == id).cloned() else {
            return;
        };
        let mut rich = Rich::from(&text.text);
        let mut value = None;
        if let [run] = text.text.runs.as_slice()
            && let TextContent::Insert(insert) = run.content
        {
            let pieces = &self.editor.document().pieces;
            let mut info = pieces.first().map(|piece| piece.info.clone());
            let own = info.as_mut().and_then(|info| detail(info, insert));
            let own = own
                .map(|own| own.clone())
                .or_else(|| (insert == Insert::LayoutName).then(|| layout.name.to_plain()));
            if let Some(own) = own {
                value = Some(insert);
                rich = Rich::plain(&own, &run.style);
            }
        }
        self.write_in(page, text, rich, value, false);
    }

    fn write_in(
        &mut self,
        page: usize,
        text: PageText,
        rich: Rich,
        value: Option<Insert>,
        is_new: bool,
    ) {
        self.page_text.chosen = BTreeSet::from([text.id]);
        self.refusal = None;
        self.reveals = true;
        self.page_text.writing = Some(Writing {
            layout: self.layout,
            page,
            before: (text.clone(), rich.clone()),
            range: 0..rich.text.chars().count(),
            text,
            rich,
            value,
            is_new,
            wants_focus: true,
        });
    }

    fn new_text(&mut self, spot: Spot) {
        self.finish_page_text();
        let document = self.editor.document();
        let Some(layout) = self.open_layout() else {
            return;
        };
        let number = u32::try_from(spot.page + 1).unwrap_or(1);
        // Only until it is written. The score gives it an identity of its own.
        let id = document.ids.clone().next();
        let mut text = PageText {
            id,
            text: Text::default(),
            kind: PageTextKind::Other,
            first_page: number,
            last_page: Some(number),
            only_on: None,
            side: PageSide::Left,
            lines: None,
            line_spacing: None,
            bottom: false,
            from_edge: false,
            offset: Offset::default(),
        };
        let place = text_place(document, layout, &text, spot.page);
        text.offset = Offset {
            x: spot.at.x - place.at.x,
            y: spot.at.y - place.at.y - place.look.size / 2,
        };
        self.write_in(spot.page, text, Rich::default(), None, true);
    }

    /// Where someone writes, to keep it in the window.
    pub(crate) fn written_place(&self) -> Option<Line> {
        let writing = self.page_text.writing.as_ref()?;
        let document = self.editor.document();
        let layout = document.layout(writing.layout)?;
        let place = text_place(document, layout, &writing.text, writing.page);
        let (y, size) = (place.at.y.to_inches(), place.look.size.to_inches());
        Some(Line {
            page: writing.page,
            x: place.at.x.to_inches(),
            top: y - size,
            bottom: y + size * 2.0,
        })
    }

    /// Writes the open text into the score, and closes it.
    pub(crate) fn finish_page_text(&mut self) {
        let Some(writing) = self.page_text.writing.take() else {
            return;
        };
        let Writing {
            layout,
            mut text,
            rich,
            value,
            is_new,
            before,
            ..
        } = writing;
        let has_new_letters = rich.text != before.1.text;
        if !has_new_letters && text == before.0 && rich == before.1 {
            return;
        }
        let mut commands = Vec::new();
        if let Some(insert) = value {
            let content = TextContent::Insert(insert);
            let style = rich.style_at(0);
            text.text.runs = vec![melodia_model::TextRun { content, style }];
            if has_new_letters && insert == Insert::LayoutName {
                let edit = LayoutEdit::Name(rich.text.as_str().into());
                commands.push(Command::EditLayout { layout, edit });
            } else if has_new_letters && let Some(piece) = self.editor.document().pieces.first() {
                let mut info = piece.info.clone();
                if let Some(own) = detail(&mut info, insert) {
                    own.clone_from(&rich.text);
                }
                commands.push(Command::Info(piece.id, info));
            }
        } else {
            text.text = rich.to_text();
        }
        let is_empty = value.is_none() && rich.text.trim().is_empty();
        let edit = match (is_new, is_empty) {
            (true, true) => return,
            (true, false) => Some(LayoutEdit::AddText(text)),
            (false, true) => Some(LayoutEdit::DeleteTexts(vec![text.id])),
            (false, false) => (text != before.0).then_some(LayoutEdit::Text(text)),
        };
        commands.extend(edit.map(|edit| Command::EditLayout { layout, edit }));
        self.run_texts(&commands);
        if is_new && let Some(new) = self.open_layout().and_then(|own| own.texts.last()) {
            self.page_text.chosen = BTreeSet::from([new.id]);
        }
    }

    /// Takes the keys of the Text tool before the others.
    pub(crate) fn press_text_keys(&mut self, ctx: &Context, has_score: bool) {
        let writes = ctx.memory(|memory| memory.has_focus(field_id()));
        if !self.is_text_tool() || !(has_score || writes) {
            return;
        }
        let actions: Vec<Action> = ctx.input_mut(|input| {
            let keys = action::TEXT_KEYS.iter();
            let pressed = keys.filter(|(keys, _)| input.consume_shortcut(keys));
            pressed.map(|(_, action)| *action).collect()
        });
        for action in actions {
            if self.can_do_text(action) {
                self.run(ctx, action);
            }
        }
        if writes {
            let ends = ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Escape));
            if ends {
                self.stay();
                self.finish_page_text();
                ctx.request_repaint();
            }
            return;
        }
        let mut presses = Vec::new();
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                let Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                else {
                    return true;
                };
                let is_mine = matches!(
                    key,
                    Key::Escape
                        | Key::Enter
                        | Key::Backspace
                        | Key::Delete
                        | Key::ArrowUp
                        | Key::ArrowDown
                        | Key::ArrowLeft
                        | Key::ArrowRight
                ) && !modifiers.command
                    && !modifiers.alt;
                if is_mine {
                    presses.push((*key, modifiers.shift));
                }
                !is_mine
            });
        });
        for (key, shift) in presses {
            self.stay();
            let step = Length::from_evpu(if shift { 24 } else { 4 });
            match key {
                Key::Escape if self.page_text.chosen.is_empty() => {
                    self.pick_tool(Tool::Selection);
                }
                Key::Escape => self.page_text.chosen.clear(),
                Key::Enter => self.run(ctx, Action::Text(TextAction::Edit)),
                Key::ArrowUp => self.move_texts(Length::ZERO, -step),
                Key::ArrowDown => self.move_texts(Length::ZERO, step),
                Key::ArrowLeft => self.move_texts(-step, Length::ZERO),
                Key::ArrowRight => self.move_texts(step, Length::ZERO),
                _ => self.run(ctx, Action::Text(TextAction::Delete)),
            }
        }
    }

    /// Shows the field over the page.
    pub(crate) fn show_page_text(&mut self, ui: &mut Ui) {
        if !self.is_text_tool() {
            return;
        }
        if self.in_scroll_view()
            || self
                .page_text
                .writing
                .as_ref()
                .is_some_and(|writing| writing.layout != self.layout)
        {
            self.finish_page_text();
        }
        let Some(writing) = &self.page_text.writing else {
            return;
        };
        let document = self.editor.document();
        let Some(layout) = document.layout(writing.layout) else {
            return;
        };
        let place = text_place(document, layout, &writing.text, writing.page);
        let old = self.pages.all().get(writing.page).and_then(|page| {
            let boxes = boxes(layout, page).into_iter();
            let mut own = boxes.filter(|(id, _)| *id == writing.text.id);
            own.next().map(|(_, corners)| corners)
        });
        let page = writing.page;
        let canvas = self.canvas();
        let on_screen = |at: Point| canvas.on_screen(page, at.x, at.y);
        let area = canvas.area();
        let scale = page::inches(1.0, canvas.scale());
        // Where the page has scrolled away, the field waits out of sight.
        let at = on_screen(place.at).unwrap_or(area.left_top() - vec2(2000.0, 2000.0));
        let old =
            old.and_then(|(from, to)| Some(Rect::from_two_pos(on_screen(from)?, on_screen(to)?)));
        let ctx = ui.ctx();
        let is_blocked = ctx.memory(|memory| memory.top_modal_layer().is_some())
            || egui::Popup::is_any_open(ctx);
        let label = self.text.get("typing-text");
        if let Some(writing) = &mut self.page_text.writing {
            writing.show(ui, area, (at, old, scale), &place, &label, is_blocked);
        }
    }

    pub(crate) fn can_do_text(&self, action: Action) -> bool {
        let Action::Text(action) = action else {
            return false;
        };
        if self.in_scroll_view() || !self.is_text_tool() {
            return false;
        }
        let writing = self.page_text.writing.as_ref();
        match action {
            TextAction::New => true,
            TextAction::Next => self.open_layout().is_some_and(|own| !own.texts.is_empty()),
            TextAction::Edit => writing.is_none() && self.page_text.chosen.len() == 1,
            // A title is a line of words, without symbols.
            TextAction::Insert(_) | TextAction::Symbol(_) => {
                writing.is_some_and(|writing| writing.value.is_none())
            }
            _ => writing.is_some() || !self.page_text.chosen.is_empty(),
        }
    }

    /// The style, the text and the page that the menu is about.
    fn current_text(&self) -> Option<(TextStyle, PageText)> {
        if let Some(writing) = &self.page_text.writing {
            let range = self.text_range();
            let at = if range.is_empty() {
                range.start
            } else {
                range.start + 1
            };
            return Some((writing.rich.style_at(at), writing.text.clone()));
        }
        let text = self.chosen_texts().into_iter().next()?;
        Some((Rich::from(&text.text).style_at(0), text))
    }

    fn look_of(&self, text: &PageText) -> TextLook {
        let document = self.editor.document();
        self.open_layout().map_or_else(
            || document.styles.texts.page(text.kind).clone(),
            |layout| text_place(document, layout, text, 0).look,
        )
    }

    fn text_range(&self) -> std::ops::Range<usize> {
        self.page_text
            .writing
            .as_ref()
            .map_or(0..0, |writing| writing.range.clone())
    }

    /// Whether a choice in the Text menu is the current one.
    pub(crate) fn is_text_choice(&self, action: TextAction) -> Option<bool> {
        let current = self.current_text();
        let with = |is: &dyn Fn(&TextStyle, &PageText, &TextLook) -> bool| {
            let own = current.as_ref();
            Some(own.is_some_and(|(style, text)| is(style, text, &self.look_of(text))))
        };
        match action {
            TextAction::Bold => with(&|style, _, look| style.bold.unwrap_or(look.bold)),
            TextAction::Italic => with(&|style, _, look| style.italic.unwrap_or(look.italic)),
            TextAction::Underline => with(&|style, _, _| style.underline),
            TextAction::Size(size) => {
                with(&|style, _, look| style.size.unwrap_or(look.size) == points(size))
            }
            TextAction::Tracking(tracking) => with(&|style, _, _| style.tracking == tracking),
            TextAction::Justify(side) => with(&|_, text, _| lines_of(text) == side),
            TextAction::Align(side) => with(&|_, text, _| text.side == side),
            TextAction::Spacing(spacing) => {
                with(&|_, text, _| text.line_spacing.unwrap_or(100) == spacing)
            }
            TextAction::OnHand(hand) => with(&|_, text, _| text.only_on == hand),
            TextAction::OnAllPages => {
                with(&|_, text, _| text.first_page == 1 && text.last_page.is_none())
            }
            TextAction::OnThisPage => with(&|_, text, _| text.last_page == Some(text.first_page)),
            _ => None,
        }
    }

    /// Does what the Text menu asks for.
    pub(crate) fn run_text(&mut self, action: TextAction) {
        match action {
            TextAction::New => {
                let page = self.page_view.current_page();
                let Some(paper) = self.pages.all().get(page) else {
                    return;
                };
                // The middle of what is seen could be anything. The top left of
                // the music has room for words.
                let at = Point {
                    x: paper.width / 8,
                    y: paper.height / 12,
                };
                self.new_text(Spot { page, at });
            }
            TextAction::Edit => {
                let chosen = self.chosen_texts().into_iter().next();
                if let Some(text) = chosen {
                    let now = self.page_view.current_page();
                    let shows = |page: usize| {
                        let pages = self.pages.all().get(page).zip(self.open_layout());
                        let boxes = pages.map(|(page, layout)| boxes(layout, page));
                        boxes.is_some_and(|all| all.iter().any(|(id, _)| *id == text.id))
                    };
                    let first = usize::try_from(text.first_page).map_or(0, |page| page - 1);
                    let page = if shows(now) { now } else { first };
                    self.open_text(text.id, page);
                }
            }
            TextAction::Next => {
                self.finish_page_text();
                let page = self.page_view.current_page();
                let shown = self.pages.all().get(page).zip(self.open_layout());
                let ids = shown.map(|(page, layout)| boxes(layout, page));
                let ids: Vec<MarkId> = ids.into_iter().flatten().map(|(id, _)| id).collect();
                let chosen = |id: &MarkId| self.page_text.chosen.contains(id);
                let next = ids.iter().rposition(chosen).map_or(0, |at| at + 1);
                let next = ids.get(next).or(ids.first()).copied();
                self.page_text.chosen = next.into_iter().collect();
            }
            TextAction::Delete => {
                if self.page_text.writing.take().is_some_and(|own| own.is_new) {
                    return;
                }
                let gone = std::mem::take(&mut self.page_text.chosen);
                self.edit_texts(vec![LayoutEdit::DeleteTexts(gone.into_iter().collect())]);
            }
            TextAction::Justify(side) => self.change_texts(|text| text.lines = Some(side)),
            TextAction::Align(side) => self.change_texts(|text| {
                // Its lines stay as they were.
                text.lines = Some(lines_of(text));
                text.side = side;
                text.offset.x = Length::ZERO;
            }),
            TextAction::Spacing(percent) => self.change_texts(|text| {
                text.line_spacing = (percent != 100).then_some(percent);
            }),
            TextAction::OnAllPages => self.change_texts(|text| {
                (text.first_page, text.last_page) = (1, None);
            }),
            TextAction::OnThisPage | TextAction::OnLaterPages => {
                let writing = self.page_text.writing.as_ref();
                let page = writing.map_or(self.page_view.current_page(), |own| own.page);
                let page = u32::try_from(page + 1).unwrap_or(1);
                let last = (action == TextAction::OnThisPage).then_some(page);
                self.change_texts(|text| (text.first_page, text.last_page) = (page, last));
            }
            TextAction::OnHand(hand) => self.change_texts(|text| text.only_on = hand),
            TextAction::Insert(index) => self.write_letter(letter_of(INSERTS[index])),
            TextAction::Symbol(index) => self.write_letter(SYMBOLS[index].0),
            _ => self.restyle(action),
        }
    }

    fn write_letter(&mut self, letter: char) {
        if let Some(writing) = &mut self.page_text.writing {
            let range = writing.range.clone();
            writing.rich.insert(range.clone(), letter);
            writing.range = range.start + 1..range.start + 1;
            writing.wants_focus = true;
        }
    }

    fn restyle(&mut self, action: TextAction) {
        let Some((first, text)) = self.current_text() else {
            return;
        };
        let look = self.look_of(&text);
        if let Some(writing) = &mut self.page_text.writing {
            let range = if writing.value.is_some() {
                0..writing.rich.text.chars().count()
            } else {
                writing.range.clone()
            };
            let change = |style: &mut TextStyle| change_style(style, action, &first, &look);
            writing.rich.restyle(range, change);
            writing.wants_focus = true;
            return;
        }
        let texts = self.chosen_texts().into_iter().map(|mut text| {
            let look = self.look_of(&text);
            for run in &mut text.text.runs {
                change_style(&mut run.style, action, &first, &look);
            }
            LayoutEdit::Text(text)
        });
        let texts = texts.collect();
        self.edit_texts(texts);
    }

    pub(crate) fn text_menu(&mut self, ui: &mut Ui, chosen: &mut Option<Action>) {
        if !self.is_text_tool() {
            return;
        }
        ui.menu_button(self.text.get("menu-text"), |ui| {
            let all = |actions: &[TextAction]| -> Vec<Action> {
                actions.iter().copied().map(Action::Text).collect()
            };
            let mut items = |ui: &mut Ui, groups: &[&[TextAction]]| {
                let groups: Vec<_> = groups.iter().map(|group| all(group)).collect();
                let groups: Vec<&[Action]> = groups.iter().map(Vec::as_slice).collect();
                self.items(ui, &groups, chosen);
            };
            let texts = [
                TextAction::New,
                TextAction::Edit,
                TextAction::Next,
                TextAction::Delete,
            ];
            items(ui, &[&texts]);
            ui.separator();
            ui.menu_button(self.text.get("text-size"), |ui| {
                items(
                    ui,
                    &[
                        &[TextAction::Larger, TextAction::Smaller],
                        &SIZES.map(TextAction::Size),
                    ],
                );
            });
            ui.menu_button(self.text.get("text-style"), |ui| {
                let styles = [
                    TextAction::Plain,
                    TextAction::Bold,
                    TextAction::Italic,
                    TextAction::Underline,
                ];
                items(ui, &[&styles]);
            });
            ui.menu_button(self.text.get("text-height"), |ui| {
                let scripts = [TextAction::Superscript, TextAction::Subscript];
                let moves = [TextAction::Raise, TextAction::Lower];
                items(ui, &[&scripts, &moves, &[TextAction::OnLine]]);
            });
            ui.menu_button(self.text.get("text-tracking"), |ui| {
                items(ui, &[&TRACKINGS.map(TextAction::Tracking)]);
            });
            ui.separator();
            let can_insert = self.can_do_text(Action::Text(TextAction::Insert(0)));
            ui.add_enabled_ui(can_insert, |ui| {
                ui.menu_button(self.text.get("text-inserts"), |ui| {
                    let inserts: Vec<_> = (0..INSERTS.len()).map(TextAction::Insert).collect();
                    items(ui, &[&inserts]);
                });
                ui.menu_button(self.text.get("text-symbols"), |ui| {
                    let symbols: Vec<_> = (0..SYMBOLS.len()).map(TextAction::Symbol).collect();
                    items(ui, &[&symbols]);
                });
            });
            ui.separator();
            ui.menu_button(self.text.get("text-justify"), |ui| {
                let sides = [LineSide::Left, LineSide::Centre, LineSide::Right];
                items(ui, &[&sides.map(TextAction::Justify)]);
            });
            ui.menu_button(self.text.get("text-align"), |ui| {
                let sides = [PageSide::Left, PageSide::Centre, PageSide::Right];
                let book = [PageSide::Inside, PageSide::Outside];
                let sides = sides.map(TextAction::Align);
                items(ui, &[&sides, &book.map(TextAction::Align)]);
            });
            ui.menu_button(self.text.get("text-spacing"), |ui| {
                items(ui, &[&SPACINGS.map(TextAction::Spacing)]);
            });
            ui.menu_button(self.text.get("text-pages"), |ui| {
                let pages = [
                    TextAction::OnThisPage,
                    TextAction::OnLaterPages,
                    TextAction::OnAllPages,
                ];
                let hands = [None, Some(PageHand::Left), Some(PageHand::Right)];
                items(ui, &[&pages, &hands.map(TextAction::OnHand)]);
            });
        });
    }
}

/// Where the lines of a text are beside each other.
fn lines_of(text: &PageText) -> LineSide {
    text.lines.unwrap_or(match text.side {
        PageSide::Centre => LineSide::Centre,
        PageSide::Right | PageSide::Outside => LineSide::Right,
        PageSide::Left | PageSide::Inside => LineSide::Left,
    })
}

/// Changes one stretch of a text. Whether bold comes or goes depends on the
/// first stretch, so that all of them end up the same.
fn change_style(style: &mut TextStyle, action: TextAction, first: &TextStyle, look: &TextLook) {
    let size = style.size.unwrap_or(look.size);
    let least = points(4);
    match action {
        TextAction::Plain => {
            (style.bold, style.italic, style.underline) = (Some(false), Some(false), false);
        }
        TextAction::Bold => style.bold = Some(!first.bold.unwrap_or(look.bold)),
        TextAction::Italic => style.italic = Some(!first.italic.unwrap_or(look.italic)),
        TextAction::Underline => style.underline = !first.underline,
        TextAction::Size(size) => style.size = Some(points(size)),
        TextAction::Larger => style.size = Some(size + points(1)),
        TextAction::Smaller => style.size = Some((size - points(1)).max(least)),
        TextAction::Superscript | TextAction::Subscript => {
            let full = full_size(style, size);
            let small = full.scale(3, 5).max(least);
            style.raise = if action == TextAction::Superscript {
                small * 3 / 5
            } else {
                -(small / 4)
            };
            style.size = Some(small);
        }
        TextAction::Raise => style.raise += points(1),
        TextAction::Lower => style.raise -= points(1),
        TextAction::OnLine => {
            let full = full_size(style, size);
            style.size = (full != look.size).then_some(full);
            style.raise = Length::ZERO;
        }
        TextAction::Tracking(tracking) => style.tracking = tracking,
        _ => {}
    }
}

/// The size of letters before they were made small and raised or lowered.
fn full_size(style: &TextStyle, size: Length) -> Length {
    let is_script =
        style.raise != Length::ZERO && (style.raise == size * 3 / 5 || style.raise == -(size / 4));
    if is_script { size.scale(5, 3) } else { size }
}

impl Writing {
    fn show(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        (at, old, scale): (Pos2, Option<Rect>, f32),
        place: &TextPlace,
        label: &str,
        is_blocked: bool,
    ) {
        let spacing = self.text.line_spacing.unwrap_or(100);
        let align = match lines_of(&self.text) {
            LineSide::Left => Align::LEFT,
            LineSide::Centre => Align::Center,
            LineSide::Right => Align::RIGHT,
        };
        let look = &place.look;
        let lay_out = |rich: &Rich| {
            let mut job = rich.layout(look, scale, COLOR, spacing);
            job.halign = align;
            job
        };
        let measured = ui.fonts_mut(|fonts| fonts.layout_job(lay_out(&self.rich)));
        #[expect(clippy::cast_possible_truncation, reason = "the screen draws in f32")]
        let size = look.size.to_inches() as f32 * scale;
        let width = measured.rect.width().max(size * 0.5) + 2.0;
        let height = measured.rect.height().max(size);
        let left = match place.side {
            LineSide::Left => at.x,
            LineSide::Centre => at.x - width / 2.0,
            LineSide::Right => at.x - width,
        };
        let top = if self.text.bottom {
            at.y - height
        } else {
            at.y
        };
        let rect = Rect::from_min_size(Pos2::new(left, top), vec2(width, height));

        let mut over = ui.new_child(UiBuilder::new().max_rect(rect));
        over.set_clip_rect(area.intersect(ui.clip_rect()));
        // The paper hides what the page says here.
        let paper = old.map_or(rect, |old| old.union(rect)).expand(3.0);
        over.painter()
            .rect_filled(paper, 2.0, Color32::from_rgb(253, 244, 232));
        // The page is white, whatever the theme of the window.
        over.visuals_mut().selection.bg_fill = Color32::from_rgb(248, 214, 170);
        over.visuals_mut().selection.stroke.color = COLOR;
        over.visuals_mut().text_cursor.stroke.color = COLOR;

        let mut text = self.rich.text.clone();
        let rich = &self.rich;
        let mut layouter = |ui: &Ui, now: &dyn TextBuffer, _: f32| {
            let mut new = rich.clone();
            now.as_str().clone_into(&mut new.text);
            new.follow(&rich.text);
            ui.fonts_mut(|fonts| fonts.layout_job(lay_out(&new)))
        };
        let mut output = TextEdit::multiline(&mut text)
            .id(field_id())
            .desired_rows(1)
            .desired_width(width)
            .align(egui::Align2([align, Align::TOP]))
            .frame(egui::Frame::NONE)
            .margin(Margin::ZERO)
            .event_filter(EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..EventFilter::default()
            })
            .layouter(&mut layouter)
            .show(&mut over);
        if text != self.rich.text {
            let before = std::mem::replace(&mut self.rich.text, text);
            self.rich.follow(&before);
            // The field gets its new width.
            ui.ctx().request_repaint();
        }
        let is_free = ui.memory(|memory| memory.focused().is_none());
        if self.wants_focus || (is_free && !is_blocked) {
            output.response.request_focus();
        }
        if std::mem::take(&mut self.wants_focus) {
            let range =
                CCursorRange::two(CCursor::new(self.range.start), CCursor::new(self.range.end));
            output.state.cursor.set_char_range(Some(range));
            output.state.store(ui.ctx(), field_id());
            ui.ctx().request_repaint();
        } else if let Some(range) =
            TextEditState::load(ui.ctx(), field_id()).and_then(|state| state.cursor.char_range())
        {
            let ends = (range.primary.index.0, range.secondary.index.0);
            let range = ends.0.min(ends.1)..ends.0.max(ends.1);
            if range != self.range {
                let has_typed = output.response.changed();
                if !has_typed {
                    self.rich.forget_next();
                }
                self.range = range;
            }
        }
        let said = label.to_owned();
        ui.ctx()
            .accesskit_node_builder(field_id(), |node| node.set_label(said));
    }
}
