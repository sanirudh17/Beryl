// SPDX-License-Identifier: AGPL-3.0-only
//! Keeps the glass live when Beryl loses focus (user request, 2026-12-09).
//!
//! Windows draws a system backdrop (Acrylic) only while the window is active; when focus moves
//! elsewhere it swaps in a flat, see-through fallback, so clicking the taskbar made the whole
//! window look washed out. As in Glint, the window answers WM_NCACTIVATE as if it were still
//! active whenever it is visible and not minimized, so DWM keeps the material. A minimized or
//! hidden window deactivates normally, so restoring it samples a fresh backdrop.

#[cfg(windows)]
pub fn keep_backdrop_active(window: &tauri::WebviewWindow) {
    use windows::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        UI::{
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::{IsIconic, IsWindowVisible},
        },
    };
    const WM_NCACTIVATE: u32 = 0x0086;
    const SUBCLASS_ID: usize = 0x6265_7279; // "bery"

    unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, _data: usize) -> LRESULT {
        if message == WM_NCACTIVATE {
            // SAFETY: plain window-state queries on the window this procedure belongs to.
            let shown = unsafe { IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() };
            let wparam = if shown { WPARAM(1) } else { wparam };
            // SAFETY: forwarding to the next procedure in the chain, as subclassing requires.
            return unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
        }
        // SAFETY: as above.
        unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
    }

    let Ok(raw) = window.hwnd() else { return };
    let hwnd = HWND(raw.0 as _);
    // SAFETY: the window lives for the app's lifetime and the procedure holds no state.
    if !unsafe { SetWindowSubclass(hwnd, Some(procedure), SUBCLASS_ID, 0) }.as_bool() {
        tracing::warn!("could not keep the window backdrop active");
    }
}

#[cfg(not(windows))]
pub fn keep_backdrop_active(_: &tauri::WebviewWindow) {}
