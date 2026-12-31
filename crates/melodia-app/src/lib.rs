//! Melodia's interface, shared by the desktop and web programs: tools,
//! palettes, dialogs, shortcuts and settings.
//!
//! This is the only crate that builds interface elements.

mod action;
mod arrange;
mod backup;
mod canvas;
mod choice;
mod commands;
mod context;
mod cursor;
mod dialog;
mod export;
mod expression;
mod file;
mod format;
mod icon;
mod info;
mod ink;
mod instruments;
mod keys;
mod lyrics;
mod marking;
mod measure;
mod menu;
mod metatool;
mod mixer;
mod on_note;
mod options;
mod page;
mod palette;
mod part;
mod parts;
mod placeholder;
mod placing;
mod player;
mod preferences;
mod print;
mod prompt;
mod recipe;
mod save;
mod score_manager;
mod selecting;
mod shape;
mod sheet;
mod shortcut_editor;
mod shortcuts;
mod signing;
mod speedy;
mod text;
mod theme;
mod tool;
mod typing;
mod wizard;
mod words;
mod writing;

use std::{
    collections::BTreeSet,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::Receiver,
    },
};

use action::Action;
use backup::Safety;
use canvas::{Canvas, Gesture, Move, Pointer};
use context::ContextMenu;
use egui::Ui;
use export::{PictureDialog, Round, WordDialog};
use file::{Delivery, LaidOut, Pages};
use fluent_bundle::FluentArgs;
use format::PageDialog;
use lyrics::LyricsWindow;
use marking::Marking;
use measure::Unit;
use melodia_edit::{
    Changed, Editor, Frame, Refusal, SimpleEntry, SpeedyEntry, SpeedyStroke, look_up,
};
use melodia_engrave::Page;
use melodia_formats::{MelodiaError, MusicXmlError, MusicXmlOptions, read_melodia, read_musicxml};
use melodia_midi::{Chords, KeyEvent, Keyboards};
use melodia_model::{Document, LayoutId, LyricLine};
use options::OptionsDialog;
use palette::Palettes;
use parts::PartsDialog;
use placing::Placing;
use player::Player;
use preferences::{Preferences, PreferencesDialog};
use print::PrintDialog;
use prompt::{Prompt, Question};
use recipe::{Exported, Format};
use score_manager::ScoreManager;
use selecting::Selecting;
use sheet::Arrangement;
use shortcut_editor::ShortcutEditor;
use signing::Signing;
use text::Text;
use tool::{Choice, Look, Shape, Tool};
use typing::Typing;
use wizard::Wizard;
use writing::{Leaving, Next};

pub use backup::{Backup, Backups};
pub use file::{Files, Inbox, Kind, Message, More, Opened, Read, Reader, Write, Written};
pub use keys::{KEYPAD, KEYPAD_CHARACTERS};
pub use print::{PrintJob, Printers};

/// The name of the product, as people see it.
pub const NAME: &str = "Melodia";

/// Hears of each key of a MIDI keyboard at once, on another thread.
pub type KeyListener = Box<dyn Fn(KeyEvent) + Send + Sync>;

/// Finds MIDI keyboards, and connects them to a listener.
pub type FindKeyboards = Box<dyn FnOnce(KeyListener) -> Keyboards>;

/// What the program around the app brings along.
pub struct Setup {
    /// The languages that someone prefers, best first.
    pub languages: Vec<String>,
    /// What [`App::save`] returned in an earlier run.
    pub saved: Option<String>,
    /// How to get at files.
    pub files: Box<dyn Files>,
    /// Where to keep copies of unsaved work, if there is a place for them.
    pub backups: Option<Box<dyn Backups>>,
    /// The computer's printers. Without them there is no Print in the menu.
    pub printers: Option<Box<dyn Printers>>,
    /// Readers for more kinds of files than `MusicXML`.
    pub readers: Vec<Reader>,
    /// The instruments, as a SoundFont. Without them there are no play
    /// controls.
    pub sounds: Option<&'static [u8]>,
    /// Looks for MIDI keyboards, where there can be any.
    pub keyboards: Option<FindKeyboards>,
    /// Opens a made-up 100-page score, with the palettes and the dialog that
    /// still wait for editing. They change no music.
    pub interface_proof: bool,
    /// The number of a test build, to show in the window.
    pub test_build: Option<&'static str>,
}

