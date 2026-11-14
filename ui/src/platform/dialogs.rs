//! The standard Windows dialogs: Open and Save (IFileDialog), Select Computer (the directory
//! object picker) and the Windows Security credential prompt. Each blocks until it is closed.

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, IFileDialog, SIGDN_FILESYSPATH,
};
use windows_core::{GUID, HSTRING, PWSTR};

const CLSID_FILE_OPEN_DIALOG: GUID = GUID::from_u128(0xDC1C5A9C_E88A_4DDE_A5A1_60F82A20AEF7);
const CLSID_FILE_SAVE_DIALOG: GUID = GUID::from_u128(0xC0B4E2F3_BA21_4773_8DBA_335EC946EB8B);

pub struct Filter {
    pub label: String,
    pub pattern: String,
}

pub fn filter(label: &str, pattern: &str) -> Filter {
    Filter { label: label.into(), pattern: pattern.into() }
}

/// The standard Open / Save As dialog. Returns the chosen path and the chosen file type (0-based index into `filters`).
pub fn pick_file_typed(
    owner: isize,
    save: bool,
    title: &str,
    filters: &[Filter],
    default_ext: &str,
    file_name: &str,
) -> Option<(String, usize)> {
    unsafe {
        let clsid = if save { CLSID_FILE_SAVE_DIALOG } else { CLSID_FILE_OPEN_DIALOG };
        let dialog: IFileDialog = CoCreateInstance(&clsid, None, CLSCTX_INPROC_SERVER).ok()?;
        let options = dialog.GetOptions().ok()?;
        let extra = if save { FOS_OVERWRITEPROMPT | FOS_PATHMUSTEXIST } else { FOS_FILEMUSTEXIST | FOS_PATHMUSTEXIST };
        let _ = dialog.SetOptions(options | extra | FOS_FORCEFILESYSTEM);
        let title = HSTRING::from(title);
        let _ = dialog.SetTitle(&title);

        let strings: Vec<(HSTRING, HSTRING)> =
            filters.iter().map(|f| (HSTRING::from(f.label.as_str()), HSTRING::from(f.pattern.as_str()))).collect();
        let specs: Vec<COMDLG_FILTERSPEC> = strings
            .iter()
            .map(|(l, p)| COMDLG_FILTERSPEC { pszName: PWSTR(l.as_ptr() as *mut _), pszSpec: PWSTR(p.as_ptr() as *mut _) })
            .collect();
        if !specs.is_empty() {
            let _ = dialog.SetFileTypes(&specs);
        }
        let ext = HSTRING::from(default_ext.trim_start_matches('.'));
        if !default_ext.is_empty() {
            let _ = dialog.SetDefaultExtension(&ext);
        }
        let name = HSTRING::from(file_name);
        if !file_name.is_empty() {
            let _ = dialog.SetFileName(&name);
        }

        dialog.Show(Some(owner as HWND)).ok()?;
        let item = dialog.GetResult().ok()?;
        let path = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as *const _));
        let index = dialog.GetFileTypeIndex().map(|i| i.saturating_sub(1) as usize).unwrap_or(0);
        s.map(|s| (s, index))
    }
}

#[repr(C)]
struct ScopeInitInfo {
    size: u32,
    ty: u32,
    scope: u32,
    uplevel_both: u32,
    uplevel_mixed: u32,
    uplevel_native: u32,
    downlevel: u32,
    dc_name: *const u16,
    ads_path: *const u16,
    result: i32,
}

#[repr(C)]
struct InitInfo {
    size: u32,
    target_computer: *const u16,
    scope_count: u32,
    scopes: *mut ScopeInitInfo,
    options: u32,
    attribute_count: u32,
    attribute_names: *const *const u16,
}

#[repr(C)]
struct FormatEtc {
    format: u16,
    target_device: *mut core::ffi::c_void,
    aspect: u32,
    index: i32,
    tymed: u32,
}

#[repr(C)]
struct StgMedium {
    tymed: u32,
    handle: *mut core::ffi::c_void,
    unknown_for_release: *mut core::ffi::c_void,
}

