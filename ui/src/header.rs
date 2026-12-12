//! The toolbar's row: the open view's name, its tabs if it has visualisations (visual.rs),
//! what is said of it (the count, "filtered") and the level chips. When the row is short of
//! room, they give way in this order: what is said is cut short; the chips drop their counts;
//! the tabs that are not selected go into the menu of a button after the rest, as
//! NavigationView's do at the top of a window (the selected one always stays); and only then
//! is the name cut short.

use std::cell::{Cell, RefCell};
use std::time::Duration;

use winui3::Microsoft::UI::Xaml::Controls::Button;
use winui3::Microsoft::UI::Xaml::{FocusState, FrameworkElement, Visibility};

use crate::commands::menus::{add, menu, text_item};
use crate::rt;
use crate::visual::TAB_SPACING;
use crate::window::{Main, app};
use crate::xaml::{checked, find, visibility};

/// What the chips take with their counts and without, at the standard text size, until they
/// have been seen.
const CHIPS_WITH_COUNTS: f64 = 330.0;
const CHIPS_WITHOUT: f64 = 150.0;
/// The More tabs button, until it has been seen.
const MORE: f64 = 40.0;
/// The least of the name that is shown when even that has to be cut short.
const TITLE_LEAST: f64 = 40.0;
/// What the row takes besides its parts (main_window.xaml): the toolbar's padding (6 and
/// 8), the gaps between its three columns (8 each) and the margin before the name (6).
const ROW_SPACE: f64 = 36.0;

pub struct Header {
    /// The toolbar's buttons, before the name.
    tools: FrameworkElement,
    tabs_host: FrameworkElement,
    more: Button,
    chips: FrameworkElement,
    /// The name's width uncut, and the name it was measured for.
    title: RefCell<(String, f64)>,
    /// The chips' widths with their counts and without, as last seen (0 until then).
    chips_with_counts: Cell<f64>,
    chips_without: Cell<f64>,
    /// Each tab's width, as last seen.
    tab_widths: RefCell<Vec<f64>>,
    more_width: Cell<f64>,
    /// Which tabs are in the More tabs menu.
    hidden: RefCell<Vec<bool>>,
}

impl Header {
    pub fn new(fe: &FrameworkElement) -> Header {
        Header {
            tools: find(fe, "Tools"),
            tabs_host: find(fe, "ContentTabs"),
            more: find(fe, "TabsMore"),
            chips: find(fe, "Chips"),
            title: RefCell::new((String::new(), 0.0)),
            chips_with_counts: Cell::new(0.0),
            chips_without: Cell::new(0.0),
            tab_widths: RefCell::new(Vec::new()),
            more_width: Cell::new(0.0),
            hidden: RefCell::new(Vec::new()),
        }
    }
}

impl Main {
    pub(crate) fn wire_header(&self) -> windows_core::Result<()> {
        self.header
            .more
            .Click(|_, _| {
                app().show_tabs_menu();
                Ok(())
            })?
            .forget();
        Ok(())
    }

