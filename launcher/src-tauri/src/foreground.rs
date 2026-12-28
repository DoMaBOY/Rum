//! Checks whether a window belonging to this launcher process currently holds OS focus.

#[cfg(windows)]
pub fn is_ours() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return false;
    }
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&raw mut pid));
    }
    pid == std::process::id()
}

#[cfg(not(windows))]
pub fn is_ours() -> bool {
    false
}