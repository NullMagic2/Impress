//! Paint the frame of editable ribbon combos with the same palette as the
//! font family field. Windows still owns the edit, list, focus and hit testing.
use super::theme;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::*,
    UI::{
        Controls::{COMBOBOXINFO, GetComboBoxInfo},
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::{GetFocus, IsWindowEnabled},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};
use wxdragon::window::WxWidget;

pub(super) fn install(combo: &impl WxWidget) {
    unsafe {
        SetWindowSubclass(combo.get_handle() as HWND, Some(paint_combo), 1, 0);
    }
}

fn color([r, g, b]: [u8; 3]) -> u32 {
    u32::from_le_bytes([r, g, b, 0])
}

unsafe extern "system" fn paint_combo(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(paint_combo), id);
        }
        if !matches!(msg, WM_PAINT | WM_PRINTCLIENT) {
            return DefSubclassProc(hwnd, msg, wp, lp);
        }
        let mut info = COMBOBOXINFO {
            cbSize: size_of::<COMBOBOXINFO>() as u32,
            ..Default::default()
        };
        let mut bounds = RECT::default();
        if GetComboBoxInfo(hwnd, &mut info) == 0
            || info.hwndItem.is_null()
            || GetClientRect(hwnd, &mut bounds) == 0
        {
            return DefSubclassProc(hwnd, msg, wp, lp);
        }
        let mut paint = PAINTSTRUCT::default();
        let dc = if msg == WM_PAINT {
            BeginPaint(hwnd, &mut paint)
        } else {
            wp as HDC
        };
        let saved = SaveDC(dc);
        if saved != 0 {
            let p = theme::palette();
            let edit = info.rcItem;
            ExcludeClipRect(dc, edit.left, edit.top, edit.right, edit.bottom);
            let brush = GetStockObject(DC_BRUSH);
            SelectObject(dc, brush);
            SelectObject(dc, GetStockObject(DC_PEN));
            SetDCBrushColor(dc, color(p.surface));
            FillRect(dc, &bounds, brush);
            let focused = GetFocus() == info.hwndItem;
            SetDCPenColor(dc, color(if focused { p.accent } else { p.edge }));
            let dpi = GetDpiForWindow(hwnd).max(96) as i32;
            let diameter = 10 * dpi / 96;
            RoundRect(dc, 0, 0, bounds.right, bounds.bottom, diameter, diameter);
            let button = info.rcButton;
            let x = (button.left + button.right) / 2;
            let y = (button.top + button.bottom) / 2;
            let arm = (4 * dpi / 96).min((button.right - button.left) / 3);
            SetDCPenColor(
                dc,
                color(if IsWindowEnabled(hwnd) != 0 {
                    p.ink
                } else {
                    p.edge
                }),
            );
            for offset in 0..(dpi + 48) / 96 {
                let top = y - arm / 2 + offset;
                MoveToEx(dc, x - arm, top, std::ptr::null_mut());
                LineTo(dc, x, top + arm);
                LineTo(dc, x + arm + 1, top - 1);
            }
            RestoreDC(dc, saved);
        }
        if msg == WM_PAINT {
            EndPaint(hwnd, &paint);
        }
        0
    }
}