    /// Fits the row to the room it has (each layout pass, from apply_compact). `narrow`: the
    /// window is narrow, and the chips show no counts whatever else fits. Returns whether
    /// they show none.
    pub(crate) fn fit_header(&self, narrow: bool) -> bool {
        let h = &self.header;
        let scale = self.text_scale.get().max(1.0);
        let icons_now = self.compact.get().chip_icons;
        let chips_shown = h.chips.Visibility() == Ok(Visibility::Visible);
        let chips_now = if chips_shown { h.chips.ActualWidth().unwrap_or(0.0) } else { 0.0 };
        if chips_now > 0.0 {
            let seen = if icons_now { &h.chips_without } else { &h.chips_with_counts };
            seen.set(chips_now);
        }
        // The room the row has for the name, the tabs and the chips. It is worked out from the
        // window's width: while what the row holds does not fit, the row itself is laid out
        // wider than the window, and so is everything in it.
        let window = self.root.XamlRoot().and_then(|r| r.Size()).map(|s| s.Width as f64).unwrap_or(0.0);
        let room = window - ROW_SPACE - h.tools.ActualWidth().unwrap_or(0.0);
        let chips = |icons: bool| {
            let (seen, guess) = if icons { (h.chips_without.get(), CHIPS_WITHOUT) } else { (h.chips_with_counts.get(), CHIPS_WITH_COUNTS) };
            if !chips_shown {
                0.0
            } else if seen > 0.0 {
                seen
            } else {
                guess * scale
            }
        };
        let Some(title) = self.title_width() else { return icons_now };

        let tabs = self.visual.tabs.borrow().clone();
        if tabs.is_empty() {
            self.cut_title(title, room - chips(narrow), scale);
            let _ = h.more.SetVisibility(Visibility::Collapsed);
            return narrow;
        }
        let mut widths = h.tab_widths.borrow_mut();
        widths.resize(tabs.len(), 0.0);
        for (i, t) in tabs.iter().enumerate() {
            let w = if t.Visibility() == Ok(Visibility::Visible) { t.DesiredSize().map(|s| s.Width as f64).unwrap_or(0.0) } else { 0.0 };
            if w > 0.0 {
                widths[i] = w;
            }
        }
        if h.more.Visibility() == Ok(Visibility::Visible) {
            let w = h.more.DesiredSize().map(|s| s.Width as f64).unwrap_or(0.0);
            if w > 0.0 {
                h.more_width.set(w);
            }
        }
        let more = if h.more_width.get() > 0.0 { h.more_width.get() } else { MORE * scale };
        let margin = h.tabs_host.Margin().map(|m| m.Left).unwrap_or(0.0);
        // The tabs' width with those in `hidden` in the menu.
        let strip = |hidden: &[bool]| {
            let shown: Vec<f64> = widths.iter().zip(hidden).filter(|(_, h)| !**h).map(|(w, _)| *w).collect();
            let gaps = TAB_SPACING * shown.len().saturating_sub(1) as f64;
            margin + shown.iter().sum::<f64>() + gaps + if hidden.iter().any(|h| *h) { more } else { 0.0 }
        };
        let selected = tabs.iter().position(checked).unwrap_or(0);
        let all = vec![false; tabs.len()];
        let (icons, hidden) = if !narrow && title + strip(&all) <= room - chips(false) {
            (false, all)
        } else if title + strip(&all) <= room - chips(true) {
            (true, all)
        } else {
            // The selected tab, then the others in order while they fit; those after the
            // first that does not are in the menu too, so the tabs keep their order.
            let mut hidden = vec![true; tabs.len()];
            hidden[selected] = false;
            for i in (0..tabs.len()).filter(|&i| i != selected) {
                hidden[i] = false;
                if title + strip(&hidden) > room - chips(true) {
                    hidden[i] = true;
                    break;
                }
            }
            (true, hidden)
        };
        for (t, hide) in tabs.iter().zip(&hidden) {
            let wanted = visibility(!hide);
            if t.Visibility() != Ok(wanted) {
                let _ = t.SetVisibility(wanted);
            }
        }
        let any = hidden.iter().any(|h| *h);
        if h.more.Visibility() != Ok(visibility(any)) {
            let _ = h.more.SetVisibility(visibility(any));
        }
        self.cut_title(title, room - chips(icons) - strip(&hidden), scale);
        *h.hidden.borrow_mut() = hidden;
        icons
    }

    /// The view's name's width uncut. None when it has changed while cut short: it is shown
    /// whole for a layout pass first, to be measured.
    fn title_width(&self) -> Option<f64> {
        let t = &self.view_title;
        let text = t.Text().map(|s| s.to_string_lossy()).unwrap_or_default();
        let cut = t.MaxWidth().unwrap_or(f64::INFINITY).is_finite();
        let mut known = self.header.title.borrow_mut();
        if !cut {
            // (Its column fits what it holds: uncut, it is as wide as it needs.)
            *known = (text, t.DesiredSize().map(|s| s.Width as f64).unwrap_or(0.0));
        } else if known.0 != text {
            // (Cut short, it is as wide as what is left of it, which is not its width.)
            let _ = t.SetMaxWidth(f64::INFINITY);
            return None;
        }
        Some(known.1)
    }

    /// Cuts the view's name short if it is wider than `room`, or shows it whole.
    fn cut_title(&self, whole: f64, room: f64, scale: f64) {
        let cap = if whole <= room + 0.5 { f64::INFINITY } else { room.max(TITLE_LEAST * scale) };
        let now = self.view_title.MaxWidth().unwrap_or(f64::INFINITY);
        let differs = if cap.is_finite() && now.is_finite() { (cap - now).abs() > 0.5 } else { cap.is_finite() != now.is_finite() };
        if differs {
            let _ = self.view_title.SetMaxWidth(cap);
        }
    }

    /// Shows a tab that is in the More tabs menu, until the row is next fitted.
    pub fn reveal_tab(&self, tab: usize) {
        if let Some(t) = self.visual.tabs.borrow().get(tab)
            && t.Visibility() != Ok(Visibility::Visible)
        {
            let _ = t.SetVisibility(Visibility::Visible);
        }
    }

    /// The More tabs button's menu: the tabs there is no room for, in their order.
    fn show_tabs_menu(&self) {
        let (menu, items) = menu();
        let hidden = self.header.hidden.borrow().clone();
        let names = self.visual.tab_names.borrow().clone();
        for (tab, _) in hidden.iter().enumerate().filter(|(_, h)| **h) {
            let name = if tab == 0 {
                tr!("visual.tab.events.name", count = self.count_text())
            } else {
                names.get(tab - 1).cloned().unwrap_or_default()
            };
            add(
                &items,
                &text_item(&name, true, None, move || {
                    let t = app().visual.tabs.borrow().get(tab).cloned();
                    let Some(t) = t else { return };
                    let _ = t.SetIsChecked(Some(true));
                    // The focus goes to the tab, once the menu has given it back to the button:
                    // with the tab in the row, the button may go.
                    rt::spawn(async move {
                        rt::sleep(Duration::from_millis(60)).await;
                        let _ = t.Focus(FocusState::Programmatic);
                    });
                }),
            );
        }
        self.show_menu_under(&self.header.more, menu);
    }
}
