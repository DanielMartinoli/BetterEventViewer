//! Accessibility helpers.
//!
//! Most of what assistive technology needs is declared in the XAML markup (names, help text,
//! heading levels, which glyphs are decoration). This module covers what has to happen in
//! code: names that change at run time, announcements for screen readers, and the system's
//! text size.
//!
//! The projection has no `Microsoft.UI.Xaml.Automation` namespace, so the two static
//! interfaces and the peer interface used here are declared by hand: their IIDs and method
//! slots are those of Microsoft.UI.Xaml.winmd (Windows App SDK 2), called through the vtable.

use std::cell::RefCell;
use std::ffi::c_void;

use windows_core::{HRESULT, HSTRING, IInspectable_Vtbl, Interface, RuntimeName};
use winui3::Microsoft::UI::Xaml::{DependencyObject, UIElement};

/// A WinRT interface known only by its IID: methods are called by slot.
#[repr(C)]
pub struct Slots {
    base: IInspectable_Vtbl,
}

windows_core::imp::define_interface!(IAutomationPropertiesStatics, Slots, 0xb1e3e0f3_112f_5966_87dc_7862d4ad50e5);
windows_core::imp::define_interface!(IFrameworkElementAutomationPeerStatics, Slots, 0x081f6fbe_6500_528a_a506_f5a4d41ddf6c);
windows_core::imp::define_interface!(IAutomationPeer, Slots, 0xe51d3e4e_34f0_568c_999f_6277e2afe6d7);

struct AutomationProperties;
impl RuntimeName for AutomationProperties {
    const NAME: &'static str = "Microsoft.UI.Xaml.Automation.AutomationProperties";
}

struct FrameworkElementAutomationPeer;
impl RuntimeName for FrameworkElementAutomationPeer {
    const NAME: &'static str = "Microsoft.UI.Xaml.Automation.Peers.FrameworkElementAutomationPeer";
}

// Vtable slots (IUnknown 0-2, IInspectable 3-5, then the interface's methods in order).
const SET_NAME: usize = 32;
const CREATE_PEER_FOR_ELEMENT: usize = 7;
const RAISE_NOTIFICATION_EVENT: usize = 57;

thread_local! {
    static PROPERTIES: RefCell<Option<Option<IAutomationPropertiesStatics>>> = const { RefCell::new(None) };
    static PEERS: RefCell<Option<Option<IFrameworkElementAutomationPeerStatics>>> = const { RefCell::new(None) };
}

unsafe fn slot(this: *mut c_void, index: usize) -> *const c_void {
    unsafe { *(*(this as *const *const *const c_void)).add(index) }
}

fn properties() -> Option<IAutomationPropertiesStatics> {
    PROPERTIES.with(|p| {
        p.borrow_mut()
            .get_or_insert_with(|| {
                windows_core::factory::<AutomationProperties, IAutomationPropertiesStatics>()
                    .inspect_err(|e| crate::log(&format!("AutomationProperties factory: {e:?}")))
                    .ok()
            })
            .clone()
    })
}

/// Calls one of the `Set…(DependencyObject, String)` statics of AutomationProperties.
fn set_string(element: &impl Interface, index: usize, value: &str) {
    let (Some(statics), Ok(target)) = (properties(), element.cast::<DependencyObject>()) else { return };
    let value = HSTRING::from(value);
    type Setter = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> HRESULT;
    unsafe {
        let f: Setter = std::mem::transmute(slot(statics.as_raw(), index));
        let _ = f(statics.as_raw(), target.as_raw(), std::mem::transmute_copy(&value));
    }
}

/// The name a screen reader says for an element (AutomationProperties.Name).
pub fn set_name(element: &impl Interface, name: &str) {
    set_string(element, SET_NAME, name);
}

/// Has screen readers say `text` (a UI Automation notification from `element`). A newer
/// announcement with the same `activity` replaces one that has not been spoken yet, so
/// progress text does not queue up; `important` ones are spoken even while the user types.
pub fn announce(element: &impl Interface, text: &str, activity: &str, important: bool) {
    if text.trim().is_empty() {
        return;
    }
    let statics = PEERS.with(|p| {
        p.borrow_mut()
            .get_or_insert_with(|| {
                windows_core::factory::<FrameworkElementAutomationPeer, IFrameworkElementAutomationPeerStatics>()
                    .inspect_err(|e| crate::log(&format!("AutomationPeer factory: {e:?}")))
                    .ok()
            })
            .clone()
    });
    let (Some(statics), Ok(target)) = (statics, element.cast::<UIElement>()) else { return };
    type CreatePeer = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;
    type Raise = unsafe extern "system" fn(*mut c_void, i32, i32, *mut c_void, *mut c_void) -> HRESULT;
    // AutomationNotificationKind.ActionCompleted; AutomationNotificationProcessing
    // .ImportantMostRecent or .MostRecent.
    const ACTION_COMPLETED: i32 = 2;
    const IMPORTANT_MOST_RECENT: i32 = 1;
    const MOST_RECENT: i32 = 3;
    unsafe {
        let create: CreatePeer = std::mem::transmute(slot(statics.as_raw(), CREATE_PEER_FOR_ELEMENT));
        let mut raw = std::ptr::null_mut();
        let hr = create(statics.as_raw(), target.as_raw(), &mut raw);
        if hr.is_err() || raw.is_null() {
            crate::log(&format!("CreatePeerForElement: {hr:?}"));
            return;
        }
        let Ok(peer) = windows_core::IUnknown::from_raw(raw).cast::<IAutomationPeer>() else { return };
        let (text, activity) = (HSTRING::from(text), HSTRING::from(activity));
        let raise: Raise = std::mem::transmute(slot(peer.as_raw(), RAISE_NOTIFICATION_EVENT));
        let hr = raise(
            peer.as_raw(),
            ACTION_COMPLETED,
            if important { IMPORTANT_MOST_RECENT } else { MOST_RECENT },
            std::mem::transmute_copy(&text),
            std::mem::transmute_copy(&activity),
        );
        if hr.is_err() {
            crate::log(&format!("RaiseNotificationEvent: {hr:?}"));
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Text size
// ---------------------------------------------------------------------------------------------

thread_local! {
    static UI_SETTINGS: RefCell<Option<windows::UI::ViewManagement::UISettings>> = const { RefCell::new(None) };
}

fn ui_settings() -> Option<windows::UI::ViewManagement::UISettings> {
    UI_SETTINGS.with(|s| {
        let mut s = s.borrow_mut();
        if s.is_none() {
            *s = windows::UI::ViewManagement::UISettings::new().ok();
        }
        s.clone()
    })
}

/// Settings > Accessibility > Text size, as a factor from 1.0 to 2.25. Text scales by
/// itself; this is for the fixed sizes around it (row heights, column widths).
pub fn text_scale() -> f64 {
    ui_settings().and_then(|s| s.TextScaleFactor().ok()).filter(|f| f.is_finite()).unwrap_or(1.0).clamp(1.0, 2.25)
}

/// Calls `changed` (on some thread) when the text size setting changes.
pub fn on_text_scale_changed(changed: impl Fn() + Send + 'static) {
    if let Some(s) = ui_settings() {
        crate::rt::keep(s.TextScaleFactorChanged(move |_, _| {
            changed();
            Ok(())
        }));
    }
}
