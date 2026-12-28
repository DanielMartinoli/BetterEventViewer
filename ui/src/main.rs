//! BetterEventViewer: a fast, modern event log viewer for Windows, written entirely in Rust.
//!
//! The UI is WinUI 3 (Windows App SDK) through the `winio-winui3` projection and the `windows`
//! crates; the event log work is done by the `evtcore` engine in ../core.

#![windows_subsystem = "windows"]

#[macro_use]
mod strings;

mod a11y;
mod ai;
mod ai_trial;
mod cmdline;
mod commands;
mod compact;
mod details;
mod dialogs;
mod header;
mod history;
mod nav;
mod overview;
mod platform;
mod rt;
mod settings;
mod subscriptions;
mod table;
mod visual;
mod vlist;
mod window;
mod xaml;
mod xml_view;

use std::cell::RefCell;
use std::ffi::c_void;
use std::io::Write;

use windows::Foundation::Uri;
use windows::UI::Xaml::Interop::TypeName;
use windows::Win32::System::WinRT::{RO_INIT_SINGLETHREADED, RoInitialize};
use windows_core::{Array, HRESULT, HSTRING, Interface, Ref, Result, RuntimeName, implement};
use winui3::Microsoft::UI::Xaml::Controls::XamlControlsResources;
use winui3::Microsoft::UI::Xaml::Markup::{IXamlMetadataProvider, IXamlMetadataProvider_Impl, IXamlType, XmlnsDefinition};
use winui3::Microsoft::UI::Xaml::XamlTypeInfo::XamlControlsXamlMetaDataProvider;
use winui3::Microsoft::UI::Xaml::{
    Application, ApplicationInitializationCallback, IApplicationOverrides, IApplicationOverrides_Impl, LaunchActivatedEventArgs,
    ResourceDictionary,
};
use winui3::{PackageDependency, WindowsAppSDKVersion};

use crate::rt::Slots;

/// Unhandled errors are written here (%TEMP%\BetterEventViewer.log).
pub fn log(message: &str) {
    let path = std::env::temp_dir().join("BetterEventViewer.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{message}");
    }
}

#[implement(IApplicationOverrides, IXamlMetadataProvider)]
struct App {
    provider: XamlControlsXamlMetaDataProvider,
}

thread_local! {
    static WINDOW: RefCell<Option<std::rc::Rc<window::Main>>> = const { RefCell::new(None) };
}

impl IApplicationOverrides_Impl for App_Impl {
    fn OnLaunched(&self, _: Ref<LaunchActivatedEventArgs>) -> Result<()> {
        let app = Application::Current()?;
        let merged = app.Resources()?.MergedDictionaries()?;
        merged.Append(&XamlControlsResources::new()?)?;
        // WinUI's compact density: mouse-and-keyboard sizing for text boxes, lists and menus.
        let compact = ResourceDictionary::new()?;
        compact.SetSource(&Uri::CreateUri(&HSTRING::from("ms-appx:///Microsoft.UI.Xaml/DensityStyles/Compact.xaml"))?)?;
        merged.Append(&compact)?;
        let ours: ResourceDictionary = xaml::load(window::app_resources())?;
        merged.Append(&ours)?;

        rt::init();
        let main = window::Main::create().inspect_err(|e| log(&format!("Startup failed: {e:?}")))?;
        WINDOW.with(|w| *w.borrow_mut() = Some(main));
        Ok(())
    }
}

impl IXamlMetadataProvider_Impl for App_Impl {
    fn GetXamlType(&self, ty: &TypeName) -> Result<IXamlType> {
        self.provider.GetXamlType(ty)
    }
    fn GetXamlTypeByFullName(&self, name: &HSTRING) -> Result<IXamlType> {
        self.provider.GetXamlTypeByFullName(name)
    }
    fn GetXmlnsDefinitions(&self) -> Result<Array<XmlnsDefinition>> {
        self.provider.GetXmlnsDefinitions()
    }
}

