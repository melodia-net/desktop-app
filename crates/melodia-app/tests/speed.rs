//! Measures how long the processor works on each frame:
//!
//! ```sh
//! cargo test --release -p melodia-app --test speed -- --ignored --nocapture
//! ```
//!
//! The graphics card's own work comes on top, so this is not the whole frame.

mod common;

use std::time::{Duration, Instant};

use egui::{Context, Event, Key, Modifiers, MouseWheelUnit, Pos2, RawInput, Rect, Vec2, vec2};
use melodia_app::{App, Setup};

const MEASURES: usize = 1600;

/// 60 frames per second leave this long for everything.
const FRAME: Duration = Duration::from_micros(16_667);

struct Window {
    ctx: Context,
    app: App,
    size: Vec2,
    pixels_per_point: f32,
    time: f64,
}

impl Window {
    /// Opens a quartet of about a hundred pages.
    fn open(size: Vec2, pixels_per_point: f32) -> Self {
        let ctx = Context::default();
        let disk = common::Disk::default();
        let score = common::quartet(MEASURES).into_bytes();
        disk.0.borrow_mut().push(("quartet.musicxml".into(), score));
        let setup = Setup {
            files: Box::new(disk),
            ..common::setup("en", false)
        };
        let app = App::new(&ctx, setup);
        let mut window = Self {
            ctx,
            app,
            size,
            pixels_per_point,
            time: 0.0,
        };
        window.press(Key::O);
        let start = Instant::now();
        window.frame(Vec::new());
        println!("The frame that shows the score took {:?}", start.elapsed());
        for _ in 0..10 {
            window.frame(Vec::new());
        }
        window
    }

    /// Runs one frame and returns how long it took and how many corners the
    /// graphics card gets.
    fn frame(&mut self, events: Vec<Event>) -> (Duration, usize) {
        self.time += 1.0 / 60.0;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        if let Some(viewport) = input.viewports.get_mut(&input.viewport_id) {
            viewport.native_pixels_per_point = Some(self.pixels_per_point);
        }
        let start = Instant::now();
        let output = self.ctx.run_ui(input, |ui| self.app.ui(ui));
        let shapes = self
            .ctx
            .tessellate(output.shapes.clone(), output.pixels_per_point);
        let taken = start.elapsed();
        let corners = shapes
            .iter()
            .map(|shape| match &shape.primitive {
                egui::epaint::Primitive::Mesh(mesh) => mesh.vertices.len(),
                _ => 0,
            })
            .sum();
        output.drop_without_applying_deltas();
        (taken, corners)
    }

    fn press(&mut self, key: Key) {
        self.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }]);
    }

    fn scroll(&mut self, delta: Vec2, modifiers: Modifiers) -> Vec<Event> {
        vec![
            Event::PointerMoved((self.size / 2.0).to_pos2()),
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers,
            },
        ]
    }
}

fn report(name: &str, mut frames: Vec<(Duration, usize)>) {
    frames.sort_unstable();
    let at = |percent: usize| frames[(frames.len() - 1) * percent / 100].0;
    let corners = frames.iter().map(|frame| frame.1).max().unwrap_or(0);
    println!(
        "{name:<38} median {:>6.2} ms   99% {:>6.2} ms   worst {:>6.2} ms   {corners:>8} corners",
        at(50).as_secs_f64() * 1e3,
        at(99).as_secs_f64() * 1e3,
        at(100).as_secs_f64() * 1e3,
    );
    assert!(at(99) < FRAME, "{name} cannot reach 60 frames per second");
}

#[test]
#[ignore = "needs --release and a quiet computer"]
fn frames_stay_under_a_sixtieth_of_a_second() {
    for (screen, size, scale) in [
        ("laptop", vec2(1280.0, 720.0), 1.5),
        ("4K", vec2(1920.0, 1080.0), 2.0),
    ] {
        for (zoom, key) in [
            ("whole page", Key::OpenBracket),
            ("100%", Key::Num1),
            ("page width", Key::CloseBracket),
        ] {
            let mut window = Window::open(size, scale);
            window.press(key);
            let frames = (0..600)
                .map(|_| {
                    let events = window.scroll(vec2(0.0, -120.0), Modifiers::NONE);
                    window.frame(events)
                })
                .collect();
            report(&format!("{screen}, {zoom}, scrolling"), frames);
        }
        let mut window = Window::open(size, scale);
        window.press(Key::E);
        let frames = (0..600)
            .map(|_| {
                let events = window.scroll(vec2(-120.0, 0.0), Modifiers::NONE);
                window.frame(events)
            })
            .collect();
        report(&format!("{screen}, Scroll View, scrolling"), frames);
        let mut window = Window::open(size, scale);
        let frames = (0..240)
            .map(|index| {
                let direction = if index % 120 < 60 { -40.0 } else { 40.0 };
                let events = window.scroll(vec2(0.0, direction), Modifiers::COMMAND);
                window.frame(events)
            })
            .collect();
        report(&format!("{screen}, zooming"), frames);
    }
}