/// The whole Melodia window.
pub struct App {
    text: Text,
    system_languages: Vec<String>,
    preferences: Preferences,
    files: Box<dyn Files>,
    inbox: Inbox,
    deliveries: Receiver<Delivery>,
    /// The file being read now.
    opening: Option<String>,
    /// The score, with everything that can be undone.
    editor: Editor,
    /// Whether a file is being written, and is to be written again after that.
    saving: bool,
    save_again: bool,
    /// Unsaved work that something else waits for.
    leaving: Option<Leaving>,
    safety: Safety,
    /// Whether someone decided to close the window without saving.
    may_close: bool,
    /// The name of the open file.
    file_name: Option<String>,
    /// Where the open file is, if the program can find it again.
    path: Option<String>,
    pages: Pages,
    /// Whether the pages are those of the score or of a part.
    layout: LayoutId,
    /// What was open before.
    last_layout: Option<LayoutId>,
    parts_dialog: Option<PartsDialog>,
    page_dialog: Option<PageDialog>,
    /// What lengths are shown in.
    unit: Unit,
    /// What was edited since the pages were laid out.
    edited: Option<Changed>,
    page_view: Canvas,
    /// The score as one long system, if it can be shown that way.
    strips: Pages,
    strips_edited: Option<Changed>,
    scroll_view: Canvas,
    /// Whether to scroll to where someone writes.
    reveals: bool,
    /// Plays the score, where there are sounds.
    player: Option<Player>,
    keyboards: Option<Keyboards>,
    chords: Chords,
    /// Keys sound only while the window has the focus. Someone may be playing
    /// for another program.
    is_in_front: Arc<AtomicBool>,
    palettes: Palettes,
    tool: Tool,
    simple: SimpleEntry,
    speedy: SpeedyEntry,
    letters: speedy::Letters,
    selecting: Selecting,
    /// The words that are being typed into the score.
    typing: Option<Typing>,
    /// The verse, chorus or section that is typed.
    lyric_line: LyricLine,
    lyrics: LyricsWindow,
    /// The open dialog for a clef, key or time signature.
    signing: Option<Signing>,
    placing: Placing,
    marking: Marking,
    /// What the Smart Shape tool draws while no key is held.
    shape: Shape,
    /// The tool that the next key in Simple Entry belongs to.
    waits: Option<Tool>,
    /// The letter or digit that is held down in a tool that knows such keys.
    held: Option<char>,
    /// Whether clicks in Simple Entry take notes out.
    erases: bool,
    /// Why the last key or click did nothing.
    refusal: Option<Refusal>,
    preferences_dialog: PreferencesDialog,
    shortcut_editor: ShortcutEditor,
    prompt: Option<Prompt>,
    notice: Option<Notice>,
    about_open: bool,
    info_open: bool,
    test_build: Option<&'static str>,
    context_menu: Option<ContextMenu>,
    wizard: Wizard,
    score_manager: ScoreManager,
    pictures: PictureDialog,
    markdown: PictureDialog,
    word: WordDialog,
    /// What was made from the open score, on this computer.
    exported: Vec<Exported>,
    /// Which of those to make again, while the dialog is open.
    again: Option<Vec<bool>>,
    round: Option<Round>,
    printers: Option<Box<dyn Printers>>,
    print_dialog: PrintDialog,
    news: Option<News>,
    proof: Option<OptionsDialog>,
}

/// What the status bar says about an export or a print.
struct News {
    key: &'static str,
    name: String,
    is_busy: bool,
}

impl News {
    fn busy(key: &'static str, name: &str) -> Self {
        Self {
            key,
            name: name.to_owned(),
            is_busy: true,
        }
    }

    fn done(key: &'static str, name: &str) -> Self {
        Self {
            is_busy: false,
            ..Self::busy(key, name)
        }
    }
}

/// What a dialog says after opening or saving a file.
enum Notice {
    Failed {
        name: String,
        reason: Message,
    },
    NotSaved {
        name: String,
        reason: Message,
    },
    /// Files that could not be made again.
    NotExported(Vec<(String, Message)>),
    NotPrinted {
        name: String,
        reason: Message,
    },
    Warnings(Vec<Message>),
    /// What did not go into an exported file.
    LeftOut(Vec<Message>),
    NoSound(Message),
    /// There are no copies of unsaved work.
    NotKept(Message),
}

impl App {
    /// Creates the app with an empty score.
    #[must_use]
    pub fn new(ctx: &egui::Context, setup: Setup) -> Self {
        ctx.options_mut(|options| {
            // These shortcuts zoom the score. By default egui scales the interface.
            options.zoom_with_keyboard = false;
            // Finale does not close on Ctrl+Q, and AltGr+Q would press it too.
            if !cfg!(target_os = "macos") {
                options.quit_shortcuts.clear();
            }
        });
        theme::apply(ctx);
        let preferences = Preferences::read(setup.saved.as_deref());
        preferences.apply(ctx);

        let mut readers = vec![
            Reader {
                extensions: &[save::OWN],
                read: Box::new(open_melodia),
            },
            Reader {
                extensions: &["musicxml", "mxl", "xml"],
                read: Box::new(open_musicxml),
            },
        ];
        readers.extend(setup.readers);
        let (inbox, deliveries) = Inbox::new(ctx, readers);
        let wizard = Wizard::new(&setup.languages);
        let proof = setup.interface_proof;
        let document = Document::default();
        let mut player = setup.sounds.and_then(Player::new);
        if let Some(player) = &mut player {
            player.metronome = preferences.metronome;
            player.show_new_score(&document);
        }
        let hands = player.as_ref().map(Player::hands);
        let listener_ctx = ctx.clone();
        let is_in_front = Arc::new(AtomicBool::new(true));
        let sounds = is_in_front.clone();
        let listener: KeyListener = Box::new(move |event| {
            if let Some(hands) = &hands {
                match event {
                    KeyEvent::Pressed { key, velocity } => {
                        if sounds.load(Ordering::Relaxed) {
                            hands.press(key, velocity);
                        }
                    }
                    KeyEvent::Released { key } => hands.release(key),
                }
            }
            listener_ctx.request_repaint();
        });
        let keyboards = setup.keyboards.map(|find| find(listener));
        Self {
            text: language(&preferences, &setup.languages),
            system_languages: setup.languages,
            files: setup.files,
            safety: Safety::new(setup.backups, &inbox),
            inbox,
            deliveries,
            opening: None,
            file_name: None,
            path: None,
            pages: if proof {
                Pages::Proof(placeholder::orchestral_score(100))
            } else {
                Pages::new(&document, file::score_of(&document))
            },
            layout: file::score_of(&document),
            last_layout: None,
            parts_dialog: None,
            page_dialog: None,
            unit: Unit::Centimetres,
            edited: None,
            saving: false,
            save_again: false,
            leaving: None,
            may_close: false,
            page_view: Canvas::new(preferences.arrangement),
            strips: if proof {
                Pages::Proof(placeholder::orchestral_strips(150))
            } else {
                Pages::strips(&document, file::score_of(&document))
            },
            strips_edited: None,
            reveals: false,
            scroll_view: Canvas::new(Arrangement::Strips),
            player,
            keyboards,
            chords: Chords::default(),
            is_in_front,
            palettes: Palettes::new(proof, &preferences.palettes),
            preferences,
            tool: Tool::Selection,
            simple: SimpleEntry::default(),
            speedy: SpeedyEntry::default(),
            letters: speedy::Letters::default(),
            selecting: Selecting::default(),
            typing: None,
            lyric_line: LyricLine::Verse(1),
            lyrics: LyricsWindow::default(),
            signing: None,
            placing: Placing::default(),
            marking: Marking::default(),
            shape: Shape::Slur,
            waits: None,
            held: None,
            erases: false,
            refusal: None,
            editor: Editor::new(document),
            preferences_dialog: PreferencesDialog::default(),
            shortcut_editor: ShortcutEditor::default(),
            prompt: None,
            notice: None,
            about_open: false,
            info_open: false,
            test_build: setup.test_build,
            context_menu: None,
            wizard,
            score_manager: ScoreManager::default(),
            pictures: PictureDialog::default(),
            markdown: PictureDialog::for_text(),
            word: WordDialog::default(),
            exported: Vec::new(),
            again: None,
            round: None,
            printers: setup.printers,
            print_dialog: PrintDialog::default(),
            news: None,
            proof: proof.then(OptionsDialog::new),
        }
    }

