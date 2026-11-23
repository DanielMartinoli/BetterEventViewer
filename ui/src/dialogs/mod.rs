//! The app's own dialogs, built on ContentDialog. This module has what they share (creating
//! and showing a dialog, messages, confirmations, progress); each dialog is in its own file:
//! `filter` (Filter Current Log and custom views, with the XML tab), `properties` (Log
//! Properties), `columns`, `help` (Search and Shortcuts, About, Licenses; `notices` renders the
//! license files), `connect`, `attach_task` and `subscription`
//! (Subscription Properties and Runtime Status).
//! Standard Windows dialogs (Open/Save, Select Computer, credentials) are in `platform`.

use crate::rt::{self, Either, Local, bbox, bstr};
use crate::xaml::{Row, esc, load};
use evtcore::channels::FullPolicy;
use evtcore::filter::Filter;
use std::cell::Cell;
use std::rc::Rc;
use windows_core::{HSTRING, Interface};
use winui3::Microsoft::UI::Xaml::Controls::{ContentDialog, ContentDialogResult, TextBlock, TextBox};
use winui3::Microsoft::UI::Xaml::{FocusState, FrameworkElement, UIElement};

/// Clones UI values into `Local`s of the same names, for an event handler to capture.
macro_rules! local {
    ($($v:ident),*) => { $(let $v = Local::new($v.clone());)* };
}

mod attach_task;
mod columns;
mod connect;
mod filter;
mod help;
mod notices;
mod properties;
mod subscription;

pub use attach_task::TaskForm;
pub use subscription::{SubscriptionChoice, query_logs, status_text};

pub struct Dialogs {
    root: FrameworkElement,
    theme: Row,
    open: Cell<bool>,
}

fn text_of(b: &TextBox) -> String {
    b.Text().map(|s| s.to_string_lossy()).unwrap_or_default()
}

fn set_text(b: &TextBox, s: &str) {
    let _ = b.SetText(&HSTRING::from(s));
}

fn checked(c: &impl Interface) -> bool {
    use winui3::Microsoft::UI::Xaml::Controls::Primitives::ToggleButton;
    c.cast::<ToggleButton>().and_then(|t| t.IsChecked()).unwrap_or(false)
}

fn set_checked(c: &impl Interface, v: bool) {
    use winui3::Microsoft::UI::Xaml::Controls::Primitives::ToggleButton;
    if let Ok(t) = c.cast::<ToggleButton>() {
        let _ = t.SetIsChecked(Some(v));
    }
}

fn focus_select(b: &TextBox) {
    let _ = b.Focus(FocusState::Programmatic);
    let _ = b.SelectAll();
}

pub enum FilterResult {
    Filter(Filter, Vec<String>),
    Xml(String),
}

pub enum PropsAction {
    Apply { enabled: bool, max_size: u64, policy: FullPolicy },
    Clear,
}

impl Dialogs {
    pub fn new(root: FrameworkElement, theme: Row) -> Rc<Dialogs> {
        Rc::new(Dialogs { root, theme, open: Cell::new(false) })
    }

    pub fn is_open(&self) -> bool {
        self.open.get()
    }

