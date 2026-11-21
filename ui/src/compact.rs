//! The layout for a small window. As the window narrows, the toolbar gives up space in
//! steps: the search box becomes a button (it opens again when used), then the level chips
//! drop their counts (the tooltips keep them). The preview pane moves below the list when
//! beside it the list would be too narrow, and steps aside only when the list would be too
//! short even then (a double-click still opens an event's properties). None of this changes
//! a setting; it follows the window's size.

use std::time::Duration;

use windows_core::Interface;
use winui3::Microsoft::UI::Xaml::Controls::Button;
use winui3::Microsoft::UI::Xaml::{FocusState, FrameworkElement, Visibility};

use crate::overview::Panel;
use crate::rt;
use crate::window::{Main, app};
use crate::xaml::find;

/// The smallest window, in DIPs: the log tree beside a list that still shows a few columns.
pub const MIN_WIDTH: f64 = 640.0;
pub const MIN_HEIGHT: f64 = 440.0;

/// Toolbar widths (DIPs, at the standard text size) below which it condenses. The full
/// toolbar is the buttons (about 270), the chips with counts (up to about 330), the search
/// box (370) and room for the view's title; without the search box it is about 800.
const SEARCH_BELOW: f64 = 1140.0;
const CHIPS_BELOW: f64 = 800.0;
/// The room the event list keeps beside the preview pane before the pane moves below it:
/// enough for the default columns up to Event ID. (With the log tree and the pane at its
/// usual width, the pane is beside the list from about 1500 DIPs, a 1080p screen at 125%;
/// on 1280 and 1366 DIP screens it is below, as in Event Viewer.)
pub const LIST_MIN_WIDTH: f64 = 640.0;
/// The room the event list keeps above the preview pane before the pane steps aside.
pub const LIST_MIN_HEIGHT: f64 = 160.0;
/// The least height the preview pane is useful at (its header, tabs and a few lines).
const PANE_MIN_HEIGHT: f64 = 180.0;
const SEARCH_WIDTH: f64 = 360.0;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Compact {
    /// The search box is a button until it is used.
    pub search: bool,
    /// The level chips show their icons only.
    pub chips: bool,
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
        // However it gets focus (Tab, a click), the box is in use: it stays open even if
        // its text is deleted.
        rt::keep(self.search.GotFocus(|_, _| {
            app().search_open.set(true);
            Ok(())
        }));
        rt::keep(self.search.TextChanged(|_, _| {
            app().apply_search_layout();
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
        let new = Compact { search: toolbar < SEARCH_BELOW * scale, chips: toolbar < CHIPS_BELOW * scale, preview_below, preview };
        let old = self.compact.replace(new);
        if !new.preview {
            self.preview_forced.set(false);
        }
        if new.chips != old.chips {
            self.update_chips();
        }
        let height_changed = !self.preview_on_right()
            && self.preview_row.Height().map(|r| (r.Value - self.preview_height()).abs() > 0.5 && r.Value > 0.0).unwrap_or(false);
        if (new.preview, new.preview_below) != (old.preview, old.preview_below) || height_changed {
            self.apply_preview_layout();
        }
        // While the pane does not fit beside the list, the View menu's Preview Pane on the
        // Right changes nothing (the pane is below either way, or hidden), so it is greyed out
        // until it counts again. It keeps its tick: what a wider window will do.
        if let Some(item) = &self.menu_items.borrow().preview_right
            && item.IsEnabled().unwrap_or(true) != fits_right
        {
            let _ = item.SetIsEnabled(fits_right);
        }
        self.apply_search_layout();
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

    /// The search box, or the button that stands for it. The box stays open while it has
    /// text, so a search in force is never hidden.
    pub fn apply_search_layout(&self) {
        let fe: FrameworkElement = self.root.cast().unwrap();
        let table = self.overview.panel.get() == Panel::Table;
        let has_text = self.search.Text().map(|t| !t.is_empty()).unwrap_or(false);
        let compact = self.compact.get().search;
        let open = !compact || self.search_open.get() || has_text;
        let v = |b: bool| if b { Visibility::Visible } else { Visibility::Collapsed };
        let area: FrameworkElement = find(&fe, "SearchArea");
        let _ = area.SetVisibility(v(table && open));
        let _ = find::<FrameworkElement>(&fe, "SearchToggle").SetVisibility(v(table && !open));
        // Open in a narrow window, the box takes what the title can spare, and the chips step
        // aside while it is open if there is not room for both.
        let (width, chips) = if compact && open {
            let scale = self.text_scale.get().max(1.0);
            let tools = find::<FrameworkElement>(&fe, "Tools").ActualWidth().unwrap_or(0.0);
            // The options button, spacing and padding, and a little of the title.
            let room = self.root.ActualWidth().unwrap_or(0.0) - tools - 100.0 * scale;
            let chips: f64 = self
                .table
                .chips
                .iter()
                .filter(|c| c.Visibility() == Ok(Visibility::Visible))
                .map(|c| c.ActualWidth().ok().filter(|&w| w > 0.0).unwrap_or(46.0 * scale) + 3.0)
                .sum();
            let min = 160.0 * scale;
            if room - chips >= min { ((room - chips).min(SEARCH_WIDTH), true) } else { (room.clamp(min, SEARCH_WIDTH), false) }
        } else {
            (SEARCH_WIDTH, true)
        };
        let _ = find::<FrameworkElement>(&fe, "Chips").SetVisibility(v(table && chips));
        if area.Width().map(|w| (w - width).abs() > 0.5).unwrap_or(true) {
            let _ = area.SetWidth(width);
        }
    }

    /// Opens the search box if it is folded into its button.
    pub fn open_search(&self) {
        if self.compact.get().search && !self.search_open.get() {
            self.search_open.set(true);
            self.apply_search_layout();
        }
    }

    /// Folds the search box back into its button once it is left empty.
    fn fold_search(&self) {
        if !self.search_open.get() {
            return;
        }
        let fe: FrameworkElement = self.root.cast().unwrap();
        let options: Button = find(&fe, "SearchOptions");
        let focused = |s: windows_core::Result<FocusState>| s.is_ok_and(|s| s != FocusState::Unfocused);
        let menu_open = self.context_menu.borrow().as_ref().is_some_and(|m| m.IsOpen().unwrap_or(false));
        let has_text = self.search.Text().map(|t| !t.is_empty()).unwrap_or(false);
        if focused(self.search.FocusState()) || focused(options.FocusState()) || menu_open || has_text {
            return;
        }
        self.search_open.set(false);
        self.apply_search_layout();
    }
}