    /// Everything to remember for the next run.
    #[must_use]
    pub fn save(&self) -> String {
        let mut preferences = self.preferences.clone();
        self.palettes.save(&mut preferences.palettes);
        if let Some(player) = &self.player {
            preferences.metronome = player.metronome;
        }
        preferences.write()
    }

    /// Opens the score at a path, as if it were chosen in the menu.
    pub fn load(&self, path: &str) {
        self.files.load(path, self.inbox.clone());
    }

    /// Does what goes on while the window is hidden too.
    pub fn logic(&mut self, ctx: &egui::Context) {
        let is_in_front = ctx.input(|input| input.viewport().focused);
        self.is_in_front
            .store(is_in_front.unwrap_or(true), Ordering::Relaxed);
        self.write_played(ctx, is_in_front != Some(false));
        if let Some(player) = &mut self.player {
            let document = self.editor.document();
            let place = match self.tool {
                Tool::SimpleEntry => {
                    let caret = self.simple.caret().map(|caret| caret.place);
                    let entry = || Some(look_up(document, self.simple.entry()?)?.0);
                    caret.or_else(entry)
                }
                Tool::SpeedyEntry => self.speedy.frame().map(|frame| frame.place()),
                _ => None,
            };
            let staff = place.map(|place| place.staff);
            player.update_live(ctx, document, staff);
        }
    }

