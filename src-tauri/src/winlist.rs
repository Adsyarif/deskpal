//! Top-level desktop windows (physical screen px, z-order) used as snap targets.

use deskpal_core::snap::Rect;

// shortcut: snapped characters don't follow moving windows, add a WinEvent hook when users ask
#[cfg(windows)]
pub fn visible_windows(exclude: isize) -> Vec<Rect> {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Dwm::{
        DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowLongW, GetWindowRect, GetWindowTextLengthW, IsIconic,
        IsWindowVisible, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
    };

    struct Ctx {
        exclude: isize,
        out: Vec<Rect>,
    }

    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam is the `&mut Ctx` passed to EnumWindows below, alive for the call.
        let ctx = unsafe { &mut *(lparam as *mut Ctx) };
        if hwnd as isize == ctx.exclude {
            return 1;
        }
        // SAFETY: hwnd comes from EnumWindows; out-pointers are valid locals of the right size.
        unsafe {
            if IsWindowVisible(hwnd) == 0
                || IsIconic(hwnd) != 0
                || GetWindowTextLengthW(hwnd) == 0
                || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0
            {
                return 1;
            }
            let mut cloaked: u32 = 0;
            let hr = DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED as u32,
                &mut cloaked as *mut u32 as *mut c_void,
                size_of::<u32>() as u32,
            );
            if hr == 0 && cloaked != 0 {
                return 1;
            }
            let mut r = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            // Extended frame bounds exclude the invisible resize border; fall back to the raw rect.
            let hr = DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                &mut r as *mut RECT as *mut c_void,
                size_of::<RECT>() as u32,
            );
            if hr != 0 && GetWindowRect(hwnd, &mut r) == 0 {
                return 1;
            }
            if r.right > r.left && r.bottom > r.top {
                ctx.out.push(Rect {
                    x: r.left as f64,
                    y: r.top as f64,
                    w: (r.right - r.left) as f64,
                    h: (r.bottom - r.top) as f64,
                });
            }
        }
        1
    }

    let mut ctx = Ctx {
        exclude,
        out: Vec::new(),
    };
    // SAFETY: `each` matches WNDENUMPROC and ctx outlives the synchronous EnumWindows call.
    unsafe { EnumWindows(Some(each), &mut ctx as *mut Ctx as LPARAM) };
    ctx.out
}

// shortcut: no window snapping off Windows yet (macOS: CGWindowListCopyWindowInfo).
#[cfg(not(windows))]
pub fn visible_windows(_exclude: isize) -> Vec<Rect> {
    Vec::new()
}
