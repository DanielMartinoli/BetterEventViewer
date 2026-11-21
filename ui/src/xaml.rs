//! XAML helpers. The WinUI projection used here is a subset, so markup that has no projected
//! setter (templates, styles, attached properties) is written as XAML and parsed at run time.
//!
//! Markup holds no display text of its own: `$(key)` is filled from the string table when
//! the markup is loaded (see `strings`).

use std::collections::BTreeMap;

use windows_collections::IObservableMap;
use windows_core::{HSTRING, IInspectable, Interface, Result};
use winui3::Microsoft::UI::Xaml::FrameworkElement;
use winui3::Microsoft::UI::Xaml::Markup::XamlReader;

pub const NS: &str =
    r#"xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml""#;

/// Parses XAML whose root element has `{NS}` in place of its namespace declarations.
/// `$(key)` is replaced by the key's text. `{FLOW}`, on the root of a window's or a
/// dialog's content, sets the reading direction of the language.
pub fn load<T: Interface>(xaml: &str) -> Result<T> {
    let flow = if crate::strings::rtl() { r#"FlowDirection="RightToLeft""# } else { "" };
    let markup = crate::strings::xaml(&xaml.replace("{NS}", NS).replace("{FLOW}", flow));
    XamlReader::Load(&HSTRING::from(markup.as_str())).inspect_err(|e| crate::log(&format!("XAML: {e:?}\n{markup}")))?.cast()
}

/// Finds a named element in `root`'s name scope.
pub fn find<T: Interface>(root: &FrameworkElement, name: &str) -> T {
    root.FindName(&HSTRING::from(name)).and_then(|e| e.cast()).unwrap_or_else(|e| panic!("element {name} not found: {e:?}"))
}

use crate::a11y::Slots;

// The projection has no VisualTreeHelper, so its statics are called through the vtable
// (IID and slots from Microsoft.UI.Xaml.winmd, `tools/winmd-interface.ps1`).
windows_core::imp::define_interface!(IVisualTreeHelperStatics, Slots, 0x5aece43c_7651_5bb5_855c_2198496e455e);
struct VisualTreeHelper;
impl windows_core::RuntimeName for VisualTreeHelper {
    const NAME: &'static str = "Microsoft.UI.Xaml.Media.VisualTreeHelper";
}
const GET_CHILD: usize = 10;
const GET_CHILDREN_COUNT: usize = 11;

/// The first element of type `T` under `root` in the visual tree (breadth first) that
/// `accept` takes, such as a scroll bar in a control's template. None until the template
/// has been applied.
pub fn descendant<T: Interface>(root: &impl Interface, accept: impl Fn(&T) -> bool) -> Option<T> {
    use std::ffi::c_void;
    use windows_core::HRESULT;
    use winui3::Microsoft::UI::Xaml::DependencyObject;
    type Count = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut i32) -> HRESULT;
    type Child = unsafe extern "system" fn(*mut c_void, *mut c_void, i32, *mut *mut c_void) -> HRESULT;
    let statics = windows_core::factory::<VisualTreeHelper, IVisualTreeHelperStatics>().ok()?;
    let vt = |i: usize| unsafe { *(*(statics.as_raw() as *const *const *const c_void)).add(i) };
    let count = unsafe { std::mem::transmute::<*const c_void, Count>(vt(GET_CHILDREN_COUNT)) };
    let child = unsafe { std::mem::transmute::<*const c_void, Child>(vt(GET_CHILD)) };
    let mut queue = std::collections::VecDeque::from([root.cast::<DependencyObject>().ok()?]);
    while let Some(node) = queue.pop_front() {
        let mut n = 0;
        if unsafe { count(statics.as_raw(), node.as_raw(), &mut n) }.is_err() {
            continue;
        }
        for i in 0..n {
            let mut raw = std::ptr::null_mut();
            if unsafe { child(statics.as_raw(), node.as_raw(), i, &mut raw) }.is_err() || raw.is_null() {
                continue;
            }
            let c = unsafe { DependencyObject::from_raw(raw) };
            if let Ok(t) = c.cast::<T>()
                && accept(&t)
            {
                return Some(t);
            }
            queue.push_back(c);
        }
    }
    None
}

/// Escapes text for an attribute value: XML's special characters, line breaks (which an
/// attribute would turn into spaces), `$` (so text is never taken for a `$(key)`), and a
/// leading `{`, which XAML would read as a markup extension.
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    if s.starts_with('{') {
        out.push_str("{}");
    }
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '$' => out.push_str("&#36;"),
            '\n' => out.push_str("&#10;"),
            '\r' => {}
            c => out.push(c),
        }
    }
    out
}

/// A data-bound row: XAML templates bind to its entries with `{Binding [Key]}`, and changes
/// to entries update the bound elements.
pub type Row = IObservableMap<HSTRING, IInspectable>;

pub fn row(entries: &[(&str, IInspectable)]) -> Row {
    let map: BTreeMap<HSTRING, Option<IInspectable>> = entries.iter().map(|(k, v)| (HSTRING::from(*k), Some(v.clone()))).collect();
    Row::from(map)
}

pub fn set(row: &Row, key: &str, value: &IInspectable) {
    let _ = row.Insert(&HSTRING::from(key), value);
}

pub fn get(row: &Row, key: &str) -> Option<IInspectable> {
    row.Lookup(&HSTRING::from(key)).ok()
}

/// The x:Name of the element an event came from.
pub fn element_name(source: &IInspectable) -> String {
    source.cast::<FrameworkElement>().and_then(|f| f.Name()).map(|n| n.to_string_lossy()).unwrap_or_default()
}

/// The integer `key` of the bound row an element (from a list row template) belongs to.
pub fn row_id(source: &IInspectable, key: &str) -> Option<i64> {
    let fe: FrameworkElement = source.cast().ok()?;
    let row: Row = fe.DataContext().ok()?.cast().ok()?;
    crate::rt::unbox_i64(&get(&row, key)?)
}

/// Microsoft.UI.Xaml.ElementTheme, which this projection leaves out. Defined the way the
/// projection defines enums, so it can be boxed and bound to `RequestedTheme`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ElementTheme(pub i32);

impl ElementTheme {
    pub const DEFAULT: Self = Self(0);
    pub const LIGHT: Self = Self(1);
    pub const DARK: Self = Self(2);
}

impl windows_core::imp::TypeKind for ElementTheme {
    type TypeKind = windows_core::imp::CopyType;
}

impl windows_core::RuntimeType for ElementTheme {
    const SIGNATURE: windows_core::imp::ConstBuffer =
        windows_core::imp::ConstBuffer::from_slice(b"enum(Microsoft.UI.Xaml.ElementTheme;i4)");
    const NAME: windows_core::imp::ConstBuffer = windows_core::imp::ConstBuffer::from_slice(b"Microsoft.UI.Xaml.ElementTheme");
}