    /// Shows one frame.
    pub fn ui(&mut self, ui: &mut Ui) {
        self.logic(ui.ctx());
        self.receive(ui.ctx());
        self.take_dropped_files(ui.ctx());
        self.watch_closing(ui.ctx());
        self.shortcut_editor.catch(ui.ctx(), &self.text);
        // A dialog keeps the keyboard to itself.
        let has_keys = ui.memory(|memory| memory.top_modal_layer().is_none());
        let score_has_focus = self.canvas().has_focus();
        let has_menu = egui::Popup::is_any_open(ui.ctx());
        let has_score = has_keys && !has_menu && score_has_focus;
        let writes = has_score && self.is_writing();
        if has_score && self.is_speedy() {
            self.press_speedy(ui.ctx());
        }
        if writes && self.waits.is_some() {
            self.press_waiting(ui.ctx());
        }
        for press in keys::pressed(ui.ctx(), writes, &self.preferences.shortcuts) {
            self.stay();
            self.press(press);
        }
        if has_score && self.is_placing() {
            self.press_system(ui.ctx());
        }
        if has_score && self.is_signing() {
            self.press_signature(ui.ctx());
        }
        if has_score && self.is_marking() {
            self.press_marks(ui.ctx());
        }
        if has_score && self.is_selecting() {
            for press in selecting::pressed(ui.ctx(), &self.preferences.shortcuts) {
                self.stay();
                self.press_selected(ui.ctx(), press);
            }
        }
        if has_score && context::pressed(ui.ctx()) {
            self.open_menu_with_keys(ui.ctx());
        }
        if has_keys {
            self.press_lyric_keys(ui.ctx());
            for action in action::pressed(ui.ctx(), score_has_focus, &self.preferences.shortcuts) {
                self.run(ui.ctx(), action);
            }
        }
        egui::Panel::top("menu").show(ui, |ui| self.menu(ui));
        self.play(ui);
        egui::Panel::bottom("status").show(ui, |ui| self.status(ui));
        self.show_palettes(ui);
        self.lay_out();
        self.find_marks();

        let is_writing = self.is_writing();
        let pointer = match self.tool {
            _ if is_writing || self.is_speedy() => Pointer::Write,
            _ if self.is_typing_tool() => Pointer::Type,
            Tool::HandGrabber => Pointer::Pan,
            Tool::Zoom => Pointer::Zoom,
            // Without handles, Tab goes on to the buttons as everywhere.
            _ if self.is_marking() && self.marking.has_handles() => Pointer::Handles,
            _ if self.is_selecting() || self.is_marking() || self.is_placing() => Pointer::Choose,
            _ => Pointer::Look,
        };
        let is_marking = self.is_marking();
        let drags = self.drags();
        let is_placing = self.is_placing();
        // What a part has in another place than the score.
        let moved = if self.is_part() {
            melodia_edit::moved(self.editor.document(), self.layout, None)
        } else {
            BTreeSet::new()
        };
        let (canvas, pages) = if self.in_scroll_view() {
            (&mut self.scroll_view, self.strips.all())
        } else {
            (&mut self.page_view, self.pages.all())
        };
        let player = self.player.as_ref();
        let heard = player.and_then(|player| player.heard(self.editor.document()));
        let (document, simple, erases) = (self.editor.document(), &self.simple, self.erases);
        let draw = |pages: &[Page], hovered| {
            ink::of_simple_entry(document, pages, simple, erases, hovered)
        };
        let frame = self.speedy.frame();
        let draw_frame = |pages: &[Page], _: Option<canvas::Spot>| {
            let ink = frame.map(|frame| ink::of_speedy_entry(document, pages, &frame));
            ink.unwrap_or_default()
        };
        let (editor, selecting) = (&self.editor, &self.selecting);
        let region = selecting.region(editor);
        let choose = |pages: &[Page], hovered: Option<canvas::Spot>| {
            let corner = hovered.and_then(|spot| ink::corner(document, pages, spot));
            let target = selecting.target(editor, corner);
            ink::of_selection(document, pages, region.as_ref(), target.as_ref())
        };
        let (placing, layout) = (&self.placing, self.layout);
        let place = |pages: &[Page], _: Option<canvas::Spot>| {
            placing::draw(document, layout, placing, pages)
        };
        let marking = &self.marking;
        let draw_marks =
            |pages: &[Page], _: Option<canvas::Spot>| marking.ink(document, pages, &drags);
        let draw: Option<&canvas::Draw<'_>> = match pointer {
            Pointer::Write if is_writing => Some(&draw),
            Pointer::Write => Some(&draw_frame),
            Pointer::Choose if is_placing => Some(&place),
            Pointer::Choose | Pointer::Handles if is_marking => Some(&draw_marks),
            Pointer::Choose => Some(&choose),
            // The field for the words is no drawing.
            Pointer::Type => Some(&|_: &[Page], _| Vec::new()),
            _ => None,
        };
        let with_moves = |pages: &[Page], hovered: Option<canvas::Spot>| {
            let mut all = ink::of_elements(pages, &moved);
            all.extend(draw.into_iter().flat_map(|draw| draw(pages, hovered)));
            all
        };
        let draw = if moved.is_empty() {
            draw
        } else {
            Some(&with_moves as &canvas::Draw<'_>)
        };
        if let Some(touch) = canvas.show(ui, &self.text, pages, pointer, heard, draw) {
            self.stay();
            if touch.gesture == Gesture::Menu {
                self.open_menu(ui.ctx(), touch);
            } else if is_writing {
                self.click(touch);
            } else if self.is_assigning() {
                self.assign_words(touch);
            } else if self.is_typing_tool() {
                self.click_to_type(touch);
            } else if self.is_speedy() {
                self.click_speedy(touch);
            } else if is_placing {
                self.touch_system(touch);
            } else if self.is_signing() {
                self.touch_signature(touch);
            } else if self.is_marking() {
                self.touch_marks(touch);
            } else {
                self.touch_selection(touch);
            }
            // The score is laid out again before it is shown.
            ui.ctx().request_repaint();
        }
        self.show_typing(ui);
        self.show_context_menu(ui);
        self.show_lyrics_window(ui.ctx());
        self.dialogs(ui.ctx());
        self.guard(ui.ctx());
    }

    fn show_palettes(&mut self, ui: &mut Ui) {
        // The palettes ask the app what is on while they are being changed.
        let mut palettes = std::mem::take(&mut self.palettes);
        let picked = palettes.show(ui, &self.text, &|choice| match choice {
            Choice::Action(action) if !self.is_possible(action) => Look::Disabled,
            _ if self.has(choice) => Look::On,
            _ => Look::Off,
        });
        self.palettes = palettes;
        if let Some(Choice::Action(action)) = picked {
            self.run(ui.ctx(), action);
        } else if let Some(choice) = picked {
            self.pick(choice);
        }
    }

    /// Keeps the music going, and shows its controls.
    fn play(&mut self, ui: &mut Ui) {
        let Some(player) = &mut self.player else {
            return;
        };
        let panel = egui::Panel::top("play");
        let shown = panel.show(ui, |ui| player.show(ui, &self.text, self.editor.document()));
        if let Some(reason) = player.update(ui.ctx()) {
            self.notice = Some(Notice::NoSound(reason));
        }
        let mixed = player.show_mixer(ui.ctx(), &self.text, self.editor.document());
        if !mixed.is_empty()
            && let Ok(done) = self.editor.run_all(&mixed)
        {
            self.score_changed(done.changed);
        }
        if let Some(action) = shown.inner {
            self.run(ui.ctx(), action);
        }
    }

