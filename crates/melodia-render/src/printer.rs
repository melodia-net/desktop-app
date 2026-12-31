//! Prints pages on Windows. Every symbol is filled as a shape at the printer's
//! full resolution, so paper matches the screen and no printer needs our fonts.

#![expect(unsafe_code, reason = "Windows' printing functions are plain C")]

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use kurbo::PathEl;
use melodia_engrave::Page;
use melodia_model::Length;
use windows::Win32::Foundation::{ERROR_CANCELLED, ERROR_PRINT_CANCELLED, HWND, POINT};
use windows::Win32::Graphics::Gdi::{
    BLACK_BRUSH, BeginPath, CloseFigure, CreateDCW, DEVMODEW, DM_COLLATE, DM_COPIES, DM_DUPLEX,
    DM_IN_BUFFER, DM_IN_PROMPT, DM_ORIENTATION, DM_OUT_BUFFER, DM_PAPERLENGTH, DM_PAPERSIZE,
    DM_PAPERWIDTH, DMCOLLATE_TRUE, DMDUP_HORIZONTAL, DeleteDC, EndPath, FillPath,
    GET_DEVICE_CAPS_INDEX, GM_ADVANCED, GetDeviceCaps, GetStockObject, HDC, LOGPIXELSX, LOGPIXELSY,
    LineTo, MoveToEx, PHYSICALHEIGHT, PHYSICALOFFSETX, PHYSICALOFFSETY, PHYSICALWIDTH,
    PolyBezierTo, SelectObject, SetGraphicsMode, SetPolyFillMode, SetWorldTransform, WINDING,
    XFORM,
};
use windows::Win32::Graphics::Printing::{
    ClosePrinter, DocumentPropertiesW, EnumPrintersW, GetDefaultPrinterW, OpenPrinterW,
    PRINTER_ENUM_CONNECTIONS, PRINTER_ENUM_LOCAL, PRINTER_HANDLE, PRINTER_INFO_4W,
};
use windows::Win32::Storage::Xps::{
    AbortDoc, DC_COPIES, DOCINFOW, DeviceCapabilitiesW, EndDoc, EndPage, StartDocW, StartPage,
};
use windows::core::{HSTRING, PCWSTR, PWSTR};

use crate::outline;

/// Points handed to Windows are whole numbers, so they count in fractions of
/// the finest printer's dots.
const UNITS_PER_INCH: f32 = 14_400.0;

/// What Windows returns from the printer's own dialog after OK.
const ID_OK: i32 = 1;

/// Why nothing was printed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrintError {
    /// Someone cancelled it, for instance when a PDF printer asked for a name.
    Cancelled,
    /// The printer is gone or cannot be reached.
    NoPrinter,
    /// Windows gave up, with its reason.
    Failed(String),
}

impl std::fmt::Display for PrintError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => write!(f, "printing was cancelled"),
            Self::NoPrinter => write!(f, "the printer cannot be reached"),
            Self::Failed(reason) => write!(f, "printing failed: {reason}"),
        }
    }
}

impl std::error::Error for PrintError {}

impl PrintError {
    fn last() -> Self {
        let error = windows::core::Error::from_thread();
        let cancelled = [ERROR_CANCELLED, ERROR_PRINT_CANCELLED];
        if cancelled
            .iter()
            .any(|code| error.code() == code.to_hresult())
        {
            Self::Cancelled
        } else {
            Self::Failed(error.message())
        }
    }
}

/// How to print.
#[derive(Clone, Copy, Debug)]
pub struct PrintOptions<'a> {
    /// A name from [`Printers::list`].
    pub printer: &'a str,
    /// What the printer's queue shows.
    pub title: &'a str,
    /// How often to print all pages.
    pub copies: u16,
    /// Makes pages larger or smaller to fill the paper.
    pub fit: bool,
    /// The paper to print on, if it is not as large as the pages.
    pub paper: Option<PageSize>,
    /// Prints on both sides of the paper, which is turned over at a short edge,
    /// if the printer can do that.
    pub both_sides: bool,
}

