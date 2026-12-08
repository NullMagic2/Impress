//! Dialogs open centred on the Impress window (not the screen, and not
//! wherever they were created), kept inside that window's display.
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
}
