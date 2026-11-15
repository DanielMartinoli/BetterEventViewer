//! The standard Windows dialogs: Open and Save (IFileDialog), Select Computer (the directory
//! object picker) and the Windows Security credential prompt. Each blocks until it is closed.

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, FileOpenDialog, FileSaveDialog, IFileDialog,
    SIGDN_FILESYSPATH,
};
use windows_core::{HSTRING, PWSTR};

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
        let clsid = if save { FileSaveDialog } else { FileOpenDialog };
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
    use windows_sys::Win32::Networking::ActiveDirectory::*;
    use windows_sys::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, DVASPECT_CONTENT, FORMATETC, STGMEDIUM, TYMED_HGLOBAL};
    use windows_sys::Win32::System::DataExchange::RegisterClipboardFormatW;
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    use windows_sys::Win32::System::Ole::ReleaseStgMedium;

    // windows-sys has the object picker's class, structures and flags, but no COM interfaces:
    // IDsObjectPicker (objsel.h) and IDataObject are called through their vtables.
    const IID_IDS_OBJECT_PICKER: windows_sys::core::GUID = windows_sys::core::GUID::from_u128(0x0C87E64E_3B7A_11D2_B9E0_00C04FD8DBF7);
    const INITIALIZE: usize = 3; // IDsObjectPicker::Initialize
    const INVOKE_DIALOG: usize = 4; // IDsObjectPicker::InvokeDialog
    const GET_DATA: usize = 3; // IDataObject::GetData
    unsafe {
        let mut picker: Raw = std::ptr::null_mut();
        let hr = CoCreateInstance(&CLSID_DsObjectPicker, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_IDS_OBJECT_PICKER, &mut picker);
        if hr < 0 {
            return Err(evtcore::wevt::system_message(hr as u32));
        }
        // Every scope except "this computer": the joined domain or workgroup, the forest, and
        // names typed for domains that are not listed. Filter: computers only.
        let mut scope: DSOP_SCOPE_INIT_INFO = std::mem::zeroed();
        scope.cbSize = size_of::<DSOP_SCOPE_INIT_INFO>() as u32;
        scope.flType = DSOP_SCOPE_TYPE_UPLEVEL_JOINED_DOMAIN
            | DSOP_SCOPE_TYPE_DOWNLEVEL_JOINED_DOMAIN
            | DSOP_SCOPE_TYPE_ENTERPRISE_DOMAIN
            | DSOP_SCOPE_TYPE_GLOBAL_CATALOG
            | DSOP_SCOPE_TYPE_EXTERNAL_UPLEVEL_DOMAIN
            | DSOP_SCOPE_TYPE_EXTERNAL_DOWNLEVEL_DOMAIN
            | DSOP_SCOPE_TYPE_WORKGROUP
            | DSOP_SCOPE_TYPE_USER_ENTERED_UPLEVEL_SCOPE
            | DSOP_SCOPE_TYPE_USER_ENTERED_DOWNLEVEL_SCOPE;
        scope.FilterFlags.Uplevel.flBothModes = DSOP_FILTER_COMPUTERS;
        scope.FilterFlags.flDownlevel = DSOP_DOWNLEVEL_FILTER_COMPUTERS;
        let mut init: DSOP_INIT_INFO = std::mem::zeroed();
        init.cbSize = size_of::<DSOP_INIT_INFO>() as u32;
        init.cDsScopeInfos = 1;
        init.aDsScopeInfos = &mut scope;
        let v = vtbl(picker);
        let initialize: unsafe extern "system" fn(Raw, *mut DSOP_INIT_INFO) -> i32 = std::mem::transmute(*v.add(INITIALIZE));
        let invoke: unsafe extern "system" fn(Raw, isize, *mut Raw) -> i32 = std::mem::transmute(*v.add(INVOKE_DIALOG));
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

        let mut format = FORMATETC {
            cfFormat: RegisterClipboardFormatW(CFSTR_DSOP_DS_SELECTION_LIST) as u16,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT,
            lindex: -1,
            tymed: TYMED_HGLOBAL as u32,
        };
        let mut medium: STGMEDIUM = std::mem::zeroed();
        let get_data: unsafe extern "system" fn(Raw, *mut FORMATETC, *mut STGMEDIUM) -> i32 =
            std::mem::transmute(*vtbl(data).add(GET_DATA));
        let hr = get_data(data, &mut format, &mut medium);
        let mut result = None;
        if hr >= 0 {
            let list = GlobalLock(medium.u.hGlobal) as *const DS_SELECTION_LIST;
            if !list.is_null() {
                let first = &(*list).aDsSelection[0];
                if (*list).cItems > 0 && !first.pwzName.is_null() {
                    let p = first.pwzName;
                    let n = (0..).take_while(|&i| *p.add(i) != 0).count();
                    result = Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)));
                }
                GlobalUnlock(medium.u.hGlobal);
            }
            ReleaseStgMedium(&mut medium);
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

/// Shows the Windows Security prompt for a user name and password, with a caption and a
/// message saying what they are for. `error` is the reason for asking again (for example
/// access denied), shown in the prompt; 0 for the first time. None when cancelled. Blocks:
/// run it through `rt::sta`.
pub fn prompt_credentials(owner: isize, caption: &str, message: &str, error: u32) -> Result<Option<Credentials>, String> {
    use windows_sys::Win32::Security::Credentials::*;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    let caption = evtcore::wevt::wz(caption);
    let message = evtcore::wevt::wz(message);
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
    if r == windows_sys::Win32::Foundation::ERROR_CANCELLED {
        return Ok(None);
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