/// The computer's printers, with what someone set up in their own dialogs.
#[derive(Debug, Default)]
pub struct Printers(Mutex<HashMap<String, (Settings, PageSize)>>);

/// The width and the height of a page.
pub type PageSize = (Length, Length);

impl Printers {
    /// The names of all printers, the default one first.
    #[must_use]
    pub fn list(&self) -> Vec<String> {
        let mut names = installed();
        names.sort_by_key(|name| name.to_lowercase());
        if let Some(default) = default_printer()
            && let Some(index) = names.iter().position(|name| *name == default)
        {
            names[..=index].rotate_right(1);
        }
        names
    }

    /// Shows the printer's own dialog, for its trays or both sides of the paper,
    /// and waits for it. The settings hold until this value is dropped. `window`
    /// is the handle of the window that the dialog belongs to. The dialog starts
    /// with paper for pages of this size.
    ///
    /// # Errors
    /// When the printer cannot be reached.
    pub fn set_up(
        &self,
        printer: &str,
        page: PageSize,
        window: Option<isize>,
    ) -> Result<(), PrintError> {
        let handle = Handle::open(printer)?;
        let mut settings = self.settings(printer, &handle, page)?;
        let window = window.map(|window| HWND(window as *mut _));
        if handle.ask(&mut settings, window) {
            let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            all.insert(printer.to_owned(), (settings, page));
        }
        Ok(())
    }

    /// What someone set up, or else the printer's usual settings. The paper fits
    /// the page, unless someone chose other paper for pages of this size.
    fn settings(
        &self,
        printer: &str,
        handle: &Handle,
        page: PageSize,
    ) -> Result<Settings, PrintError> {
        let all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let chosen = all.get(printer).cloned();
        drop(all);
        let mut settings = match chosen {
            Some((settings, size)) if size == page => return Ok(settings),
            Some((settings, _)) => settings,
            None => handle.settings(None).ok_or(PrintError::NoPrinter)?,
        };
        settings.choose_paper(page);
        Ok(settings)
    }

    /// Prints pages in the order given.
    ///
    /// # Errors
    /// When the printer cannot be reached, fails, or someone cancels.
    pub fn print(&self, pages: &[&Page], options: &PrintOptions<'_>) -> Result<(), PrintError> {
        self.print_to(pages, options, None)
    }

    fn print_to(
        &self,
        pages: &[&Page],
        options: &PrintOptions<'_>,
        file: Option<&str>,
    ) -> Result<(), PrintError> {
        let handle = Handle::open(options.printer)?;
        let Some(first) = pages.first() else {
            return Ok(());
        };
        let size = options.paper.unwrap_or((first.width, first.height));
        let mut settings = self.settings(options.printer, &handle, size)?;
        let name = HSTRING::from(options.printer);
        // SAFETY: the name outlives the call, and no buffer is passed.
        let most = unsafe { DeviceCapabilitiesW(&name, PCWSTR::null(), DC_COPIES, None, None) };
        // A printer that cannot count gets the pages several times.
        let by_printer = i32::from(options.copies) <= most;
        if options.both_sides {
            settings.set_both_sides();
        }
        settings.set_copies(if by_printer { options.copies } else { 1 });
        let settings = handle.settings(Some(&settings)).unwrap_or(settings);
        let times = if by_printer { 1 } else { options.copies };

        let paper = Paper::open(&name, &settings)?;
        let title = HSTRING::from(options.title);
        let file = file.map(HSTRING::from);
        let about = DOCINFOW {
            cbSize: size_of::<DOCINFOW>().try_into().unwrap_or(0),
            lpszDocName: PCWSTR(title.as_ptr()),
            lpszOutput: file
                .as_ref()
                .map_or(PCWSTR::null(), |file| PCWSTR(file.as_ptr())),
            ..Default::default()
        };
        // SAFETY: `about` and the texts it points to outlive the call.
        if unsafe { StartDocW(paper.0, &raw const about) } <= 0 {
            return Err(PrintError::last());
        }
        for page in (0..times).flat_map(|_| pages) {
            if let Err(error) = paper.print(page, options.fit) {
                // SAFETY: the document was started above.
                unsafe { AbortDoc(paper.0) };
                return Err(error);
            }
        }
        // SAFETY: the document was started above.
        if unsafe { EndDoc(paper.0) } <= 0 {
            return Err(PrintError::last());
        }
        Ok(())
    }
}

