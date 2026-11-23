//! Event details: the General / Details / XML view used by the preview pane and the Event
//! Properties dialog, and the preview pane's behaviour.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use evtcore::{EventRecord, Origin};
use windows_core::{HSTRING, Interface};
use winui3::Microsoft::UI::Xaml::Controls::{Button, CommandBar, Grid, HyperlinkButton, MenuFlyout, RadioButton, TextBlock};
use winui3::Microsoft::UI::Xaml::{FocusState, FrameworkElement, UIElement, Visibility};

use crate::rt::{self, Local};
use crate::strings;
use crate::window::{Main, app};
use crate::xaml::{find, load};

const DETAILS: &str = include_str!("markup/details.xaml");

/// The view's width (DIPs, at the standard text size) from which its fields are two to a line.
const FIELDS_TWO_COLUMNS: f64 = 520.0;
/// The fields in the order they have one to a line. They are numbered as in the markup
/// (log, logged, source, task, event ID, keywords, level, user, opcode, computer, process,
/// record, correlation), which is their order two to a line.
const STACKED_ORDER: [usize; 13] = [0, 1, 2, 4, 6, 3, 5, 7, 9, 8, 10, 11, 12];

/// The fields of one details view.
pub struct DetailsView {
    pub root: UIElement,
    icons: [TextBlock; 4],
    title: TextBlock,
    sub: TextBlock,
    pub prev: Button,
    pub next: Button,
    pub copy: Button,
    pub copilot: Button,
    pub open: Button,
    /// The quick filters from this event, and its menu (filled as it opens).
    pub filter: Button,
    filter_menu: MenuFlyout,
    /// The commands on the event: these buttons, and in its "…" menu the commands that have
    /// none (`Main::fill_event_bar`).
    pub bar: CommandBar,
    tabs: [RadioButton; 3],
    panes: [FrameworkElement; 3],
    highlight_back: TextBlock,
    highlight_text: TextBlock,
    empty: TextBlock,
    message: TextBlock,
    fields: Vec<TextBlock>,
    correlation_label: TextBlock,
    fields_grid: Grid,
    /// The fields are one to a line (the view is narrow). None until first laid out.
    stacked: Cell<Option<bool>>,
    pub search_web: HyperlinkButton,
    friendly: TextBlock,
    xml: Rc<crate::xml_view::XmlView>,
    pub tab: Cell<usize>,
    /// The event shown, its origin and (once read) its XML.
    pub shown: RefCell<Option<(EventRecord, Origin, Option<String>)>>,
    version: Cell<u64>,
}

impl DetailsView {
    pub fn new() -> windows_core::Result<Rc<DetailsView>> {
        let root: FrameworkElement = load(DETAILS)?;
        let f = |n: &str| -> TextBlock { find(&root, n) };
        let v = Rc::new(DetailsView {
            icons: [f("IcRed"), f("IcYellow"), f("IcBlue"), f("IcGrey")],
            title: f("Title"),
            sub: f("Sub"),
            prev: find(&root, "PrevButton"),
            next: find(&root, "NextButton"),
            copy: find(&root, "CopyButton"),
            copilot: find(&root, "CopilotButton"),
            open: find(&root, "OpenButton"),
            filter: find(&root, "FilterEventButton"),
            filter_menu: find(&root, "FilterMenu"),
            bar: find(&root, "EventBar"),
            tabs: [find(&root, "Tab0"), find(&root, "Tab1"), find(&root, "Tab2")],
            panes: [find(&root, "General"), find(&root, "Details"), find(&root, "Xml")],
            highlight_back: f("HighlightBack"),
            highlight_text: f("HighlightText"),
            empty: f("Empty"),
            message: f("Message"),
            fields: [
                "FLog",
                "FLogged",
                "FSource",
                "FTask",
                "FEventId",
                "FKeywords",
                "FLevel",
                "FUser",
                "FOpcode",
                "FComputer",
                "FProcess",
                "FRecord",
                "FCorrelation",
            ]
            .iter()
            .map(|n| f(n))
            .collect(),
            correlation_label: f("LCorrelation"),
            fields_grid: find(&root, "Fields"),
            stacked: Cell::new(None),
            search_web: find(&root, "SearchWeb"),
            friendly: f("Friendly"),
            xml: {
                let view = crate::xml_view::XmlView::new(tr!("details.xml.name"))?;
                find::<Grid>(&root, "Xml").Children()?.Append(&view.root)?;
                view
            },
            tab: Cell::new(0),
            shown: RefCell::new(None),
            version: Cell::new(0),
            root: root.cast()?,
        });
        crate::xaml::wire_tabs(&v.tabs);
        {
            // (The projection has no SizeChanged. fit_fields does nothing unless the view
            // crossed the width where the fields change places.)
            let me = Local::new(Rc::downgrade(&v));
            rt::keep(root.LayoutUpdated(move |_, _| {
                if let Some(v) = me.get().upgrade() {
                    v.fit_fields();
                }
                Ok(())
            }));
        }
        for i in 0..3 {
            let me = Local::new(Rc::downgrade(&v));
            // Checked rather than Click: the arrow keys select tabs too.
            rt::keep(v.tabs[i].Checked(move |_, _| {
                if let Some(v) = me.get().upgrade()
                    && v.tab.get() != i
                {
                    v.select_tab(i);
                    crate::settings::set(crate::settings::key::DETAILS_TAB, &i.to_string());
                }
                Ok(())
            }));
        }
        {
            let me = Local::new(Rc::downgrade(&v));
            rt::keep(v.search_web.Click(move |_, _| {
                if let Some(v) = me.get().upgrade()
                    && let Some((e, _, _)) = v.shown.borrow().as_ref()
                {
                    let q = format!("\"Event ID {}\" \"{}\"", e.event_id, e.provider);
                    crate::platform::open_url(&format!("https://www.bing.com/search?q={}", url_encode(&q)));
                }
                Ok(())
            }));
        }
        v.select_tab(crate::settings::get(crate::settings::key::DETAILS_TAB).and_then(|s| s.parse().ok()).unwrap_or(0).min(2));
        v.clear();
        Ok(v)
    }