    fn in_scroll_view(&self) -> bool {
        self.preferences.scroll_view && !self.strips.all().is_empty()
    }

    /// The pages of the view that is open.
    fn shown(&self) -> &[Page] {
        if self.in_scroll_view() {
            self.strips.all()
        } else {
            self.pages.all()
        }
    }

    fn canvas(&mut self) -> &mut Canvas {
        if self.in_scroll_view() {
            &mut self.scroll_view
        } else {
            &mut self.page_view
        }
    }

    fn run(&mut self, ctx: &egui::Context, action: Action) {
        self.finish_chord();
        // News that something is done has been seen by now.
        self.news.take_if(|news| !news.is_busy);
        self.stay();
        self.take_names();
        // Whoever writes does not want to look for the caret after zooming.
        self.reveals |= matches!(
            action,
            Action::ZoomIn
                | Action::ZoomOut
                | Action::Zoom(_)
                | Action::FitWidth
                | Action::SwitchView
        );
        // Words count as written before anything happens to the score.
        if !action.only_looks() {
            self.store_typed();
        }
        match action {
            Action::New => self.leave_for(ctx, Next::New),
            Action::NewEmpty => self.leave_for(ctx, Next::NewEmpty),
            Action::Undo => self.undo(),
            Action::Redo => self.redo(),
            Action::Cut
            | Action::Copy
            | Action::Paste
            | Action::Insert
            | Action::Clear
            | Action::DeleteMeasures
            | Action::SelectAll => self.edit_selected(ctx, action),
            Action::Open => {
                let extensions = self.inbox.extensions();
                let kind = self.text.get("open-scores");
                self.files.choose(&kind, &extensions, self.inbox.clone());
            }
            Action::Save => self.save_score(),
            Action::SaveAs => self.save_score_as(),
            Action::ExportPdf => self.export_whole(Format::Pdf),
            Action::ExportAgain => self.open_again_dialog(),
            Action::ExportMarkdown => self.markdown.is_open = true,
            Action::ExportAllPdfs => self.export_whole(Format::AllPdfs),
            Action::NextPart => self.step_layout(true),
            Action::PreviousPart => self.step_layout(false),
            Action::LastPart => {
                if let Some(last) = self.last_layout() {
                    self.show_layout(last);
                }
            }
            Action::LinkAgain => self.link_again(),
            Action::ManageParts if self.proof.is_none() => self.open_parts_dialog(),
            Action::ManageParts => {}
            Action::ExportWord => self.word.is_open = true,
            Action::ExportPictures => self.pictures.is_open = true,
            Action::ExportMusicXml => self.export_whole(Format::MusicXml),
            Action::Exit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Action::Play => {
                if let Some(player) = &mut self.player {
                    player.play_or_pause(self.editor.document());
                    ctx.request_repaint();
                }
            }
            Action::Rewind => {
                if let Some(player) = &mut self.player {
                    player.rewind(self.editor.document());
                    ctx.request_repaint();
                }
            }
            Action::Preferences => self.preferences_dialog.open(&self.preferences),
            Action::Shortcuts => {
                let now = &self.preferences.shortcuts;
                self.shortcut_editor.open(now, self.tool, &self.text);
            }
            Action::Tool(tool) => self.pick_tool(tool),
            Action::AssignTool(key) => self.assign_tool(key),
            Action::SwitchView => {
                if !self.strips.all().is_empty() {
                    self.preferences.scroll_view = !self.preferences.scroll_view;
                }
            }
            Action::PagesSingle => self.arrange(Arrangement::Single),
            Action::PagesFacing => self.arrange(Arrangement::Facing),
            Action::PagesRows => self.arrange(Arrangement::Rows),
            Action::ZoomIn => self.canvas().zoom_in(),
            Action::ZoomOut => self.canvas().zoom_out(),
            Action::Zoom(index) => {
                let percent = self.preferences.zooms[index];
                self.canvas().zoom_to(from_percent(percent));
            }
            Action::ZoomTo => {
                let now = to_percent(self.canvas().scale());
                self.prompt = Some(Prompt::new(Question::Zoom, now, 1600));
            }
            Action::FitPage => self.canvas().fit_page(),
            Action::FitWidth => self.canvas().fit_width(),
            Action::NextScreen => self.canvas().go(Move::Screens(0.0, 1.0)),
            Action::PreviousScreen => self.canvas().go(Move::Screens(0.0, -1.0)),
            Action::ScreenLeft if self.in_scroll_view() => self.canvas().go(Move::Start),
            Action::ScreenRight if self.in_scroll_view() => self.canvas().go(Move::End),
            Action::ScreenLeft => self.canvas().go(Move::Screens(-1.0, 0.0)),
            Action::ScreenRight => self.canvas().go(Move::Screens(1.0, 0.0)),
            Action::NextPage if self.in_scroll_view() => {
                self.canvas().go(Move::Screens(0.0, 1.0));
            }
            Action::PreviousPage if self.in_scroll_view() => {
                self.canvas().go(Move::Screens(0.0, -1.0));
            }
            Action::NextPage => self.canvas().go(Move::NextRow),
            Action::PreviousPage => self.canvas().go(Move::PreviousRow),
            Action::FirstPage => self.canvas().go(Move::Start),
            Action::LastPage => self.canvas().go(Move::End),
            Action::GoToPage => {
                let count = u32::try_from(self.pages.all().len()).unwrap_or(u32::MAX);
                let now = u32::try_from(self.page_view.current_page() + 1).unwrap_or(1);
                self.prompt = Some(Prompt::new(Question::Page, now, count));
            }
            Action::PageFormat if self.proof.is_none() => self.open_page_dialog(),
            Action::PageFormat => {}
            Action::FitMeasures
            | Action::LockSystems
            | Action::UnlockSystems
            | Action::MeasuresUp
            | Action::MeasuresDown
            | Action::RenewLayout
            | Action::BreakPage
            | Action::BlankPages
            | Action::SpaceSystems => self.arrange_measures(action),
            Action::DocumentOptions => {
                if let Some(options) = &mut self.proof {
                    options.open();
                }
            }
            Action::ScoreManager => self.score_manager.is_open = !self.score_manager.is_open,
            Action::AddMeasure
            | Action::InsertMeasure
            | Action::ChangeClef
            | Action::ChangeKey
            | Action::ChangeTime
            | Action::OctaveUp
            | Action::OctaveDown
            | Action::StepUp
            | Action::StepDown
            | Action::PlayHere
            | Action::EditInstrument => self.act_on_selection(action),
            Action::Mixer => {
                if let Some(player) = &mut self.player {
                    player.mixer.is_open = !player.mixer.is_open;
                }
            }
            Action::FileInfo => self.info_open = true,
            Action::LyricsWindow
            | Action::ClickAssignment
            | Action::LyricsLater
            | Action::LyricsLaterToGap
            | Action::LyricsEarlier
            | Action::LyricsEarlierToGap
            | Action::LyricNumber
            | Action::NumberVerses
            | Action::NumberChoruses
            | Action::NumberSections
            | Action::LyricText(_)
            | Action::LyricNote(_)
            | Action::LyricUsualPlace => self.run_lyrics(action),
            Action::Print => self.open_print_dialog(),
            Action::About => self.about_open = true,
        }
    }