fn installed() -> Vec<String> {
    let kinds = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
    let (mut size, mut count) = (0, 0);
    // SAFETY: without a buffer, Windows only says how large it has to be.
    let _ = unsafe {
        EnumPrintersW(
            kinds,
            PCWSTR::null(),
            4,
            None,
            &raw mut size,
            &raw mut count,
        )
    };
    // Whole words, because the buffer holds structures with pointers.
    let mut buffer = vec![0_u64; (size as usize).div_ceil(8)];
    let start = buffer.as_mut_ptr().cast::<u8>();
    // SAFETY: the bytes are exactly those of `buffer`.
    let bytes = unsafe { std::slice::from_raw_parts_mut(start, buffer.len() * 8) };
    // SAFETY: the buffer is as large as Windows asked for.
    let result = unsafe {
        let (size, count) = (&raw mut size, &raw mut count);
        EnumPrintersW(kinds, PCWSTR::null(), 4, Some(bytes), size, count)
    };
    if result.is_err() || count == 0 {
        return Vec::new();
    }
    // SAFETY: Windows wrote `count` structures of level 4 at the start.
    let found = unsafe {
        std::slice::from_raw_parts(buffer.as_ptr().cast::<PRINTER_INFO_4W>(), count as usize)
    };
    // SAFETY: the names lie in `buffer`, which is still there.
    let name = |printer: &PRINTER_INFO_4W| unsafe { printer.pPrinterName.to_string() };
    found
        .iter()
        .filter_map(|printer| name(printer).ok())
        .collect()
}

fn default_printer() -> Option<String> {
    let mut length = 0;
    // SAFETY: without a buffer, Windows only says how long it has to be.
    let _ = unsafe { GetDefaultPrinterW(None, &raw mut length) };
    let mut name = vec![0_u16; length as usize];
    // SAFETY: the buffer is as long as Windows asked for.
    let found = unsafe { GetDefaultPrinterW(Some(PWSTR(name.as_mut_ptr())), &raw mut length) };
    if !found.as_bool() {
        return None;
    }
    let end = name.iter().position(|letter| *letter == 0)?;
    String::from_utf16(&name[..end]).ok()
}

/// A printer's settings: Windows' `DEVMODEW`, and behind it what only the
/// printer's own driver understands.
#[derive(Clone, Debug)]
struct Settings(Vec<u64>);

impl Settings {
    fn as_ptr(&self) -> *const DEVMODEW {
        self.0.as_ptr().cast()
    }

    fn known(&mut self) -> &mut DEVMODEW {
        // SAFETY: `Handle::settings` only makes buffers that hold at least a
        // whole `DEVMODEW`, filled in by the driver.
        unsafe { &mut *self.0.as_mut_ptr().cast() }
    }