    /// Lays the fields out for the view's width: two to a line, or one in a view too narrow
    /// for that (the preview pane beside the list, the dialog in a small window), where two
    /// columns would wrap nearly every value.
    fn fit_fields(&self) {
        let Ok(fe) = self.root.cast::<FrameworkElement>() else { return };
        let width = fe.ActualWidth().unwrap_or(0.0);
        if width <= 0.0 {
            return;
        }
        let stacked = width < FIELDS_TWO_COLUMNS * app().text_scale.get().max(1.0);
        if self.stacked.replace(Some(stacked)) == Some(stacked) {
            return;
        }
        let _ = self.place_fields(stacked);
    }

    fn place_fields(&self, stacked: bool) -> windows_core::Result<()> {
        use winui3::Microsoft::UI::Xaml::Controls::RowDefinition;
        use winui3::Microsoft::UI::Xaml::{GridLength, GridUnitType};
        let grid = &self.fields_grid;
        let cells = grid.Children()?;
        let count = cells.Size()? as usize / 2;
        let rows = grid.RowDefinitions()?;
        rows.Clear()?;
        for _ in 0..if stacked { count } else { count.div_ceil(2) } {
            let row = RowDefinition::new()?;
            row.SetHeight(GridLength { Value: 1.0, GridUnitType: GridUnitType::Auto })?;
            rows.Append(&row)?;
        }
        // The second pair of columns is there for two to a line only.
        let columns = grid.ColumnDefinitions()?;
        let auto = GridLength { Value: 1.0, GridUnitType: GridUnitType::Auto };
        let star = GridLength { Value: 1.0, GridUnitType: GridUnitType::Star };
        columns.GetAt(2)?.SetWidth(if stacked { crate::window::px(0.0) } else { auto })?;
        columns.GetAt(3)?.SetWidth(if stacked { crate::window::px(0.0) } else { star })?;
        for field in 0..count {
            // One to a line, in reading order: what and when first, then who and where.
            let (row, column) =
                if stacked { (STACKED_ORDER.iter().position(|f| *f == field).unwrap_or(field), 0) } else { (field / 2, (field % 2) * 2) };
            let label: FrameworkElement = cells.GetAt(field as u32 * 2)?.cast()?;
            let value: FrameworkElement = cells.GetAt(field as u32 * 2 + 1)?.cast()?;
            Grid::SetRow(&label, row as i32)?;
            Grid::SetColumn(&label, column as i32)?;
            Grid::SetRow(&value, row as i32)?;
            Grid::SetColumn(&value, column as i32 + 1)?;
            // (The last field, the correlation IDs, is wide: it has the line to itself.)
            Grid::SetColumnSpan(&value, if stacked || field == count - 1 { 3 } else { 1 })?;
        }
        Ok(())
    }

