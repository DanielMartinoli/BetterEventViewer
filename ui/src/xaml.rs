//! XAML helpers. The WinUI projection used here is a subset, so markup that has no projected
//! setter (templates, styles, attached properties) is written as XAML and parsed at run time.
//!
//! Markup holds no display text of its own: `$(key)` is filled from the string table when
//! the markup is loaded (see `strings`).

use std::collections::BTreeMap;

use windows_collections::IObservableMap;
use windows_core::{HSTRING, IInspectable, Interface, Result};
use winui3::Microsoft::UI::Xaml::Controls::Primitives::ToggleButton;
use winui3::Microsoft::UI::Xaml::Controls::TextBox;
use winui3::Microsoft::UI::Xaml::Markup::XamlReader;
use winui3::Microsoft::UI::Xaml::{FrameworkElement, Visibility};

pub const NS: &str =
    r#"xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml""#;

/// A status's icon (a glyph of the symbol font) and the brush it is drawn in. One place for
/// them, so that an error looks the same in the event list, a tile, a timeline and a dialog.
/// (The markup files write the same glyphs as `&#x…;`.)
pub mod status {
    pub type Status = (&'static str, &'static str);
    pub const CRITICAL: Status = ("\u{EB90}", "SystemFillColorCriticalBrush");
    pub const ERROR: Status = ("\u{E783}", "SystemFillColorCriticalBrush");
    pub const WARNING: Status = ("\u{E7BA}", "SystemFillColorCautionBrush");
    pub const INFO: Status = ("\u{E946}", "InfoBrush");
    pub const VERBOSE: Status = ("\u{E8FD}", "TextFillColorSecondaryBrush");
    pub const GOOD: Status = ("\u{E73E}", "SystemFillColorSuccessBrush");
}

/// `{ERROR_ROW}` in a dialog's markup: where it says what is wrong with what was typed. An
/// icon and text (not colour alone), read out when it appears; the dialog shows the row
/// (`ErrorRow`) and sets its text (`Error`).
const ERROR_ROW: &str = r#"<Grid x:Name="ErrorRow" ColumnSpacing="8" Visibility="Collapsed">
    <Grid.ColumnDefinitions><ColumnDefinition Width="Auto" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
    <TextBlock Text="&#xE783;" Style="{StaticResource Glyph}" VerticalAlignment="Top" Margin="0,3,0,0" Foreground="{ThemeResource SystemFillColorCriticalBrush}" />
    <TextBlock x:Name="Error" Grid.Column="1" Foreground="{ThemeResource SystemFillColorCriticalBrush}" TextWrapping="Wrap"
               IsTextSelectionEnabled="True" AutomationProperties.LiveSetting="Assertive" />
</Grid>"#;

