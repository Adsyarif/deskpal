//! Seconds since the last keyboard/mouse input (system-wide).

#[cfg(windows)]
pub fn idle_seconds() -> u64 {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: `info` is a valid, correctly sized LASTINPUTINFO.
    if unsafe { GetLastInputInfo(&mut info) } == 0 {
        return 0;
    }
    // Both are u32 millisecond tick counts; wrapping_sub survives the 49-day rollover.
    (unsafe { GetTickCount() }.wrapping_sub(info.dwTime) / 1000) as u64
}

// shortcut: no idle detection off Windows yet (macOS: CGEventSourceSecondsSinceLastEventType).
#[cfg(not(windows))]
pub fn idle_seconds() -> u64 {
    0
}