    pub fn select_tab(&self, i: usize) {
        self.tab.set(i);
        let has = self.shown.borrow().is_some();
        for (n, (tab, pane)) in self.tabs.iter().zip(&self.panes).enumerate() {
            if tab.IsChecked().unwrap_or(false) != (n == i) {
                let _ = tab.SetIsChecked(Some(n == i));
            }
            let _ = pane.SetVisibility(if n == i && has { Visibility::Visible } else { Visibility::Collapsed });
        }
        if i > 0 {
            self.ensure_xml();
        }
    }

    /// Moves keyboard focus into the view: to its selected tab.
    pub fn focus(&self) {
        let _ = self.tabs[self.tab.get().min(2)].Focus(FocusState::Keyboard);
    }

    pub fn clear(&self) {
        *self.shown.borrow_mut() = None;
        self.version.set(self.version.get() + 1);
        for p in &self.panes {
            let _ = p.SetVisibility(Visibility::Collapsed);
        }
        for i in &self.icons {
            let _ = i.SetVisibility(Visibility::Collapsed);
        }
        let _ = self.empty.SetVisibility(Visibility::Visible);
        set(&self.title, "");
        set(&self.sub, "");
        for b in [&self.copy, &self.open, &self.copilot] {
            let _ = b.SetIsEnabled(false);
        }
    }

    /// Shows an event. Its XML (Details and XML tabs) is read in the background.
    pub fn show(&self, e: &EventRecord, origin: Origin, format_time: &dyn Fn(u64) -> String) {
        self.version.set(self.version.get() + 1);
        let _ = self.empty.SetVisibility(Visibility::Collapsed);
        let class = e.level_class() as usize;
        for (n, i) in self.icons.iter().enumerate() {
            let on = match n {
                0 => class <= 2,
                1 => class == 3,
                2 => class == 4,
                _ => class == 5,
            };
            let _ = i.SetVisibility(if on { Visibility::Visible } else { Visibility::Collapsed });
        }
        let _ = self.icons[0].SetText(&HSTRING::from(if class == 1 { "\u{EB90}" } else { "\u{E783}" }));
        set(&self.title, &tr!("details.title", id = e.event_id, source = e.provider));
        set(&self.sub, &[e.level_name.to_string(), format_time(e.time), strings::relative(e.time)].join("  ·  "));
        self.set_message(e);
        let fields = [
            evtcore::channels::display_name(&e.channel),
            format_time(e.time),
            e.provider.to_string(),
            e.task_name.to_string(),
            match e.qualifiers {
                Some(q) if q != 0 => tr!("details.qualifiers", id = e.event_id, qualifiers = q),
                _ => e.event_id.to_string(),
            },
            e.keywords_name.to_string(),
            e.level_name.to_string(),
            e.user.as_deref().unwrap_or(tr!("value.na")).to_string(),
            e.opcode_name.to_string(),
            e.computer.to_string(),
            tr!("details.thread", pid = e.pid, tid = e.tid),
            e.record_id.to_string(),
            match (e.activity, e.related) {
                (Some(a), Some(r)) => format!("{}  →  {}", evtcore::wevt::format_guid(a), evtcore::wevt::format_guid(r)),
                (Some(a), None) => evtcore::wevt::format_guid(a),
                _ => String::new(),
            },
        ];
        for (t, v) in self.fields.iter().zip(fields.iter()) {
            set(t, v);
        }
        let corr = if e.activity.is_some() { Visibility::Visible } else { Visibility::Collapsed };
        let _ = self.correlation_label.SetVisibility(corr);
        let _ = self.fields[12].SetVisibility(corr);
        for b in [&self.copy, &self.open, &self.copilot] {
            let _ = b.SetIsEnabled(true);
        }
        set(&self.friendly, "");
        self.xml.set_text("");
        *self.shown.borrow_mut() = Some((e.clone(), origin, None));
        self.select_tab(self.tab.get());
    }

    /// Highlights ranges (UTF-16 start, length) of the message: the search matches.
    pub fn highlight(&self, ranges: &[(usize, usize)]) {
        use winui3::Microsoft::UI::Xaml::Documents::{TextHighlighter, TextRange};
        let Ok(list) = self.message.TextHighlighters() else { return };
        let _ = list.Clear();
        if ranges.is_empty() {
            return;
        }
        let Ok(h) = TextHighlighter::new() else { return };
        if let Ok(r) = h.Ranges() {
            for &(start, len) in ranges.iter().take(500) {
                let _ = r.Append(TextRange { StartIndex: start as i32, Length: len as i32 });
            }
        }
        // The theme's highlight colours: a yellow with enough contrast for the text in the
        // light and dark themes, the system's selection colours in a contrast theme.
        if let Ok(b) = self.highlight_back.Foreground() {
            let _ = h.SetBackground(&b);
        }
        if let Ok(b) = self.highlight_text.Foreground() {
            let _ = h.SetForeground(&b);
        }
        let _ = list.Append(&h);
    }