/// Parses XAML whose root element has `{NS}` in place of its namespace declarations.
/// `$(key)` is replaced by the key's text. `{FLOW}`, on the root of a window's or a
/// dialog's content, sets the reading direction of the language. `{ERROR_ROW}` is a dialog's
/// error row.
pub fn load<T: Interface>(xaml: &str) -> Result<T> {
    let flow = if crate::strings::rtl() { r#"FlowDirection="RightToLeft""# } else { "" };
    let markup = crate::strings::xaml(&xaml.replace("{NS}", NS).replace("{FLOW}", flow).replace("{ERROR_ROW}", ERROR_ROW));
    XamlReader::Load(&HSTRING::from(markup.as_str())).inspect_err(|e| crate::log(&format!("XAML: {e:?}\n{markup}")))?.cast()
}

/// Visible when `on`, otherwise collapsed.
pub fn visibility(on: bool) -> Visibility {
    if on { Visibility::Visible } else { Visibility::Collapsed }
}

/// Finds a named element in `root`'s name scope.
pub fn find<T: Interface>(root: &impl Interface, name: &str) -> T {
    root.cast::<FrameworkElement>()
        .and_then(|r| r.FindName(&HSTRING::from(name)))
        .and_then(|e| e.cast())
        .unwrap_or_else(|e| panic!("element {name} not found: {e:?}"))
}

/// The text in a text box.
pub fn text_of(b: &TextBox) -> String {
    b.Text().map(|s| s.to_string_lossy()).unwrap_or_default()
}

pub fn set_text(b: &TextBox, s: &str) {
    let _ = b.SetText(&HSTRING::from(s));
}

/// Whether a check box, radio button or other toggle is on.
pub fn checked(c: &impl Interface) -> bool {
    c.cast::<ToggleButton>().and_then(|t| t.IsChecked()).unwrap_or(false)
}

pub fn set_checked(c: &impl Interface, v: bool) {
    if let Ok(t) = c.cast::<ToggleButton>() {
        let _ = t.SetIsChecked(Some(v));
    }
}

use crate::rt::{Slots, slot};

// The projection has no VisualTreeHelper, so its statics are called through the vtable
// (IID and slots from Microsoft.UI.Xaml.winmd, `tools/winmd-interface.ps1`).
windows_core::imp::define_interface!(IVisualTreeHelperStatics, Slots, 0x5aece43c_7651_5bb5_855c_2198496e455e);
struct VisualTreeHelper;
impl windows_core::RuntimeName for VisualTreeHelper {
    const NAME: &'static str = "Microsoft.UI.Xaml.Media.VisualTreeHelper";
}
const GET_CHILD: usize = 10;
const GET_CHILDREN_COUNT: usize = 11;
const GET_PARENT: usize = 12;

/// The name of the nearest of `names` that `source` is, or is inside, in the visual tree
/// (a few levels up): which named part of a list row an event came from, such as a button
/// in the row's template.
pub fn ancestor_name(source: &IInspectable, names: &[&str]) -> Option<String> {
    use std::ffi::c_void;
    use windows_core::HRESULT;
    use winui3::Microsoft::UI::Xaml::DependencyObject;
    type Parent = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;
    let statics = windows_core::factory::<VisualTreeHelper, IVisualTreeHelperStatics>().ok()?;
    let parent = unsafe { std::mem::transmute::<*const c_void, Parent>(slot(statics.as_raw(), GET_PARENT)) };
    let mut node: DependencyObject = source.cast().ok()?;
    for _ in 0..8 {
        if let Ok(name) = node.cast::<FrameworkElement>().and_then(|f| f.Name())
            && names.iter().any(|n| name == *n)
        {
            return Some(name.to_string_lossy());
        }
        let mut raw = std::ptr::null_mut();
        if unsafe { parent(statics.as_raw(), node.as_raw(), &mut raw) }.is_err() || raw.is_null() {
            return None;
        }
        node = unsafe { DependencyObject::from_raw(raw) };
    }
    None
}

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
    let count = unsafe { std::mem::transmute::<*const c_void, Count>(slot(statics.as_raw(), GET_CHILDREN_COUNT)) };
    let child = unsafe { std::mem::transmute::<*const c_void, Child>(slot(statics.as_raw(), GET_CHILD)) };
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

/// Makes radio buttons drawn as tabs (the `Tab` style) work as a tab list does: the Tab key
/// stops at the selected tab only, and Left and Right select the tab beside it. (By
/// themselves, radio buttons are a tab stop each, and the arrow keys move focus between
/// them without selecting.) Selecting raises `Checked`, where callers show the tab's pane.
pub fn wire_tabs(tabs: &[winui3::Microsoft::UI::Xaml::Controls::RadioButton]) {
    use crate::rt::{self, Local};
    use windows::System::VirtualKey;
    use winui3::Microsoft::UI::Xaml::FocusState;
    for (i, tab) in tabs.iter().enumerate() {
        let all = Local::new(tabs.to_vec());
        rt::keep(tab.Checked(move |_, _| {
            for (n, t) in all.get().iter().enumerate() {
                let _ = t.SetIsTabStop(n == i);
            }
            Ok(())
        }));
        let all = Local::new(tabs.to_vec());
        rt::keep(tab.PreviewKeyDown(move |_, args| {
            let Some(a) = args.as_ref() else { return Ok(()) };
            let forward = match a.Key()? {
                VirtualKey::Right => !crate::strings::rtl(),
                VirtualKey::Left => crate::strings::rtl(),
                _ => return Ok(()),
            };
            let next = if forward { i + 1 } else { i.wrapping_sub(1) };
            if let Some(t) = all.get().get(next) {
                let _ = t.SetIsTabStop(true);
                let _ = t.SetIsChecked(Some(true));
                let _ = t.Focus(FocusState::Keyboard);
            }
            a.SetHandled(true)?;
            Ok(())
        }));
    }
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

/// The icon at the start of a `Tile` (app_resources.xaml): a glyph in a square tinted with the
/// glyph's own colour, as the WinUI Gallery's tiles have their pictures. Vertically, it is
/// centred on a number and a line under it (Subtitle and Body, 48 high).
pub fn tile_icon(glyph: &str, brush: &str) -> String {
    format!(
        r#"<Grid MinWidth="40" MinHeight="40" VerticalAlignment="Top" Margin="0,4,0,0">
            <Grid Background="{{ThemeResource {brush}}}" Opacity="{{ThemeResource TileTintOpacity}}" CornerRadius="4" />
            <TextBlock Text="{glyph}" Style="{{StaticResource Glyph}}" FontSize="20" Foreground="{{ThemeResource {brush}}}" />
        </Grid>"#,
        glyph = esc(glyph)
    )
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