// XAML's optional changes (Microsoft.UI.Xaml.Settings.XamlOptionalChanges, Windows App SDK 2.3.1
// and later): faster ways of doing things that an app opts in to, before XAML starts. The
// projection has no Microsoft.UI.Xaml.Settings, so its statics are called through the vtable:
// IXamlOptionalChangesStatics, IID edb65323-1884-51c9-8b79-719554de4dd9, slot 6 EnableChange
// (Microsoft.UI.Xaml.winmd, tools/winmd-interface.ps1).
windows_core::imp::define_interface!(IXamlOptionalChangesStatics, Slots, 0xedb65323_1884_51c9_8b79_719554de4dd9);
const ENABLE_CHANGE: usize = 6;

struct XamlOptionalChanges;
impl RuntimeName for XamlOptionalChanges {
    const NAME: &'static str = "Microsoft.UI.Xaml.Settings.XamlOptionalChanges";
}

/// The changes the app opts in to, by their XamlChangeId (Microsoft.UI.Xaml.winmd). A change is
/// kept only if it is measurably faster and changes nothing that can be seen or tested.
/// OptimizeApplyStyles: about 4% less UI-thread time to the first frame, and 2% to the Filter
/// dialog shown again (measured with Windows App SDK 2.7.2; 2.7.0 fixed its bugs with dialogs'
/// entrance animations and menus' tooltips, so the app needs 2.7 or later).
/// DefaultStyleOptimizations (60995620), IconNoGridOptimization (61276805) and
/// DeferContextFlyoutInit (61098986) were measured too and were no faster.
const XAML_CHANGES: &[(&str, i32)] = &[("OptimizeApplyStyles", 61697456)];

/// Opts in to XAML_CHANGES. Called before Application::Start: once XAML has started, changes
/// can no longer be made. One that cannot be made is logged, and the app goes on without it.
fn enable_xaml_changes() {
    let statics = match windows_core::factory::<XamlOptionalChanges, IXamlOptionalChangesStatics>() {
        Ok(s) => s,
        Err(e) => return log(&format!("XamlOptionalChanges not found: {e:?}")),
    };
    type EnableChange = unsafe extern "system" fn(*mut c_void, i32, *mut bool) -> HRESULT;
    for &(name, id) in XAML_CHANGES {
        let mut enabled = false;
        let hr = unsafe {
            let enable: EnableChange = std::mem::transmute(rt::slot(statics.as_raw(), ENABLE_CHANGE));
            enable(statics.as_raw(), id, &mut enabled)
        };
        if hr.is_err() || !enabled {
            log(&format!("XAML change {name} could not be made: {hr:?}"));
        }
    }
}

fn main() -> Result<()> {
    std::panic::set_hook(Box::new(|info| log(&format!("Panic: {info}"))));
    strings::init();
    unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
    // The Windows App SDK runtime. Run from a build folder, the app uses the installed framework
    // package; installed from its MSIX package, the runtime is part of the app's own package
    // (see packaging/package.ps1), so there is nothing to find.
    let _runtime = if platform::is_packaged() {
        None
    } else {
        Some(
            PackageDependency::initialize_version(WindowsAppSDKVersion::V2)
                .inspect_err(|e| log(&format!("Windows App SDK 2 runtime not found: {e:?}")))?,
        )
    };
    enable_xaml_changes();
    // (Whether Windows' language model is here, for AI insights: asked in the background.)
    ai::ask_language_model_state();
    if let Some(set) = ai_trial::requested() {
        ai_trial::run(&set);
        return Ok(());
    }
    Application::Start(&ApplicationInitializationCallback::new(|_| {
        let app = Application::compose(App { provider: XamlControlsXamlMetaDataProvider::new()? })?;
        app.UnhandledException(|_, args| {
            if let Some(a) = args.as_ref() {
                log(&format!("Unhandled exception: {:?} {}", a.Exception(), a.Message().unwrap_or_default().to_string_lossy()));
                let _ = a.SetHandled(true);
            }
            Ok(())
        })?
        .forget();
        Ok(())
    }))?;
    Ok(())
}