    /// Paper as large as the page, if it is a common size, the right way round.
    fn choose_paper(&mut self, page: PageSize) {
        let millimetres = |length: Length| length.to_inches() * 25.4;
        let (width, height) = (millimetres(page.0), millimetres(page.1));
        let is_wide = width > height;
        let (short, long) = (width.min(height), width.max(height));
        let size = SIZES
            .iter()
            .find(|(_, across, along)| (across - short).abs() < 2.0 && (along - long).abs() < 2.0);
        let known = self.known();
        known.dmFields |= DM_ORIENTATION;
        // 1 is upright and 2 is sideways.
        known.Anonymous1.Anonymous1.dmOrientation = if is_wide { 2 } else { 1 };
        if let Some((number, ..)) = size {
            known.dmFields |= DM_PAPERSIZE;
            // These would win over the size's number.
            known.dmFields &= !(DM_PAPERWIDTH | DM_PAPERLENGTH);
            known.Anonymous1.Anonymous1.dmPaperSize = *number;
        }
    }

    fn set_both_sides(&mut self) {
        let known = self.known();
        known.dmFields |= DM_DUPLEX;
        // The sheets lie sideways, so this turns them at a short edge.
        known.dmDuplex = DMDUP_HORIZONTAL;
    }

    fn set_copies(&mut self, copies: u16) {
        let known = self.known();
        known.dmFields |= DM_COPIES | DM_COLLATE;
        known.Anonymous1.Anonymous1.dmCopies = copies.try_into().unwrap_or(i16::MAX);
        known.dmCollate = DMCOLLATE_TRUE;
    }
}

/// Windows' numbers for paper sizes, with their sides in millimetres.
const SIZES: [(i16, f64, f64); 8] = [
    (1, 215.9, 279.4),  // Letter
    (3, 279.4, 431.8),  // Tabloid
    (5, 215.9, 355.6),  // Legal
    (8, 297.0, 420.0),  // A3
    (9, 210.0, 297.0),  // A4
    (11, 148.0, 210.0), // A5
    (12, 257.0, 364.0), // B4 (JIS)
    (13, 182.0, 257.0), // B5 (JIS)
];

struct Handle(PRINTER_HANDLE, HSTRING);

impl Handle {
    fn open(printer: &str) -> Result<Self, PrintError> {
        let name = HSTRING::from(printer);
        let mut handle = PRINTER_HANDLE::default();
        // SAFETY: the name and the handle outlive the call.
        unsafe { OpenPrinterW(&name, &raw mut handle, None) }.map_err(|_| PrintError::NoPrinter)?;
        Ok(Self(handle, name))
    }

    /// The printer's usual settings, or some changed ones made to fit it.
    fn settings(&self, changed: Option<&Settings>) -> Option<Settings> {
        // SAFETY: without buffers, the driver only says how large they must be.
        let size = unsafe { DocumentPropertiesW(None, self.0, &self.1, None, None, 0) };
        let size = usize::try_from(size).ok()?.max(size_of::<DEVMODEW>());
        let mut settings = Settings(vec![0; size.div_ceil(8)]);
        let mut mode = DM_OUT_BUFFER.0;
        if changed.is_some() {
            mode |= DM_IN_BUFFER.0;
        }
        // SAFETY: the buffer is as large as the driver asked for, and changed
        // settings came from the same driver.
        let result = unsafe {
            let output = settings.0.as_mut_ptr().cast();
            let input = changed.map(Settings::as_ptr);
            DocumentPropertiesW(None, self.0, &self.1, Some(output), input, mode)
        };
        (result == ID_OK).then_some(settings)
    }

    /// Shows the driver's dialog. Returns whether someone pressed OK.
    fn ask(&self, settings: &mut Settings, window: Option<HWND>) -> bool {
        let mode = DM_IN_BUFFER.0 | DM_IN_PROMPT.0 | DM_OUT_BUFFER.0;
        let before = settings.clone();
        // SAFETY: both buffers came from the same driver.
        let result = unsafe {
            let output = settings.0.as_mut_ptr().cast();
            let input = Some(before.as_ptr());
            DocumentPropertiesW(window, self.0, &self.1, Some(output), input, mode)
        };
        result == ID_OK
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle was opened in `open` and is closed only here.
        let _ = unsafe { ClosePrinter(self.0) };
    }
}

