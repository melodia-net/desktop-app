//! Prints with Windows' printers.

use std::{
    cell::RefCell,
    sync::Arc,
    thread::{self, JoinHandle},
};

use melodia_app::{Inbox, Message, PrintJob};
use melodia_render::{PageSize, PrintError, PrintOptions, Printers};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

pub(crate) struct WindowsPrinters {
    printers: Arc<Printers>,
    /// The window that dialogs belong to.
    window: Option<isize>,
    /// What is being printed.
    busy: RefCell<Vec<JoinHandle<()>>>,
}

impl WindowsPrinters {
    pub(crate) fn new(creation: &eframe::CreationContext<'_>) -> Self {
        let handle = creation.window_handle().ok();
        let window = handle.and_then(|handle| match handle.as_raw() {
            RawWindowHandle::Win32(window) => Some(window.hwnd.get()),
            _ => None,
        });
        Self {
            printers: Arc::default(),
            window,
            busy: RefCell::default(),
        }
    }
}

impl Drop for WindowsPrinters {
    /// Closing the window right after printing must not lose pages.
    fn drop(&mut self) {
        for thread in self.busy.take() {
            let _ = thread.join();
        }
    }
}

impl melodia_app::Printers for WindowsPrinters {
    fn list(&self) -> Vec<String> {
        self.printers.list()
    }

    fn set_up(&self, printer: &str, page: PageSize) {
        let (printers, window) = (Arc::clone(&self.printers), self.window);
        let printer = printer.to_owned();
        thread::spawn(move || {
            // Without an answer from the printer there is no dialog to show, and
            // printing says why.
            let _ = printers.set_up(&printer, page, window);
        });
    }

    fn print(&self, name: &str, jobs: Vec<PrintJob>, inbox: Inbox) {
        let printers = Arc::clone(&self.printers);
        let name = name.to_owned();
        let thread = thread::spawn(move || {
            let mut is_empty = true;
            let mut result = Ok(());
            for job in jobs {
                let pages = (job.pages)();
                let pages: Vec<&_> = pages.iter().collect();
                if pages.is_empty() {
                    continue;
                }
                is_empty = false;
                let options = PrintOptions {
                    printer: &job.printer,
                    title: &job.title,
                    copies: job.copies,
                    fit: job.fit,
                    paper: job.paper,
                    both_sides: job.both_sides,
                };
                result = printers.print(&pages, &options);
                if result.is_err() {
                    break;
                }
            }
            inbox.printed(
                &name,
                match result {
                    Ok(()) if is_empty => Err(Message::new("print-nothing")),
                    Ok(()) => Ok(true),
                    Err(PrintError::Cancelled) => Ok(false),
                    Err(PrintError::NoPrinter) => Err(Message::new("print-unreachable")),
                    Err(PrintError::Failed(_)) => Err(Message::new("print-gave-up")),
                },
            );
        });
        let mut busy = self.busy.borrow_mut();
        busy.retain(|thread| !thread.is_finished());
        busy.push(thread);
    }
}
