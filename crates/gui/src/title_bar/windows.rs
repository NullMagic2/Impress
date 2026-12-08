//! Retain the Win32 resizable frame and its system commands. Only the caption
//! area becomes client space, occupied by the Impress title strip.
use super::MainUi;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};
use wxdragon::prelude::*;

pub(super) fn install_chrome(ui: &MainUi) -> bool {
    let frame = ui.main_frame.get_handle() as HWND;
    let strip = ui.title_strip.get_handle() as HWND;
    unsafe {
        if SetWindowSubclass(strip, Some(strip_proc), 1, frame as usize) == 0 {
            return false;
        }
        if SetWindowSubclass(frame, Some(frame_proc), 1, 0) == 0 {
            RemoveWindowSubclass(strip, Some(strip_proc), 1);
            return false;
        }
        SetWindowPos(
            frame,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    true
}

unsafe extern "system" fn frame_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        if msg == WM_NCCALCSIZE {
            // For either form of NCCALCSIZE the first RECT is the proposed window.
            let rect = lp as *mut RECT;
            let (left, top) = ((*rect).left, (*rect).top);
            DefSubclassProc(hwnd, msg, wp, lp);
            let border = ((*rect).left - left).max(0);
            (*rect).top = top + border;
            return 0;
        }
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(frame_proc), id);
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}

unsafe extern "system" fn strip_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    frame: usize,
) -> LRESULT {
    unsafe {
        let caption_message = match msg {
            WM_LBUTTONDOWN => WM_NCLBUTTONDOWN,
            WM_LBUTTONDBLCLK => WM_NCLBUTTONDBLCLK,
            WM_RBUTTONUP => WM_NCRBUTTONUP,
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(strip_proc), id);
                return DefSubclassProc(hwnd, msg, wp, lp);
            }
            _ => return DefSubclassProc(hwnd, msg, wp, lp),
        };
        SendMessageW(
            frame as HWND,
            caption_message,
            HTCAPTION as usize,
            GetMessagePos() as LPARAM,
        )
    }
}