/// What Windows draws a document's pages on.
struct Paper(HDC);

impl Paper {
    fn open(printer: &HSTRING, settings: &Settings) -> Result<Self, PrintError> {
        // SAFETY: the name and the settings outlive the call.
        let paper = unsafe {
            CreateDCW(
                PCWSTR::null(),
                printer,
                PCWSTR::null(),
                Some(settings.as_ptr()),
            )
        };
        if paper.is_invalid() {
            return Err(PrintError::NoPrinter);
        }
        Ok(Self(paper))
    }

    fn print(&self, page: &Page, fit: bool) -> Result<(), PrintError> {
        let sheet = Sheet::of_printer(self.0, page, fit);
        // SAFETY: the document was started, and pages start and end in turn.
        unsafe {
            if StartPage(self.0) <= 0 {
                return Err(PrintError::last());
            }
            draw(self.0, page, &sheet)?;
            if EndPage(self.0) <= 0 {
                return Err(PrintError::last());
            }
        }
        Ok(())
    }
}

impl Drop for Paper {
    fn drop(&mut self) {
        // SAFETY: this was made in `open` and is deleted only here.
        let _ = unsafe { DeleteDC(self.0) };
    }
}

/// How a page lies on the paper, in the printer's dots.
#[derive(Clone, Copy, Debug)]
struct Sheet {
    dots_per_inch: (f32, f32),
    /// Where the page's corner is from the first dot that can be printed.
    corner: (f32, f32),
}

impl Sheet {
    #[expect(clippy::cast_precision_loss, reason = "paper has few enough dots")]
    #[expect(clippy::cast_possible_truncation, reason = "Windows draws in f32")]
    fn of_printer(paper: HDC, page: &Page, fit: bool) -> Self {
        // SAFETY: this only reads numbers.
        let get = |what: GET_DEVICE_CAPS_INDEX| unsafe { GetDeviceCaps(Some(paper), what) } as f32;
        let dots = (get(LOGPIXELSX), get(LOGPIXELSY));
        let sheet = (get(PHYSICALWIDTH), get(PHYSICALHEIGHT));
        let page = (
            page.width.to_inches() as f32 * dots.0,
            page.height.to_inches() as f32 * dots.1,
        );
        let mut scale = 1.0;
        let mut corner = (0.0, 0.0);
        if fit && page.0 > 0.0 && page.1 > 0.0 {
            scale = (sheet.0 / page.0).min(sheet.1 / page.1);
            corner = (
                (sheet.0 - page.0 * scale) / 2.0,
                (sheet.1 - page.1 * scale) / 2.0,
            );
        }
        Self {
            dots_per_inch: (dots.0 * scale, dots.1 * scale),
            // The first dots at the edges cannot be printed.
            corner: (
                corner.0 - get(PHYSICALOFFSETX),
                corner.1 - get(PHYSICALOFFSETY),
            ),
        }
    }
}

/// Fills all shapes of a page in black.
fn draw(paper: HDC, page: &Page, sheet: &Sheet) -> Result<(), PrintError> {
    let place = XFORM {
        eM11: sheet.dots_per_inch.0 / UNITS_PER_INCH,
        eM22: sheet.dots_per_inch.1 / UNITS_PER_INCH,
        eDx: sheet.corner.0,
        eDy: sheet.corner.1,
        ..Default::default()
    };
    // SAFETY: `paper` can be drawn on, and `place` outlives the call.
    let is_ready = unsafe {
        SetGraphicsMode(paper, GM_ADVANCED);
        SetPolyFillMode(paper, WINDING);
        SelectObject(paper, GetStockObject(BLACK_BRUSH));
        SetWorldTransform(paper, &raw const place).as_bool()
    };
    if !is_ready {
        return Err(PrintError::last());
    }
    for instruction in &page.instructions {
        let path = outline(&instruction.shape, f64::from(UNITS_PER_INCH));
        // SAFETY: `paper` can be drawn on. The points outlive each call.
        let is_drawn = unsafe {
            BeginPath(paper).as_bool()
                && trace(paper, &path)
                && EndPath(paper).as_bool()
                && FillPath(paper).as_bool()
        };
        if !is_drawn {
            return Err(PrintError::last());
        }
    }
    Ok(())
}

