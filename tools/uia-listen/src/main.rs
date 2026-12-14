//! Prints the UI Automation notifications a window raises: what a screen reader would
//! announce. BetterEventViewer raises one whenever something changes away from the keyboard
//! focus (see `Main::announce` and ui/src/a11y.rs); this is how to check that it does.
//!
//! Usage: uia-listen <window handle> <seconds>
//!
//! ```powershell
//! $p = Get-Process -Id (Get-Content target\ui-test.pid)
//! Start-Process tools\uia-listen\target\debug\uia-listen.exe -ArgumentList $p.MainWindowHandle, 20 `
//!     -RedirectStandardOutput target\announcements.txt -WindowStyle Hidden
//! # ...drive the app with tools\ui-test, then read target\announcements.txt
//! ```

use windows::core::*;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;

#[implement(IUIAutomationNotificationEventHandler)]
struct Handler;

impl IUIAutomationNotificationEventHandler_Impl for Handler_Impl {
    fn HandleNotificationEvent(
        &self,
        _sender: Ref<IUIAutomationElement>,
        kind: NotificationKind,
        processing: NotificationProcessing,
        text: &BSTR,
        activity: &BSTR,
    ) -> Result<()> {
        println!("NOTIFY kind={} processing={} [{}] {}", kind.0, processing.0, activity.display(), text.display());
        Ok(())
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        eprintln!("usage: uia-listen <window handle> <seconds>");
        std::process::exit(2);
    }
    let hwnd: isize = args[1].parse().expect("the window handle, as a number");
    let seconds: u64 = args[2].parse().expect("how long to listen, in seconds");
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let automation: IUIAutomation5 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        let element = automation.ElementFromHandle(HWND(hwnd as *mut _))?;
        let handler: IUIAutomationNotificationEventHandler = Handler.into();
        automation.AddNotificationEventHandler(&element, TreeScope_Subtree, None, &handler)?;
        println!("listening");
        std::thread::sleep(std::time::Duration::from_secs(seconds));
    }
    Ok(())
}
