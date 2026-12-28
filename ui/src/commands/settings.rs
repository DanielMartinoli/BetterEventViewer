//! Settings: what shows (panes, the status bar, which logs the tree lists), how times are
//! written, and the theme. A change applies at once; the dialog has nothing to confirm.

use crate::rt::{self, Local, bbox, unbox_bool};
use crate::settings;
use crate::window::{Main, app};
use crate::xaml::{self, find, load, visibility};
use std::rc::Rc;
use windows_core::Interface;
use winui3::Microsoft::UI::Xaml::Controls::ComboBox;
use winui3::Microsoft::UI::Xaml::{FrameworkElement, UIElement, Visibility};

const THEMES: [&str; 3] = ["Default", "Light", "Dark"];

/// A setting that is on or off: a card with its name and a switch. The switch is bound both
/// ways to `id` in the dialog's row (ToggleSwitch is not in the projection). The name beside
/// it is the switch's own name too, so screen readers are told it once. `extra` is markup for
/// under the name, and attributes for the switch.
fn switch(id: &str, label_key: &str, extra: (&str, &str)) -> String {
    let (under, attributes) = extra;
    format!(
        r#"<Grid Style="{{StaticResource SettingCard}}">
            <Grid.ColumnDefinitions><ColumnDefinition Width="*" /><ColumnDefinition Width="Auto" /></Grid.ColumnDefinitions>
            <StackPanel VerticalAlignment="Center">
                <TextBlock Text="$({label_key})" TextWrapping="Wrap" AutomationProperties.AccessibilityView="Raw" />
                {under}
            </StackPanel>
            <ToggleSwitch x:Name="{id}" Grid.Column="1" IsOn="{{Binding [{id}], Mode=TwoWay}}" {attributes} OnContent="" OffContent="" MinWidth="0"
                          VerticalAlignment="Center" AutomationProperties.Name="$({label_key})" />
        </Grid>"#
    )
}

/// The Preview pane on the right switch says why it is greyed out while it is.
const NARROW: (&str, &str) = (
    r#"<TextBlock Text="$(settings.show.previewright.narrow)" Style="{StaticResource Hint}" Visibility="{Binding [RightHint]}" />"#,
    r#"IsEnabled="{Binding [FitsRight]}""#,
);

