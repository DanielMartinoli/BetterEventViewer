//! The layout for a small window. In a narrow one the level chips drop their counts (the
//! tooltips keep them; they do sooner when a log's tabs share their row), and the title bar
//! is Task Manager's: no name, and the search box is a button beside the icon that opens the
//! box while it is used. The preview pane moves below the list when beside it the list
//! would be too narrow, and steps aside only when the list would be too short even then (a
//! double-click still opens an event's properties). None of this changes a setting; it
//! follows the window's size.

use std::time::Duration;

use windows_core::Interface;
use winui3::Microsoft::UI::Xaml::Controls::Button;
use winui3::Microsoft::UI::Xaml::{FocusState, FrameworkElement};

use crate::overview::Panel;
use crate::rt;
use crate::window::{Main, app};
use crate::xaml::{find, visibility};

/// The smallest window, in DIPs: the log tree beside a list that still shows a few columns.
pub const MIN_WIDTH: f64 = 640.0;
pub const MIN_HEIGHT: f64 = 440.0;

/// The toolbar width (DIPs, at the standard text size) below which the chips condense. The
/// full toolbar is the buttons (about 230), the chips with counts (up to about 330) and room
/// for the view's title.
const CHIPS_BELOW: f64 = 800.0;
/// A log's tabs are in the same row and need their own width more, but the title gives way
/// to them first: of its room (about 240) it keeps only this much before the chips condense.
const TITLE_BESIDE_TABS: f64 = 100.0;
const TITLE_ROOM: f64 = 240.0;
/// The room the event list keeps beside the preview pane before the pane moves below it:
/// enough for the default columns up to Event ID. (With the log tree and the pane at its
/// usual width, the pane is beside the list from about 1500 DIPs, a 1080p screen at 125%;
/// on 1280 and 1366 DIP screens it is below, as in Event Viewer.)
pub const LIST_MIN_WIDTH: f64 = 640.0;
/// The room the event list keeps above the preview pane before the pane steps aside.
pub const LIST_MIN_HEIGHT: f64 = 160.0;
/// The least height the preview pane is useful at (its header, tabs and a few lines).
const PANE_MIN_HEIGHT: f64 = 180.0;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Compact {
    /// The window is narrow: the level chips show their icons only, the title bar has no
    /// name and the search box is a button until it is used.
    pub chips: bool,
    /// The level chips show their icons only: the window is narrow, or the toolbar's row is
    /// for the view's tabs too and has too little room for the counts beside them.
    pub chip_icons: bool,
    /// The preview pane, set to be on the right, would squeeze the list there: it goes below.
    pub preview_below: bool,
    /// The preview pane would squeeze the list even below it.
    pub preview: bool,
}

impl Main {
    pub(crate) fn wire_compact(&self) -> windows_core::Result<()> {
        let fe: FrameworkElement = self.root.cast()?;
        // (The projection has no SizeChanged. apply_compact changes nothing unless the
        // outcome differs, so running it after each layout pass is cheap and settles.)
        fe.LayoutUpdated(|_, _| {
            app().apply_compact();
            Ok(())
        })?
        .forget();
        find::<Button>(&fe, "SearchToggle")
            .Click(|_, _| {
                app().focus_search();
                Ok(())
            })?
            .forget();
        // Leaving the search box (or its options button) folds it back into the button.
        let leave = |_: windows_core::Ref<windows_core::IInspectable>,
                     _: windows_core::Ref<winui3::Microsoft::UI::Xaml::RoutedEventArgs>| {
            rt::spawn(async {
                // Once focus has settled: it may have moved to the options button or its menu.
                rt::sleep(Duration::from_millis(60)).await;
                app().fold_search();
            });
            Ok(())
        };
        // However it gets focus (Tab, F6), the box is in use.
        rt::keep(self.search.GotFocus(|_, _| {
            app().search_open.set(true);
            Ok(())
        }));
        rt::keep(self.search.LostFocus(leave));
        rt::keep(find::<Button>(&fe, "SearchOptions").LostFocus(leave));
        Ok(())
    }