#[repr(C)]
struct Selection {
    name: *const u16,
    ads_path: *const u16,
    class: *const u16,
    upn: *const u16,
    attributes: *mut core::ffi::c_void,
    scope_type: u32,
}

#[repr(C)]
struct SelectionList {
    count: u32,
    attribute_count: u32,
    first: Selection,
}

type Raw = *mut core::ffi::c_void;

unsafe fn vtbl(p: Raw) -> *const *const core::ffi::c_void {
    unsafe { *(p as *const *const *const core::ffi::c_void) }
}

unsafe fn release(p: Raw) {
    unsafe {
        let f: unsafe extern "system" fn(Raw) -> u32 = std::mem::transmute(*vtbl(p).add(2));
        f(p);
    }
}

/// Shows the standard Select Computer dialog and returns the chosen name, or None if cancelled.
pub fn pick_computer(owner: isize) -> Result<Option<String>, String> {
    use windows_sys::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows_sys::Win32::System::DataExchange::RegisterClipboardFormatW;
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    use windows_sys::Win32::System::Ole::ReleaseStgMedium;

    let clsid = windows_sys::core::GUID::from_u128(0x17D6CCD8_3B7B_11D2_B9E0_00C04FD8DBF7);
    let iid = windows_sys::core::GUID::from_u128(0x0C87E64E_3B7A_11D2_B9E0_00C04FD8DBF7);
    unsafe {
        let mut picker: Raw = std::ptr::null_mut();
        let hr = CoCreateInstance(&clsid, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &iid, &mut picker);
        if hr < 0 {
            return Err(evtcore::wevt::system_message(hr as u32));
        }
        // Every scope except "this computer": the joined domain or workgroup, the forest, and
        // names typed for domains that are not listed. Filter: computers only.
        let mut scope = ScopeInitInfo {
            size: size_of::<ScopeInitInfo>() as u32,
            ty: 0x002 | 0x004 | 0x008 | 0x010 | 0x020 | 0x040 | 0x080 | 0x100 | 0x200,
            scope: 0,
            uplevel_both: 0x800,
            uplevel_mixed: 0,
            uplevel_native: 0,
            downlevel: 0x8000_0008,
            dc_name: std::ptr::null(),
            ads_path: std::ptr::null(),
            result: 0,
        };
        let mut init = InitInfo {
            size: size_of::<InitInfo>() as u32,
            target_computer: std::ptr::null(),
            scope_count: 1,
            scopes: &mut scope,
            options: 0,
            attribute_count: 0,
            attribute_names: std::ptr::null(),
        };
        let v = vtbl(picker);
        let initialize: unsafe extern "system" fn(Raw, *mut InitInfo) -> i32 = std::mem::transmute(*v.add(3));
        let invoke: unsafe extern "system" fn(Raw, isize, *mut Raw) -> i32 = std::mem::transmute(*v.add(4));
        let hr = initialize(picker, &mut init);
        if hr < 0 {
            release(picker);
            return Err(evtcore::wevt::system_message(hr as u32));
        }
        let mut data: Raw = std::ptr::null_mut();
        let hr = invoke(picker, owner, &mut data);
        release(picker);
        if hr < 0 {
            return Err(evtcore::wevt::system_message(hr as u32));
        }
        if hr != 0 || data.is_null() {
            return Ok(None); // S_FALSE: cancelled
        }

        let name: Vec<u16> = "CFSTR_DSOP_DS_SELECTION_LIST".encode_utf16().chain(Some(0)).collect();
        let mut format = FormatEtc {
            format: RegisterClipboardFormatW(name.as_ptr()) as u16,
            target_device: std::ptr::null_mut(),
            aspect: 1,
            index: -1,
            tymed: 1,
        };
        let mut medium = StgMedium { tymed: 0, handle: std::ptr::null_mut(), unknown_for_release: std::ptr::null_mut() };
        let get_data: unsafe extern "system" fn(Raw, *mut FormatEtc, *mut StgMedium) -> i32 = std::mem::transmute(*vtbl(data).add(3));
        let hr = get_data(data, &mut format, &mut medium);
        let mut result = None;
        if hr >= 0 {
            let list = GlobalLock(medium.handle) as *const SelectionList;
            if !list.is_null() {
                if (*list).count > 0 && !(*list).first.name.is_null() {
                    let p = (*list).first.name;
                    let mut n = 0;
                    while *p.add(n) != 0 {
                        n += 1;
                    }
                    result = Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)));
                }
                GlobalUnlock(medium.handle);
            }
            ReleaseStgMedium(&mut medium as *mut StgMedium as *mut _);
        }
        release(data);
        Ok(result)
    }
}