impl Main {
    pub async fn show_settings(self: Rc<Self>) {
        if self.dialogs.is_open() {
            return;
        }
        let row = xaml::row(&[
            ("TreePane", bbox(self.view.tree_pane.get())),
            ("PreviewPane", bbox(self.view.preview_pane.get())),
            ("PreviewRight", bbox(self.preview_right.get())),
            ("FitsRight", bbox(true)),
            ("RightHint", bbox(Visibility::Collapsed)),
            ("StatusBar", bbox(self.view.status_bar.get())),
            ("Analytic", bbox(self.nav.show_trace.get())),
            ("HideEmpty", bbox(self.nav.hide_empty.get())),
            ("Milliseconds", bbox(self.show_ms.get())),
            ("Utc", bbox(self.utc.get())),
            ("AiInsights", bbox(settings::get_bool(settings::key::AI_INSIGHTS, true))),
        ]);
        // AI insights: what Windows says of its language model on this computer, under the
        // switch; the switch is greyed out where the model can't be used.
        let model = crate::ai::availability();
        let ai_hint = format!(r#"<TextBlock Text="$({})" Style="{{StaticResource Hint}}" />"#, availability_key(model));
        let ai_enabled = if model.usable() { "" } else { r#"IsEnabled="False""# };
        let (width, _) = self.dialogs.room(520.0, 600.0);
        let none = ("", "");
        let markup = format!(
            r#"<StackPanel {{NS}} Width="{width}" Spacing="4">
                <TextBlock Text="$(settings.appearance)" Style="{{StaticResource Section}}" />
                <Grid Style="{{StaticResource SettingCard}}">
                    <Grid.ColumnDefinitions><ColumnDefinition Width="*" /><ColumnDefinition Width="Auto" /></Grid.ColumnDefinitions>
                    <TextBlock Text="$(settings.theme)" VerticalAlignment="Center" TextWrapping="Wrap" AutomationProperties.AccessibilityView="Raw" />
                    <ComboBox x:Name="Theme" Grid.Column="1" MinWidth="180" VerticalAlignment="Center" AutomationProperties.Name="$(settings.theme)">
                        <ComboBoxItem Content="$(settings.theme.system)" />
                        <ComboBoxItem Content="$(settings.theme.light)" />
                        <ComboBoxItem Content="$(settings.theme.dark)" />
                    </ComboBox>
                </Grid>
                <TextBlock Text="$(settings.layout)" Style="{{StaticResource Section}}" Margin="0,12,0,0" />
                {tree}{preview}{right}{status}
                <TextBlock Text="$(settings.logs)" Style="{{StaticResource Section}}" Margin="0,12,0,0" />
                {analytic}{empty}
                <TextBlock Text="$(settings.times)" Style="{{StaticResource Section}}" Margin="0,12,0,0" />
                {ms}{utc}
                <TextBlock Text="$(settings.ai)" Style="{{StaticResource Section}}" Margin="0,12,0,0" />
                {ai}
            </StackPanel>"#,
            tree = switch("TreePane", "settings.show.tree", none),
            preview = switch("PreviewPane", "settings.show.preview", none),
            right = switch("PreviewRight", "settings.show.previewright", NARROW),
            status = switch("StatusBar", "settings.show.statusbar", none),
            analytic = switch("Analytic", "settings.logs.analytic", none),
            empty = switch("HideEmpty", "settings.logs.hideempty", none),
            ms = switch("Milliseconds", "settings.times.ms", none),
            utc = switch("Utc", "settings.times.utc", none),
            ai = switch("AiInsights", "settings.ai.offer", (&ai_hint, ai_enabled)),
        );
        let Ok(panel) = load::<FrameworkElement>(&markup) else { return };
        let _ = panel.SetDataContext(&row);

        let theme: ComboBox = find(&panel, "Theme");
        let current = self.view.theme.borrow().clone();
        let _ = theme.SetSelectedIndex(THEMES.iter().position(|t| *t == current).unwrap_or(0) as i32);
        {
            let combo = Local::new(theme.clone());
            let chosen = Local::new(std::cell::Cell::new(theme.SelectedIndex().unwrap_or(0)));
            rt::keep(theme.SelectionChanged(move |_, _| {
                let i = combo.get().SelectedIndex().unwrap_or(-1);
                // (Not the selection put back below.)
                if !(0..3).contains(&i) || chosen.get().replace(i) == i {
                    return Ok(());
                }
                app().apply_theme(THEMES[i as usize]);
                settings::set(settings::key::THEME, THEMES[i as usize]);
                // The box keeps the old theme's text colour for what it shows, which cannot be
                // read on the new theme's background: selecting it again draws it afresh.
                let combo = Local::new(combo.get().clone());
                rt::spawn(async move {
                    rt::sleep(std::time::Duration::from_millis(150)).await;
                    let _ = combo.get().SetSelectedIndex(-1);
                    let _ = combo.get().SetSelectedIndex(i);
                });
                Ok(())
            }));
        }
        // A switch writes its entry of the row: apply what changed.
        let changed = {
            let map = Local::new(row.clone());
            // (FitsRight and RightHint are written by the window, not by a switch: they are not
            // booleans a switch set, and apply_setting passes them by.)
            row.MapChanged(move |_, args| {
                if let Some(key) = args.as_ref().and_then(|a| a.Key().ok())
                    && let Some(on) = xaml::get(map.get(), &key.to_string_lossy()).and_then(|v| unbox_bool(&v))
                {
                    app().apply_setting(&key.to_string_lossy(), on);
                }
            })
        };
        let Ok(content) = panel.cast::<UIElement>() else { return };
        let d = self.dialogs.create(tr!("toolbar.settings"), &content, None, tr!("button.close"), Some(620.0));
        *self.view.settings_row.borrow_mut() = Some(row);
        self.sync_settings_row();
        self.dialogs.show(&d).await;
        *self.view.settings_row.borrow_mut() = None;
        drop(changed);
    }

    /// What the open Settings dialog shows of the window's own state: whether the preview
    /// pane fits beside the list (compact.rs).
    pub(crate) fn sync_settings_row(&self) {
        if let Some(row) = self.view.settings_row.borrow().as_ref() {
            let fits = self.view.fits_right.get();
            xaml::set(row, "FitsRight", &bbox(fits));
            xaml::set(row, "RightHint", &bbox(visibility(!fits)));
        }
    }

    fn apply_setting(&self, key: &str, on: bool) {
        match key {
            "TreePane" => {
                self.view.tree_pane.set(on);
                self.apply_view_toggles();
            }
            "PreviewPane" => {
                self.view.preview_pane.set(on);
                // Turned on in a window too small for it: shown all the same (it was asked for).
                self.preview_forced.set(on && self.compact.get().preview);
                self.apply_view_toggles();
            }
            "PreviewRight" => {
                self.preview_right.set(on);
                // Whether the pane fits depends on which side it is on.
                self.apply_compact();
                self.apply_preview_layout();
            }
            "StatusBar" => {
                self.view.status_bar.set(on);
                self.apply_view_toggles();
            }
            "Analytic" => {
                self.nav.show_trace.set(on);
                self.build_tree();
            }
            "HideEmpty" => {
                self.nav.hide_empty.set(on);
                self.rebuild_flat();
            }
            "Milliseconds" => {
                self.show_ms.set(on);
                settings::set_bool(settings::key::SHOW_MILLISECONDS, on);
                self.refresh_rows();
            }
            "Utc" => {
                self.utc.set(on);
                settings::set_bool(settings::key::UTC_TIMES, on);
                self.refresh_rows();
            }
            "AiInsights" => settings::set_bool(settings::key::AI_INSIGHTS, on),
            _ => {}
        }
    }
}

/// The line under the AI insights switch: what Windows says of its language model here.
fn availability_key(model: crate::ai::Availability) -> &'static str {
    use crate::ai::Availability::*;
    match model {
        Ready => "settings.ai.ready",
        NotReadyYet => "settings.ai.download",
        NotSupported => "settings.ai.unsupported",
        OsUpdateNeeded => "settings.ai.update",
        TurnedOff => "settings.ai.off",
        NotPackaged => "settings.ai.unpackaged",
        Unknown => "settings.ai.unknown",
    }
}