    fn arrange(&mut self, arrangement: Arrangement) {
        self.preferences.arrangement = arrangement;
        self.page_view.arrange(arrangement);
    }

    /// Takes scores that were read or saved since the last frame.
    fn receive(&mut self, ctx: &egui::Context) {
        while let Ok(delivery) = self.deliveries.try_recv() {
            match delivery {
                Delivery::Recovered(found) => self.safety.found(found),
                Delivery::NotKept(reason) => self.copy_failed(reason),
                Delivery::Started { name } => self.opening = Some(name),
                Delivery::Done { name, path, result } => {
                    self.opening = None;
                    match result {
                        Ok(score) => self.leave_for(ctx, Next::Show { name, path, score }),
                        Err(reason) => self.notice = Some(Notice::Failed { name, reason }),
                    }
                }
                Delivery::Shortcuts { name, contents } => self.receive_shortcuts(name, contents),
                Delivery::Exporting { name } => {
                    self.news = Some(News::busy("status-exporting", &name));
                }
                Delivery::Printed { name, result } => {
                    self.news = None;
                    match result {
                        Ok(true) => self.news = Some(News::done("status-printed", &name)),
                        Ok(false) => {}
                        Err(reason) => self.notice = Some(Notice::NotPrinted { name, reason }),
                    }
                }
                Delivery::Exported {
                    name,
                    path,
                    score,
                    recipe,
                    result,
                } => self.exported(name, path, (score, recipe), result),
                Delivery::Saved {
                    state,
                    score,
                    name,
                    path,
                    result,
                } => {
                    let is_own = score == self.inbox.score;
                    self.saving = false;
                    let is_saved = result.is_ok();
                    match result {
                        // A score that was opened meanwhile must not take over
                        // the file of the one before.
                        Ok(_) if is_own => {
                            self.editor.saved(state);
                            self.belongs_to(ctx, &name, path);
                        }
                        Ok(_) => {}
                        Err(reason) => self.notice = Some(Notice::NotSaved { name, reason }),
                    }
                    if std::mem::take(&mut self.save_again) && is_own && is_saved {
                        self.save_score();
                    } else if is_own || !is_saved {
                        self.after_saving(ctx, is_saved);
                    }
                }
            }
        }
    }

    fn show_score(&mut self, score: LaidOut) {
        let LaidOut {
            opened,
            pages,
            strips,
        } = score;
        self.pages = pages;
        self.strips = strips;
        if let Some(player) = &mut self.player {
            player.show_new_score(&opened.document);
        }
        self.page_view.show_new_score();
        self.scroll_view.show_new_score();
        (self.edited, self.strips_edited) = (None, None);
        self.layout = file::score_of(&opened.document);
        (self.last_layout, self.parts_dialog, self.page_dialog) = (None, None, None);
        self.print_dialog.forget_parts();
        self.placing.forget();
        self.editor = Editor::new(opened.document);
        self.inbox.score += 1;
        self.simple.forget();
        self.chords = Chords::default();
        self.speedy.forget();
        self.selecting.forget();
        self.marking.forget();
        self.typing = None;
        self.score_manager.forget();
        self.refusal = None;
        self.exported.clear();
        self.again = None;
        self.start_tool();
        if !opened.warnings.is_empty() {
            self.notice = Some(Notice::Warnings(opened.warnings));
        }
    }