/// A user name, domain and password from the credential prompt. The password is wiped from
/// memory when this is dropped.
pub struct Credentials {
    pub user: String,
    pub domain: String,
    pub password: String,
}

impl Drop for Credentials {
    fn drop(&mut self) {
        // SAFETY: zero bytes keep the string valid UTF-8.
        unsafe { std::ptr::write_bytes(self.password.as_mut_vec().as_mut_ptr(), 0, self.password.len()) };
    }
}

/// Shows the Windows Security prompt for a user name and password to connect to `computer`.
/// `error` is the reason for asking again (for example access denied), shown in the prompt;
/// 0 for the first time. None when cancelled. Blocks: run it through `rt::sta`.
pub fn prompt_credentials(owner: isize, computer: &str, error: u32) -> Result<Option<Credentials>, String> {
    use windows_sys::Win32::Security::Credentials::*;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    let caption = evtcore::wevt::wz(&tr!("credentials.caption", computer = computer));
    let message = evtcore::wevt::wz(&tr!("credentials.message", computer = computer));
    let info = CREDUI_INFOW {
        cbSize: size_of::<CREDUI_INFOW>() as u32,
        hwndParent: owner as _,
        pszMessageText: message.as_ptr(),
        pszCaptionText: caption.as_ptr(),
        hbmBanner: std::ptr::null_mut(),
    };
    let mut package = 0u32;
    let mut out: *mut core::ffi::c_void = std::ptr::null_mut();
    let mut out_size = 0u32;
    let r = unsafe {
        CredUIPromptForWindowsCredentialsW(
            &info,
            error,
            &mut package,
            std::ptr::null(),
            0,
            &mut out,
            &mut out_size,
            std::ptr::null_mut(),
            CREDUIWIN_GENERIC,
        )
    };
    if r == 1223 {
        return Ok(None); // ERROR_CANCELLED
    }
    if r != 0 {
        return Err(evtcore::wevt::system_message(r));
    }
    let mut user = [0u16; 514];
    let mut domain = [0u16; 338];
    let mut password = [0u16; 514];
    let (mut nu, mut nd, mut np) = (user.len() as u32, domain.len() as u32, password.len() as u32);
    let ok = unsafe {
        CredUnPackAuthenticationBufferW(
            CRED_PACK_PROTECTED_CREDENTIALS,
            out,
            out_size,
            user.as_mut_ptr(),
            &mut nu,
            domain.as_mut_ptr(),
            &mut nd,
            password.as_mut_ptr(),
            &mut np,
        )
    } != 0;
    unsafe {
        std::ptr::write_bytes(out as *mut u8, 0, out_size as usize);
        CoTaskMemFree(out);
    }
    let result = if ok {
        let full = evtcore::wevt::from_wide(&user);
        let mut dom = evtcore::wevt::from_wide(&domain);
        let mut name = full.clone();
        if dom.is_empty() {
            // "DOMAIN\user" or "user@domain"; a UPN is passed as the user name as it is.
            let w = evtcore::wevt::wz(&full);
            let mut u = [0u16; 514];
            let mut d = [0u16; 338];
            if unsafe { CredUIParseUserNameW(w.as_ptr(), u.as_mut_ptr(), u.len() as u32, d.as_mut_ptr(), d.len() as u32) } == 0
                && !full.contains('@')
            {
                name = evtcore::wevt::from_wide(&u);
                dom = evtcore::wevt::from_wide(&d);
            }
        }
        Ok(Some(Credentials { user: name, domain: dom, password: evtcore::wevt::from_wide(&password) }))
    } else {
        Err(evtcore::wevt::Error::last().to_string())
    };
    password.fill(0);
    result
}
