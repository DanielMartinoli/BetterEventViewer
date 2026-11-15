//! BetterEventViewer: a fast, modern event log viewer for Windows, written entirely in Rust.
//!
//! The UI is WinUI 3 (Windows App SDK) through the `winio-winui3` projection and the `windows`
//! crates; the event log work is done by the `evtcore` engine in ../core.

#![windows_subsystem = "windows"]

#[macro_use]
mod strings;

mod a11y;
mod commands;
mod details;
mod dialogs;
mod history;
mod nav;
mod overview;
mod platform;
mod rt;
mod settings;
mod subscriptions;
mod table;
mod vlist;
mod window;
mod xaml;
mod xml_view;

use std::cell::RefCell;
use std::io::Write;

use windows::Foundation::Uri;
use windows::UI::Xaml::Interop::TypeName;
use windows::Win32::System::WinRT::{RO_INIT_SINGLETHREADED, RoInitialize};
use windows_core::{Array, HSTRING, Ref, Result, implement};
use winui3::Microsoft::UI::Xaml::Controls::XamlControlsResources;
use winui3::Microsoft::UI::Xaml::Markup::{IXamlMetadataProvider, IXamlMetadataProvider_Impl, IXamlType, XmlnsDefinition};
use winui3::Microsoft::UI::Xaml::XamlTypeInfo::XamlControlsXamlMetaDataProvider;
use winui3::Microsoft::UI::Xaml::{
    Application, ApplicationInitializationCallback, IApplicationOverrides, IApplicationOverrides_Impl, LaunchActivatedEventArgs,
    ResourceDictionary,
};
use winui3::{PackageDependency, WindowsAppSDKVersion};

/// The year of first publication, for the copyright notice (About, and the executable's
/// version information in build.rs). The author is the package's `authors` in Cargo.toml.
pub const COPYRIGHT_YEAR: &str = "2026";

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
        let ours: ResourceDictionary = xaml::load(&window::app_resources())?;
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
