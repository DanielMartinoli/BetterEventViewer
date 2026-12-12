//! Window-level Win32: key state, DPI scale, the app's icon and the right-to-left frame.

fn key_down(vk: u16) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
    unsafe { GetKeyState(vk as i32) < 0 }
}

pub fn dpi_scale(hwnd: isize) -> f64 {
    let dpi = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd as _) };
    if dpi == 0 { 1.0 } else { dpi as f64 / 96.0 }
}

/// Mirrors the window's frame for a right-to-left language: the caption buttons move to the
/// left, as the content (FlowDirection) does.
pub fn mirror_window(hwnd: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongPtrW, SetWindowLongPtrW, WS_EX_LAYOUTRTL};
    unsafe {
        let style = GetWindowLongPtrW(hwnd as _, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd as _, GWL_EXSTYLE, style | WS_EX_LAYOUTRTL as isize);
    }
}

/// The first (large) icon of an executable; %SystemRoot% in the path is expanded.
/// The app's own icon (resource 1 of the executable), at the size Windows uses for windows.
pub fn app_icon() -> isize {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{IMAGE_ICON, LR_DEFAULTSIZE, LR_SHARED, LoadImageW};
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        // MAKEINTRESOURCE(1): a resource is named by its number in place of a string pointer.
        let resource = std::ptr::without_provenance::<u16>(1);
        LoadImageW(module, resource, IMAGE_ICON, 0, 0, LR_DEFAULTSIZE | LR_SHARED) as isize
    }
}

/// True while Ctrl is held down (for Ctrl+click and Ctrl+key handled in key events).
pub fn ctrl_down() -> bool {
    key_down(windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_CONTROL)
}

/// True while Shift is held down.
pub fn shift_down() -> bool {
    key_down(windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_SHIFT)
}

/// True while Alt is held down (AltGr also reports Ctrl as down).
pub fn alt_down() -> bool {
    key_down(windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_MENU)
}