    /// Works out what the window has room for and lays the toolbar and panes out to fit.
    pub fn apply_compact(&self) {
        let toolbar = self.root.ActualWidth().unwrap_or(0.0);
        if toolbar <= 0.0 {
            return;
        }
        let scale = self.text_scale.get().max(1.0);
        let w = self.preview_size.get().1;
        // (The pane is inside main_area, so where it goes does not change these sizes.)
        let fits_right = self.main_area.ActualWidth().unwrap_or(f64::MAX) - w - 4.0 >= LIST_MIN_WIDTH;
        // Below, the pane gives up height before it steps aside (`preview_height`).
        let fits_below = self.main_area.ActualHeight().unwrap_or(f64::MAX) - PANE_MIN_HEIGHT - 4.0 >= LIST_MIN_HEIGHT;
        let right = self.preview_right.get();
        let preview_below = right && !fits_right;
        let preview = !(right && fits_right) && !fits_below;
        let chips = toolbar < CHIPS_BELOW * scale;
        let tabs = self.visual_tabs_width();
        let chip_icons = chips || (tabs > 0.0 && toolbar < (CHIPS_BELOW - TITLE_ROOM + TITLE_BESIDE_TABS) * scale + tabs);
        let new = Compact { chips, chip_icons, preview_below, preview };
        let old = self.compact.replace(new);
        if !new.preview {
            self.preview_forced.set(false);
        }
        if new.chip_icons != old.chip_icons {
            self.update_chips();
        }
        if new.chips != old.chips {
            // The title bar keeps its icon; the search button takes the name's place.
            let title = if new.chips { "" } else { tr!("app.name") };
            crate::xaml::set(&self.theme_row, "Title", &crate::rt::bstr(title));
            self.update_search_glyph();
            self.apply_search_layout();
        }
        let height_changed = !self.preview_on_right()
            && self.preview_row.Height().map(|r| (r.Value - self.preview_height()).abs() > 0.5 && r.Value > 0.0).unwrap_or(false);
        if (new.preview, new.preview_below) != (old.preview, old.preview_below) || height_changed {
            self.apply_preview_layout();
        }
        // While the pane does not fit beside the list, Settings' Preview Pane on the Right
        // changes nothing (the pane is below either way, or hidden), so it is greyed out
        // there. It keeps its state: what a wider window will do.
        if self.view.fits_right.replace(fits_right) != fits_right {
            self.sync_settings_row();
        }
        // The Overview has layouts of its own for the width it is given.
        self.fit_overview();
        // So does a visualisation: fewer tiles fit on a line of a narrow tab.
        self.fit_visual();
    }

    /// Where the preview pane is now: on the right if it is set to be and fits there.
    pub fn preview_on_right(&self) -> bool {
        self.preview_right.get() && !self.compact.get().preview_below
    }

    /// The preview pane's height below the list: its own, or less in a short window, so the
    /// list keeps its room.
    pub fn preview_height(&self) -> f64 {
        let room = self.main_area.ActualHeight().unwrap_or(0.0) - LIST_MIN_HEIGHT - 4.0;
        let h = self.preview_size.get().0;
        if room > 0.0 { h.min(room).max(PANE_MIN_HEIGHT) } else { h }
    }

    /// The preview pane steps aside, unless it was turned on while the window was this small.
    pub fn preview_squeezed(&self) -> bool {
        self.compact.get().preview && !self.preview_forced.get()
    }

    /// The search box, or in a narrow window the button that stands for it, and the level
    /// chips: there for an event list only (a visualisation has the search, not the chips:
    /// its rows are not events of one level). The box stays open while it has text, so a
    /// search in force is never hidden.
    pub fn apply_search_layout(&self) {
        let table = self.overview.panel.get() == Panel::Table;
        let has_text = self.search.Text().map(|t| !t.is_empty()).unwrap_or(false);
        let open = !self.compact.get().chips || self.search_open.get() || has_text;
        let _ = find::<FrameworkElement>(&self.root, "SearchArea").SetVisibility(visibility(table && open));
        let _ = find::<FrameworkElement>(&self.root, "SearchToggle").SetVisibility(visibility(table && !open));
        let _ = find::<FrameworkElement>(&self.root, "Chips").SetVisibility(visibility(table && !self.visual.is_active()));
    }

    /// Opens the search box if it is folded into its button.
    pub fn open_search(&self) {
        if !self.search_open.get() {
            self.search_open.set(true);
            self.apply_search_layout();
        }
    }

    /// Folds the search box back into its button once it is left empty.
    fn fold_search(&self) {
        if !self.search_open.get() {
            return;
        }
        let options: Button = find(&self.root, "SearchOptions");
        let focused = |s: windows_core::Result<FocusState>| s.is_ok_and(|s| s != FocusState::Unfocused);
        let menu_open = self.context_menu.borrow().as_ref().is_some_and(|m| m.IsOpen().unwrap_or(false));
        if focused(self.search.FocusState()) || focused(options.FocusState()) || menu_open {
            return;
        }
        self.search_open.set(false);
        self.apply_search_layout();
    }
}