    pub fn set_message(&self, e: &EventRecord) {
        if let Ok(list) = self.message.TextHighlighters() {
            let _ = list.Clear();
        }
        if e.message.is_empty() {
            set(&self.message, tr!("details.reading"));
            let _ = self.message.SetOpacity(0.6);
        } else {
            set(&self.message, &e.message.replace("\r\n", "\n"));
            let _ = self.message.SetOpacity(1.0);
        }
    }

    /// Reads the shown event's XML (and its message, if the list does not have it yet).
    pub fn ensure_xml(&self) {
        let (e, origin) = match self.shown.borrow().as_ref() {
            Some((e, o, None)) => (e.clone(), o.clone()),
            _ => return,
        };
        let version = self.version.get();
        let session = app().session();
        let weak = self as *const DetailsView as usize;
        rt::spawn(async move {
            let r = rt::background(move || evtcore::query::message_of(&session, &origin, e.record_id).map_err(|e| e.0)).await;
            let m = app();
            // Find which view asked (the preview or an open properties dialog).
            for v in m.detail_views() {
                if Rc::as_ptr(&v) as usize == weak && v.version.get() == version {
                    v.apply_fetched(r.clone());
                }
            }
        });
    }

    fn apply_fetched(&self, r: Result<(EventRecord, String), u32>) {
        match r {
            Ok((rec, xml)) => {
                let lines: Vec<String> = evtcore::xml::friendly(&xml)
                    .into_iter()
                    .map(|(depth, name, value)| {
                        let pad = "    ".repeat(depth);
                        if value.is_empty() { format!("{pad}{name}") } else { format!("{pad}{name:<18} {value}") }
                    })
                    .collect();
                set(&self.friendly, &lines.join("\n"));
                self.xml.set_text(&evtcore::xml::pretty(&xml));
                let with_message = {
                    let mut shown = self.shown.borrow_mut();
                    match shown.as_mut() {
                        Some((e, _, x)) => {
                            *x = Some(xml);
                            if e.message.is_empty() && !rec.message.is_empty() {
                                e.message = rec.message.clone();
                                Some(e.clone())
                            } else {
                                None
                            }
                        }
                        None => None,
                    }
                };
                if let Some(e) = with_message {
                    self.set_message(&e);
                    app().store_message(&e);
                    app().highlight_preview();
                }
            }
            Err(code) => {
                let msg = tr!("details.unreadable", error = evtcore::Error(code));
                set(&self.friendly, &msg);
                self.xml.set_text(&msg);
                if let Some((e, _, _)) = self.shown.borrow().as_ref()
                    && e.message.is_empty()
                {
                    set(&self.message, "");
                }
            }
        }
    }

    pub fn xml(&self) -> Option<String> {
        self.shown.borrow().as_ref().and_then(|s| s.2.clone())
    }

    pub fn event(&self) -> Option<EventRecord> {
        self.shown.borrow().as_ref().map(|s| s.0.clone())
    }
}