/// Adds an outline to the path that is open.
fn trace(paper: HDC, path: &kurbo::BezPath) -> bool {
    let mut last = kurbo::Point::ZERO;
    path.elements().iter().all(|element| {
        // SAFETY: `paper` can be drawn on. The points outlive each call.
        let is_drawn = unsafe {
            match *element {
                PathEl::MoveTo(to) => {
                    let to = whole(to);
                    MoveToEx(paper, to.x, to.y, None)
                }
                PathEl::LineTo(to) => {
                    let to = whole(to);
                    LineTo(paper, to.x, to.y)
                }
                PathEl::QuadTo(a, to) => {
                    let curve = kurbo::QuadBez::new(last, a, to).raise();
                    PolyBezierTo(paper, &[whole(curve.p1), whole(curve.p2), whole(to)])
                }
                PathEl::CurveTo(a, b, to) => PolyBezierTo(paper, &[whole(a), whole(b), whole(to)]),
                PathEl::ClosePath => CloseFigure(paper),
            }
        };
        last = element.end_point().unwrap_or(last);
        is_drawn.as_bool()
    })
}

#[expect(clippy::cast_possible_truncation, reason = "paper is far smaller")]
fn whole(point: kurbo::Point) -> POINT {
    POINT {
        x: point.x.round() as i32,
        y: point.y.round() as i32,
    }
}

