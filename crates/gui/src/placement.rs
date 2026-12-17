//! Dialogs open centred on the Impress window (not the screen, and not
//! wherever they were created), kept inside that window's display. On
//! Windows a window appears only once all of it has painted.
use std::cell::RefCell;
use wxdragon::prelude::*;

thread_local! { static APP: RefCell<Option<Frame>> = const { RefCell::new(None) }; }

pub fn show_main(frame: &Frame) {
    #[cfg(windows)]
    {
        use wxdragon::display::Display;
        if let Some(area) = Display::from_window(frame).or_else(|| Display::new(0))
            .map(|display| display.client_area()).filter(|r| r.width > 0 && r.height > 0)
        {
            // Windows remembers this rectangle for Restore Down. Leave room for
            // the taskbar even when the original XRC size exceeds the screen.
            let min = frame.get_min_size();
            let preferred = frame.get_size();
            let fit = |wanted: i32, minimum: i32, available: i32| {
                wanted.min(available - available / 10).max(minimum).min(available)
            };
            let width = fit(preferred.width, min.width, area.width);
            let height = fit(preferred.height, min.height, area.height);
            frame.set_min_size(Size::new(min.width.min(area.width), min.height.min(area.height)));
            frame.set_size_with_pos(area.x + (area.width - width) / 2,
                                    area.y + (area.height - height) / 2, width, height);
        }
        frame.maximize(true);
    }
    reveal_when_painted(frame);
    frame.show(true);
    #[cfg(not(windows))]
    frame.centre();
}

/// Remembers the main window that dialogs centre on.
pub fn set_app(frame: &Frame) { APP.with(|app| *app.borrow_mut() = Some(frame.clone())); }

/// Moves `dialog` to the centre of the Impress window. Call it after the
/// dialog has its final size, just before showing it.
pub fn centre(dialog: &impl WxWidget) {
    let Some(app) = APP.with(|app| app.borrow().clone()) else { dialog.centre(); return; };
    let (at, size, own) = (app.get_position(), app.get_size(), dialog.get_size());
    let mut x = at.x + (size.width - own.width) / 2;
    let mut y = at.y + (size.height - own.height) / 2;
    if let Some(area) = wxdragon::display::Display::from_window(&app).map(|d| d.client_area()) {
        x = x.clamp(area.x, (area.x + area.width - own.width).max(area.x));
        y = y.clamp(area.y, (area.y + area.height - own.height).max(area.y));
    }
    dialog.move_window(x, y);
    reveal_when_painted(dialog);
}

/// Keeps a window that is about to be shown off the screen until it and
/// every control in it have painted. Windows otherwise shows each control
/// erased to white before it paints in the theme's colours: the window
/// flashed white blocks for a fifth of a second as it opened.
#[cfg(windows)]
pub fn reveal_when_painted(window: &impl WxWidget) {
    use windows_sys::Win32::{Foundation::HWND, Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK},
        UI::WindowsAndMessaging::SetTimer};
    if window.is_shown() { return; }
    let hwnd = window.get_handle() as HWND;
    let cloak: i32 = 1;
    // SAFETY: a live top-level window of this thread; the attribute is a BOOL.
    unsafe {
        if DwmSetWindowAttribute(hwnd, DWMWA_CLOAK as u32, (&raw const cloak).cast(), 4) != 0 { return; }
        // Timer messages come after every pending paint, in whatever loop runs
        // next, a modal dialog's included.
        if SetTimer(hwnd, REVEAL_TIMER, 0, Some(reveal)) == 0 { uncloak(hwnd); }
    }
}
#[cfg(not(windows))]
pub fn reveal_when_painted(_window: &impl WxWidget) {}

#[cfg(windows)]
const REVEAL_TIMER: usize = 0x494d_5052;

#[cfg(windows)]
unsafe extern "system" fn reveal(hwnd: windows_sys::Win32::Foundation::HWND, _: u32, id: usize, _: u32) {
    use windows_sys::Win32::{Graphics::Gdi::{RedrawWindow, RDW_ALLCHILDREN, RDW_UPDATENOW}, UI::WindowsAndMessaging::KillTimer};
    // SAFETY: called by Windows for the window the timer was set on.
    unsafe {
        KillTimer(hwnd, id);
        RedrawWindow(hwnd, std::ptr::null(), std::ptr::null_mut(), RDW_UPDATENOW | RDW_ALLCHILDREN);
        uncloak(hwnd);
    }
}

#[cfg(windows)]
unsafe fn uncloak(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
    let cloak: i32 = 0;
    // SAFETY: the caller's window; the attribute is a BOOL.
    unsafe { DwmSetWindowAttribute(hwnd, DWMWA_CLOAK as u32, (&raw const cloak).cast(), 4); }
}

/// Paints what is waiting to be painted in `window` and the controls in it
/// now, before a slow step such as building a dialog keeps the event loop
/// away: a closed dropdown otherwise stayed drawn on the window meanwhile.
pub fn paint_now(window: &impl WxWidget) {
    #[cfg(windows)]
    // SAFETY: a live window of this thread.
    unsafe {
        use windows_sys::Win32::Graphics::Gdi::{RedrawWindow, RDW_ALLCHILDREN, RDW_UPDATENOW};
        RedrawWindow(window.get_handle() as _, std::ptr::null(), std::ptr::null_mut(), RDW_UPDATENOW | RDW_ALLCHILDREN);
    }
    #[cfg(not(windows))]
    window.update();
}