fn set(t: &TextBlock, s: &str) {
    let _ = t.SetText(&HSTRING::from(s));
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The preview pane.
pub struct Preview {
    pub view: Rc<DetailsView>,
    /// Event Properties dialogs that are open (at most one, as ContentDialogs go).
    pub dialog_view: RefCell<Option<Rc<DetailsView>>>,
}

impl Preview {
    pub fn new() -> windows_core::Result<Preview> {
        Ok(Preview { view: DetailsView::new()?, dialog_view: RefCell::new(None) })
    }
}

impl Main {
    pub fn wire_preview(&self) {
        let v = &self.preview.view;
        rt::keep(v.copy.Click(|_, _| {
            app().copy_events(crate::commands::CopyFormat::Details);
            Ok(())
        }));
        rt::keep(v.open.Click(|_, _| {
            rt::spawn(async { app().event_properties().await });
            Ok(())
        }));
        rt::keep(v.copilot.Click(|_, _| {
            app().ask_copilot();
            Ok(())
        }));
        rt::keep(v.filter_menu.Opening(|_, _| {
            let m = app();
            m.fill_event_filter_menu(&m.preview.view.filter_menu);
            Ok(())
        }));
        rt::keep(v.bar.Opening(|_, _| {
            app().preview.view.show_overflow_chevrons();
            Ok(())
        }));
        self.fill_event_bar();
    }

    pub fn detail_views(&self) -> Vec<Rc<DetailsView>> {
        let mut v = vec![self.preview.view.clone()];
        if let Some(d) = self.preview.dialog_view.borrow().clone() {
            v.push(d);
        }
        v
    }

    /// Shows the event at `idx` (an index into the loaded events) in the preview pane.
    pub fn show_preview(&self, idx: Option<u32>) {
        let Some(e) = idx.and_then(|i| self.table.event(i)) else {
            self.preview.view.clear();
            return;
        };
        let Some(cur) = self.current() else { return };
        let origin = cur.origin(&e);
        let me = app();
        self.preview.view.show(&e, origin, &|t| me.format_time(t));
        self.highlight_preview();
        if e.message.is_empty() {
            self.preview.view.ensure_xml();
        }
    }

    pub fn refresh_preview_message(&self) {
        let Some(idx) = self.table.selected_event.get() else { return };
        let Some(e) = self.table.event(idx) else { return };
        let same = self.preview.view.event().is_some_and(|s| s.record_id == e.record_id && s.channel == e.channel);
        if same {
            if let Some((s, _, _)) = self.preview.view.shown.borrow_mut().as_mut() {
                s.message = e.message.clone();
            }
            self.preview.view.set_message(&e);
            self.highlight_preview();
        }
    }

    /// Keeps a message read for the preview, so the list and search have it too.
    pub fn store_message(&self, e: &EventRecord) {
        let idx = self.table.selected_event.get();
        if let Some(i) = idx {
            let mut events = self.table.events.borrow_mut();
            if let Some(ev) = events.get_mut(i as usize)
                && ev.record_id == e.record_id
                && ev.channel == e.channel
                && ev.message.is_empty()
            {
                ev.message = e.message.clone();
                self.update_row_message(i, ev);
            }
        }
    }
}

/// Percent-encoding for a URI query value (spaces as %20).
pub fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

impl Main {
    /// Highlights the search matches in the message of every open details view.
    pub fn highlight_preview(&self) {
        let search = self.table.search.borrow().clone();
        for v in self.detail_views() {
            let text = v.event().map(|e| e.message.replace("\r\n", "\n")).unwrap_or_default();
            let ranges = if text.is_empty() || search.is_empty() { Vec::new() } else { search.highlights(&text) };
            v.highlight(&ranges);
        }
    }
}

impl DetailsView {
    /// In the Event Properties dialog the event header is the dialog's title.
    pub fn use_as_title(&self) {
        let _ = self.title.SetFontSize(20.0);
    }

    /// Marks the "…" menu's commands that open a submenu (Copy As, and Filter when it is in
    /// the menu) with a chevron, as a menu's submenu items are. The bar's template hides the
    /// chevron of a button with a menu (`AppBarButtonHasFlyoutChevronVisibility`), in the bar
    /// and in the menu. The menu's presenter is between its commands and that setting, so
    /// showing the chevron there shows it only in the menu.
    fn show_overflow_chevrons(&self) {
        let bar: FrameworkElement = self.bar.cast().unwrap();
        let named = |g: &Grid| g.cast::<FrameworkElement>().and_then(|f| f.Name()).is_ok_and(|n| n == "LayoutRoot");
        let Some(layout) = crate::xaml::descendant::<Grid>(&bar, named) else { return };
        let presenter = layout.FindName(&HSTRING::from("SecondaryItemsControl")).and_then(|p| p.cast::<FrameworkElement>());
        let (Ok(res), Ok(ours)) = (presenter.and_then(|p| p.Resources()), bar.Resources()) else { return };
        for (key, from) in [
            ("AppBarButtonHasFlyoutChevronVisibility", "OverflowChevronVisibility"),
            ("AppBarButtonSubItemChevronFontSize", "OverflowChevronFontSize"),
            ("AppBarButtonSubItemChevronMargin", "OverflowChevronMargin"),
        ] {
            if let Ok(value) = ours.Lookup(&rt::bstr(from)) {
                let _ = res.Insert(&rt::bstr(key), &value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{percent_encode, url_encode};

    #[test]
    fn query_encoding() {
        assert_eq!(url_encode("\"Event ID 7\" a&b"), "%22Event+ID+7%22+a%26b");
        assert_eq!(percent_encode("a b/é"), "a%20b%2F%C3%A9");
    }
}