    /// Remembers the file that the score is in, and names the window after it.
    fn belongs_to(&mut self, ctx: &egui::Context, name: &str, path: Option<String>) {
        if let Some(path) = &path {
            self.preferences.add_recent(path);
        }
        self.path = path;
        self.file_name = Some(name.to_owned());
        self.follow_exports();
        let title = format!("{name} - {NAME}");
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
    }

    fn take_dropped_files(&self, ctx: &egui::Context) {
        let dropped = ctx.input(|input| input.raw.dropped_files.clone());
        // One score is open at a time, so the first one wins.
        if let Some(file) = dropped.into_iter().next() {
            self.files.take_dropped(file, self.inbox.clone());
        }
    }

    fn status(&mut self, ui: &mut Ui) {
        // From the right, so that the hint gets the room that is left.
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(size, layout, |ui| {
            let mut values = FluentArgs::new();
            values.set("percent", to_percent(self.canvas().scale()));
            let zoom = self.text.get_with("status-zoom", &values);
            if ui.add(egui::Button::new(zoom).frame(false)).clicked() {
                self.run(ui.ctx(), Action::ZoomTo);
            }
            self.layers(ui);
            self.lyric_lines(ui);
            if !self.in_scroll_view() {
                ui.separator();
                let mut values = FluentArgs::new();
                values.set("number", self.page_view.current_page() + 1);
                values.set("count", self.pages.all().len());
                let page = self.text.get_with("status-page", &values);
                if ui.add(egui::Button::new(page).frame(false)).clicked() {
                    self.run(ui.ctx(), Action::GoToPage);
                }
            }
            self.part_button(ui);
            let layout = egui::Layout::left_to_right(egui::Align::Center);
            ui.with_layout(layout, |ui| self.hint(ui));
        });
    }

    /// Says which part is open, and lets someone choose another.
    fn part_button(&mut self, ui: &mut Ui) {
        if !self.has_parts() {
            return;
        }
        let Some(layout) = self.open_layout() else {
            return;
        };
        ui.separator();
        let mut name = parts::name(&self.text, self.editor.document(), layout);
        // The hint needs some room too.
        if let Some((end, _)) = name.char_indices().nth(30) {
            name.truncate(end);
            name.push('…');
        }
        let button = egui::Button::new(name).frame(false);
        let (_, menu) = egui::containers::menu::MenuButton::from_button(button)
            .ui(ui, |ui| self.layout_items(ui));
        if let Some(layout) = menu.and_then(|menu| menu.inner) {
            self.stay();
            self.show_layout(layout);
        }
    }

    /// Says what the tool does, or why it did nothing.
    fn hint(&self, ui: &mut Ui) {
        let hint = if let Some(name) = &self.opening {
            ui.spinner();
            let mut values = FluentArgs::new();
            values.set("name", name.as_str());
            self.text.get_with("status-opening", &values)
        } else if let Some(news) = &self.news {
            if news.is_busy {
                ui.spinner();
            }
            let mut values = FluentArgs::new();
            values.set("name", news.name.as_str());
            self.text.get_with(news.key, &values)
        } else {
            let hint = match self.waits {
                Some(_) => "hint-waits",
                None => self.refusal().unwrap_or(self.tool.hint()),
            };
            self.text.get(hint)
        };
        ui.add(egui::Label::new(hint).truncate());
    }

    /// Chooses the layer to write in.
    fn layers(&mut self, ui: &mut Ui) {
        let frame = self.speedy.frame().filter(|_| self.is_speedy());
        let current = match frame {
            Some(frame) => frame.layer,
            None if self.is_writing() => self.simple.layer(),
            None => return,
        };
        if let Some(frame) = frame {
            ui.separator();
            self.speedy_state(ui, frame);
        }
        ui.separator();
        // From the right.
        for layer in (0..melodia_model::LAYERS).rev() {
            let mut values = FluentArgs::new();
            values.set("number", layer + 1);
            let name = self.text.get_with("status-layer", &values);
            let button = ui.selectable_label(current == layer, name);
            if button.clicked() && frame.is_some() {
                let stroke = SpeedyStroke::ToLayer(layer);
                let result = self.speedy.press(&mut self.editor, stroke);
                self.react(result);
            } else if button.clicked() {
                self.simple.choose_layer(layer);
            }
        }
    }