#[cfg(test)]
mod tests {
    use melodia_model::Document;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
        DeleteObject, GdiFlush,
    };

    use super::*;

    /// Draws with the printer's functions into a picture, 0 for black.
    fn picture(page: &Page, dots: u16, width: usize, height: usize) -> Vec<u8> {
        let about = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>().try_into().unwrap(),
                biWidth: width.try_into().unwrap(),
                // Rows from the top.
                biHeight: -i32::try_from(height).unwrap(),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let sheet = Sheet {
            dots_per_inch: (f32::from(dots), f32::from(dots)),
            corner: (0.0, 0.0),
        };
        // SAFETY: the bitmap holds `width * height` pixels of 4 bytes until it is
        // deleted, after they are copied.
        unsafe {
            let screen = CreateCompatibleDC(None);
            let mut start = std::ptr::null_mut();
            let (about, start_at) = (&raw const about, &raw mut start);
            let bitmap =
                CreateDIBSection(Some(screen), about, DIB_RGB_COLORS, start_at, None, 0).unwrap();
            let before = SelectObject(screen, bitmap.into());
            let bytes = std::slice::from_raw_parts_mut(start.cast::<u8>(), width * height * 4);
            bytes.fill(255);
            draw(screen, page, &sheet).unwrap();
            let _ = GdiFlush();
            let pixels = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|pixel| pixel[1])
                .collect();
            SelectObject(screen, before);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(screen);
            pixels
        }
    }

    #[test]
    fn paper_matches_the_picture_of_the_page() {
        let pages = melodia_engrave::layout(&Document::default());
        let options = crate::ImageOptions {
            dots_per_inch: 300,
            transparent: false,
        };
        let file = crate::png(&pages[0], &options).unwrap();
        let mut reader = ::png::Decoder::new(std::io::Cursor::new(file))
            .read_info()
            .unwrap();
        let mut expected = vec![0; reader.output_buffer_size().unwrap()];
        let size = reader.next_frame(&mut expected).unwrap();
        let (width, height) = (size.width as usize, size.height as usize);
        let printed = picture(&pages[0], 300, width, height);

        let is_dark = |pixel: &u8| *pixel < 128;
        let ink = expected.iter().filter(|pixel| is_dark(pixel)).count();
        assert!(ink > 1000, "the page has something on it");
        // The picture has soft edges and the printer has none, so a dot at an
        // edge may differ, but never more than one dot away.
        let near = |all: &[u8], index: usize, dark: bool| {
            let (x, y) = (index % width, index / width);
            let rows = y.saturating_sub(1)..(y + 2).min(height);
            rows.into_iter().any(|row| {
                let columns = x.saturating_sub(1)..(x + 2).min(width);
                columns
                    .into_iter()
                    .any(|column| is_dark(&all[row * width + column]) == dark)
            })
        };
        let wrong = (0..printed.len())
            .filter(|&index| {
                let dark = is_dark(&printed[index]);
                dark != is_dark(&expected[index]) && !near(&expected, index, dark)
            })
            .count();
        assert_eq!(wrong, 0, "dots that are nowhere near the picture");
        let printed_ink = printed.iter().filter(|pixel| is_dark(pixel)).count();
        assert!(
            printed_ink * 10 > ink * 8 && printed_ink * 10 < ink * 12,
            "{printed_ink} {ink}"
        );
    }

    #[test]
    fn prints_with_the_printer_that_comes_with_windows() {
        let printers = Printers::default();
        let names = printers.list();
        println!("Printers: {names:?}");
        let Some(printer) = names.iter().find(|name| *name == "Microsoft Print to PDF") else {
            // GitHub's computers have it, so there this must not pass by itself.
            assert!(std::env::var_os("CI").is_none(), "no PDF printer");
            println!("This computer has no PDF printer, so nothing was printed.");
            return;
        };
        let pages = melodia_engrave::layout(&Document::default());
        let file = format!("melodia-print-{}.pdf", std::process::id());
        let file = std::env::temp_dir().join(file);
        let options = PrintOptions {
            printer,
            title: "Étude",
            copies: 2,
            fit: true,
            paper: None,
            both_sides: true,
        };
        let pages: Vec<&Page> = pages.iter().collect();
        printers.print_to(&pages, &options, file.to_str()).unwrap();
        // The printer works on after the program has handed over everything.
        let mut contents = Vec::new();
        for _ in 0..100 {
            contents = std::fs::read(&file).unwrap_or_default();
            if contents.ends_with(b"%%EOF\r\n") || contents.ends_with(b"%%EOF\n") {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        let _ = std::fs::remove_file(&file);
        println!("{} bytes were printed", contents.len());
        assert!(contents.starts_with(b"%PDF-"));
        assert!(contents.len() > 2000, "something is on the paper");
    }

    #[test]
    fn paper_follows_the_page() {
        let mut settings = Settings(vec![0; size_of::<DEVMODEW>().div_ceil(8)]);
        settings.known().dmFields = DM_PAPERWIDTH;
        let (short, long) = (Length::from_mm(210), Length::from_mm(297));
        let paper = |settings: &mut Settings| {
            // SAFETY: the printer's half of the union was written last.
            let paper = unsafe { settings.known().Anonymous1.Anonymous1 };
            (paper.dmPaperSize, paper.dmOrientation)
        };
        settings.choose_paper((short, long));
        assert_eq!(paper(&mut settings), (9, 1), "A4 upright");
        settings.choose_paper((long, short));
        assert_eq!(paper(&mut settings), (9, 2), "A4 sideways");
        assert_eq!(settings.known().dmFields, DM_ORIENTATION | DM_PAPERSIZE);
    }

    #[test]
    fn a_missing_printer_is_said_so() {
        let options = PrintOptions {
            printer: "No such printer",
            title: "",
            copies: 1,
            fit: false,
            paper: None,
            both_sides: false,
        };
        let result = Printers::default().print(&[], &options);
        assert_eq!(result, Err(PrintError::NoPrinter));
    }
}