    pub fn create(&self, title: &str, content: &UIElement, primary: Option<&str>, close: &str, max_width: Option<f64>) -> ContentDialog {
        let primary_attr = primary.map_or(String::new(), |p| format!(r#" PrimaryButtonText="{}" DefaultButton="Primary""#, esc(p)));
        // An empty title leaves the title area out (the content brings its own heading).
        let title_attr = if title.is_empty() { String::new() } else { format!(r#"Title="{}" "#, esc(title)) };
        let dialog: ContentDialog = load(&format!(
            r#"<ContentDialog {{NS}} {{FLOW}} Style="{{StaticResource DefaultContentDialogStyle}}" RequestedTheme="{{Binding [Theme]}}"
                {title_attr}CloseButtonText="{}"{primary_attr} />"#,
            esc(close)
        ))
        .expect("dialog markup");
        let _ = dialog.SetDataContext(&self.theme);
        let _ = dialog.SetContent(content);
        if let Some(w) = max_width
            && let Ok(res) = dialog.Resources()
        {
            let _ = res.Insert(&bstr("ContentDialogMaxWidth"), &bbox(w));
            let _ = res.Insert(&bstr("ContentDialogMaxHeight"), &bbox(1000.0f64));
        }
        dialog
    }

    /// The size a dialog's content can have in the window as it is now: `width` and `height`
    /// at most, less in a small window (content wider than the window is cut off at both
    /// sides, and a dialog scrolls content that is too tall only with the mouse).
    pub fn room(&self, width: f64, height: f64) -> (f64, f64) {
        let w = self.root.ActualWidth().unwrap_or(1000.0);
        let h = self.root.ActualHeight().unwrap_or(800.0);
        // (Less the dialog's own padding, title and buttons.)
        ((w - 72.0).max(260.0).min(width), (h - 250.0).max(140.0).min(height))
    }

    pub async fn show(&self, dialog: &ContentDialog) -> ContentDialogResult {
        if self.open.replace(true) {
            return ContentDialogResult::None;
        }
        if let Ok(r) = self.root.XamlRoot() {
            let _ = dialog.SetXamlRoot(&r);
        }
        let result = match dialog.ShowAsync() {
            Ok(op) => op.await.unwrap_or(ContentDialogResult::None),
            Err(_) => ContentDialogResult::None,
        };
        self.open.set(false);
        result
    }

    fn text(text: &str) -> UIElement {
        let t: TextBlock = load(r#"<TextBlock {NS} TextWrapping="Wrap" IsTextSelectionEnabled="True" MaxWidth="520" />"#).unwrap();
        let _ = t.SetText(&HSTRING::from(text));
        t.cast().unwrap()
    }

    pub async fn message(&self, title: &str, text: &str) {
        let d = self.create(title, &Self::text(text), None, tr!("button.ok"), None);
        self.show(&d).await;
    }

    pub async fn confirm(&self, title: &str, text: &str, yes: &str) -> bool {
        let d = self.create(title, &Self::text(text), Some(yes), tr!("button.cancel"), None);
        self.show(&d).await == ContentDialogResult::Primary
    }

    /// Three choices: 1 for primary, 2 for secondary, 0 for close.
    pub async fn choose(&self, title: &str, text: &str, primary: &str, secondary: &str, close: &str) -> u8 {
        let d = self.create(title, &Self::text(text), Some(primary), close, None);
        let _ = d.SetSecondaryButtonText(&HSTRING::from(secondary));
        match self.show(&d).await {
            ContentDialogResult::Primary => 1,
            ContentDialogResult::Secondary => 2,
            _ => 0,
        }
    }

    /// Runs work on a background thread. If it takes more than a moment, shows a progress
    /// dialog whose Cancel button sets `cancel`.
    pub async fn run_with_progress<T: Send + 'static>(
        &self,
        title: &str,
        cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> T {
        let mut job = rt::background(work);
        if let Either::Left(v) = rt::race(&mut job, rt::sleep(std::time::Duration::from_millis(350))).await {
            return v;
        }
        if self.open.get() {
            return job.await;
        }
        let bar: FrameworkElement = load(r#"<ProgressBar {NS} IsIndeterminate="True" MinWidth="360" Margin="0,12,0,4" />"#).unwrap();
        crate::a11y::set_name(&bar, title);
        let bar: UIElement = bar.cast().unwrap();
        let d = self.create(title, &bar, None, if cancel.is_some() { tr!("button.cancel") } else { tr!("button.hide") }, None);
        let finished = Rc::new(Cell::new(false));
        {
            let finished = Local::new(finished.clone());
            rt::keep(d.Closing(move |_, _| {
                if !finished.get().get()
                    && let Some(c) = &cancel
                {
                    c.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                Ok(())
            }));
        }
        if let Ok(r) = self.root.XamlRoot() {
            let _ = d.SetXamlRoot(&r);
        }
        self.open.set(true);
        let shown = d.ShowAsync().ok();
        let v = job.await;
        finished.set(true);
        let _ = d.Hide();
        if let Some(op) = shown {
            let _ = op.await;
        }
        self.open.set(false);
        v
    }
}