    /// Shows the voice, and what the next length does besides.
    fn speedy_state(&mut self, ui: &mut Ui, frame: Frame) {
        let mut values = FluentArgs::new();
        values.set("number", if frame.second { 2 } else { 1 });
        ui.label(self.text.get_with("status-voice", &values));
        if let Some(count) = self.speedy.tuplet() {
            let mut values = FluentArgs::new();
            values.set("count", count);
            ui.label(self.text.get_with("status-tuplet", &values));
        }
        if self.speedy.inserts() {
            ui.label(self.text.get("status-inserts"));
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(options) = &mut self.proof {
            options.show(ctx, &self.text);
        }
        self.show_shortcuts(ctx);
        if let Some(new) = self.preferences_dialog.show(ctx, &self.text) {
            // A score may have finished opening behind the dialog.
            let recent = std::mem::take(&mut self.preferences.recent);
            let exports = std::mem::take(&mut self.preferences.exports);
            self.preferences = Preferences {
                recent,
                exports,
                ..new
            };
            self.preferences.apply(ctx);
            self.text = language(&self.preferences, &self.system_languages);
        }
        if let Some(prompt) = &mut self.prompt
            && let Some(answer) = prompt.show(ctx, &self.text)
        {
            self.prompt = None;
            match answer {
                Some((Question::Zoom, percent)) => {
                    self.canvas().zoom_to(from_percent(percent));
                    self.reveals = true;
                }
                Some((Question::Page, number)) => {
                    self.preferences.scroll_view = false;
                    self.page_view.go(Move::Page(number as usize - 1));
                }
                Some((question, number)) => self.arrange_with(question, number),
                None => {}
            }
        }
        self.show_score_manager(ctx);
        self.show_wizard(ctx);
        self.show_signing(ctx);
        self.show_marking(ctx);
        self.export_dialogs(ctx);
        self.show_parts_dialog(ctx);
        self.show_page_dialog(ctx);
        self.show_system_dialog(ctx);
        self.show_print_dialog(ctx);
        self.ask_about_leaving(ctx);
        self.ask_about_recovery(ctx);
        if let Some(notice) = &self.notice
            && show_notice(ctx, &self.text, notice)
        {
            self.notice = None;
        }
        if self.info_open {
            self.info_open = !self.show_file_info(ctx);
        }
        if self.about_open {
            self.about_open = !dialog::inform(ctx, &self.text, "about", 280.0, |ui| {
                let mut values = FluentArgs::new();
                values.set("version", env!("CARGO_PKG_VERSION"));
                ui.label(self.text.get_with("about-version", &values));
                if let Some(name) = self.test_build_name() {
                    ui.label(name);
                }
                ui.label(self.text.get("about-licence"));
            });
        }
    }
}

fn show_notice(ctx: &egui::Context, text: &Text, notice: &Notice) -> bool {
    match notice {
        Notice::Failed { name, reason } => show_failure(ctx, text, "open-failed", name, reason),
        Notice::NotSaved { name, reason } => show_failure(ctx, text, "save-failed", name, reason),
        Notice::NotExported(files) => dialog::inform(ctx, text, "again-failed", 440.0, |ui| {
            for (name, reason) in files {
                ui.strong(name);
                ui.label(text.message(reason));
            }
        }),
        Notice::NotPrinted { name, reason } => {
            show_failure(ctx, text, "print-failed", name, reason)
        }
        Notice::Warnings(warnings) => show_list(ctx, text, "open-report", warnings),
        Notice::LeftOut(warnings) => show_list(ctx, text, "save-report", warnings),
        Notice::NotKept(reason) => dialog::inform(ctx, text, "backup-failed", 380.0, |ui| {
            ui.label(text.message(reason));
            ui.label(text.get("backup-advice"));
        }),
        Notice::NoSound(reason) => dialog::inform(ctx, text, "play-failed", 380.0, |ui| {
            ui.label(text.message(reason));
        }),
    }
}

fn show_failure(
    ctx: &egui::Context,
    text: &Text,
    dialog: &'static str,
    file: &str,
    reason: &Message,
) -> bool {
    dialog::inform(ctx, text, dialog, 380.0, |ui| {
        ui.strong(file);
        ui.label(text.message(reason));
    })
}

fn show_list(ctx: &egui::Context, text: &Text, dialog: &'static str, list: &[Message]) -> bool {
    dialog::inform(ctx, text, dialog, 440.0, |ui| {
        ui.label(text.get(dialog));
        egui::ScrollArea::vertical()
            .max_height(260.0)
            .show(ui, |ui| {
                for message in list {
                    ui.label(format!("•  {}", text.message(message)));
                }
            });
    })
}

fn language(preferences: &Preferences, system: &[String]) -> Text {
    match &preferences.language {
        Some(language) => Text::new(std::slice::from_ref(language)),
        None => Text::new(system),
    }
}

fn open_melodia(contents: &[u8]) -> Result<Opened, Message> {
    let document = read_melodia(contents).map_err(|error| {
        Message::new(match error {
            MelodiaError::Archive(_) | MelodiaError::Score(_) => "open-damaged",
            MelodiaError::TooLarge => "open-too-large",
            MelodiaError::Newer => "open-newer",
        })
    })?;
    Ok(Opened {
        document,
        warnings: Vec::new(),
    })
}

fn open_musicxml(contents: &[u8]) -> Result<Opened, Message> {
    let import = read_musicxml(contents, MusicXmlOptions::default()).map_err(|error| {
        Message::new(match error {
            MusicXmlError::NotAScore | MusicXmlError::NoScore => "open-not-a-score",
            MusicXmlError::TooLarge => "open-too-large",
            MusicXmlError::Archive(_) | MusicXmlError::Encoding | MusicXmlError::Xml(_) => {
                "open-damaged"
            }
        })
    })?;
    let left_out = import.left_out.values().sum();
    let warnings = if left_out == 0 {
        Vec::new()
    } else {
        vec![Message {
            key: "open-left-out",
            count: Some(left_out),
        }]
    };
    Ok(Opened {
        document: import.document,
        warnings,
    })
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the scale is between 0.1 and 16"
)]
fn to_percent(scale: f32) -> u32 {
    (scale * 100.0).round() as u32
}

fn from_percent(percent: u32) -> f32 {
    f32::from(u16::try_from(percent).unwrap_or(u16::MAX)) / 100.0
}
