//! The process and the shell: elevation, package identity, the clipboard, and opening URLs.

use windows_core::HSTRING;

pub fn is_elevated() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut e = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut len = 0u32;
        let ok = GetTokenInformation(token, TokenElevation, &mut e as *mut _ as *mut _, size_of::<TOKEN_ELEVATION>() as u32, &mut len);
        CloseHandle(token);
        ok != 0 && e.TokenIsElevated != 0
    }
}

/// The command the MSIX package registers (an app execution alias): it starts the app with its
/// package identity, from a command prompt too.
pub const EXECUTION_ALIAS: &str = "BetterEventViewer.exe";

/// True when the app runs from its installed MSIX package (it has package identity).
pub fn is_packaged() -> bool {
    use windows_sys::Win32::Foundation::{APPMODEL_ERROR_NO_PACKAGE, ERROR_INSUFFICIENT_BUFFER};
    use windows_sys::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
    let mut len = 0u32;
    let r = unsafe { GetCurrentPackageFullName(&mut len, std::ptr::null_mut()) };
    r != APPMODEL_ERROR_NO_PACKAGE && (r == ERROR_INSUFFICIENT_BUFFER || r == 0)
}

/// The package family name (`Name_PublisherHash`) when the app runs from its package.
pub fn package_family_name() -> Option<String> {
    use windows_sys::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
    use windows_sys::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName;
    let mut len = 0u32;
    if unsafe { GetCurrentPackageFamilyName(&mut len, std::ptr::null_mut()) } != ERROR_INSUFFICIENT_BUFFER {
        return None;
    }
    let mut buf = vec![0u16; len as usize];
    (unsafe { GetCurrentPackageFamilyName(&mut len, buf.as_mut_ptr()) } == 0).then(|| evtcore::wevt::from_wide(&buf))
}

/// Starts this program again through the UAC prompt. False if the prompt was declined.
pub fn restart_elevated() -> bool {
    use windows_sys::Win32::UI::Shell::{SHELLEXECUTEINFOW, ShellExecuteExW};
    // A packaged app is started through its alias: starting the executable in the package
    // folder directly would run it without its package. The alias in the package family's own
    // folder is this package's; the shared one belongs to whichever package took the name
    // first (the Store's app and a Dev build have the same alias).
    let alias = package_family_name().zip(std::env::var_os("LOCALAPPDATA")).and_then(|(family, local)| {
        let aliases = std::path::PathBuf::from(local).join(r"Microsoft\WindowsApps");
        [aliases.join(family).join(EXECUTION_ALIAS), aliases.join(EXECUTION_ALIAS)].into_iter().find(|p| p.exists())
    });
    let exe = match alias {
        Some(a) => a.to_string_lossy().into_owned(),
        None => std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
    };
    let exe = evtcore::wevt::wz(&exe);
    let verb = evtcore::wevt::wz("runas");
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.lpVerb = verb.as_ptr();
        info.lpFile = exe.as_ptr();
        info.nShow = 1;
        ShellExecuteExW(&mut info) != 0
    }
}

pub fn copy_text(text: &str) {
    use windows::ApplicationModel::DataTransfer::{Clipboard, DataPackage};
    if let Ok(package) = DataPackage::new() {
        let _ = package.SetText(&HSTRING::from(text));
        let _ = Clipboard::SetContent(&package);
    }
}

/// Opens a URL or file with its default program.
pub fn open_url(url: &str) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let (verb, target) = (evtcore::wevt::wz("open"), evtcore::wevt::wz(url));
    unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), target.as_ptr(), std::ptr::null(), std::ptr::null(), 1) };
}

/// The name of the app that handles a URI scheme ("Copilot" for ms-copilot), if any.
pub fn protocol_handler(scheme: &str) -> Option<String> {
    use windows_sys::Win32::UI::Shell::{ASSOCF_IS_PROTOCOL, ASSOCSTR_FRIENDLYAPPNAME, AssocQueryStringW};
    let s = evtcore::wevt::wz(scheme);
    let mut buf = [0u16; 512];
    let mut n = buf.len() as u32;
    let hr =
        unsafe { AssocQueryStringW(ASSOCF_IS_PROTOCOL, ASSOCSTR_FRIENDLYAPPNAME, s.as_ptr(), std::ptr::null(), buf.as_mut_ptr(), &mut n) };
    (hr == 0).then(|| evtcore::wevt::from_wide(&buf)).filter(|s| !s.is_empty())
}
