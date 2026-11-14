//! Add/Remove Columns.

use super::{Dialogs, checked, set_checked};
use crate::rt::{self, Local};
use crate::table::{Col, ColState};
use crate::xaml::{esc, find, load};
use std::cell::Cell;
use std::rc::Rc;
use windows_core::Interface;
use winui3::Microsoft::UI::Xaml::Controls::{CheckBox, ContentDialogResult, StackPanel};
use winui3::Microsoft::UI::Xaml::FrameworkElement;

impl Dialogs {
    /// Add/Remove Columns. Returns the new columns; an empty list means the defaults
    /// (columns and widths).
    pub async fn columns(&self, current: &[ColState]) -> Option<Vec<ColState>> {
        let boxes: String = Col::ALL
            .iter()
            .enumerate()
            .map(|(i, c)| {
                format!(r#"<CheckBox x:Name="C{i}" Grid.Row="{}" Grid.Column="{}" Content="{}" />"#, i / 2, i % 2, esc(c.caption()))
            })
            .collect();
        let rows: String = (0..Col::ALL.len().div_ceil(2)).map(|_| r#"<RowDefinition Height="Auto" />"#).collect();
        let panel: StackPanel = load(&format!(
            r#"<StackPanel {{NS}} Spacing="12" Width="440">
                <TextBlock TextWrapping="Wrap" Text="$(columns.intro)" />
                <Grid ColumnSpacing="12">
                    <Grid.ColumnDefinitions><ColumnDefinition Width="*" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
                    <Grid.RowDefinitions>{rows}</Grid.RowDefinitions>
                    {boxes}
                </Grid>
                <Grid ColumnSpacing="12">
                    <Grid.ColumnDefinitions><ColumnDefinition Width="*" /><ColumnDefinition Width="Auto" /></Grid.ColumnDefinitions>
                    <TextBlock Style="{{StaticResource Hint}}" VerticalAlignment="Center" Text="$(columns.tip)" />
                    <HyperlinkButton x:Name="Defaults" Grid.Column="1" Content="$(columns.defaults)" VerticalAlignment="Top" />
                </Grid>
            </StackPanel>"#
        ))
        .ok()?;
        let fe: FrameworkElement = panel.cast().ok()?;
        let checks: Vec<CheckBox> = (0..Col::ALL.len()).map(|i| find(&fe, &format!("C{i}"))).collect();
        for (c, b) in Col::ALL.iter().zip(&checks) {
            set_checked(b, current.iter().any(|s| s.col == *c));
        }
        // Restore defaults ticks the default columns; OK then also restores their widths.
        let restored = Rc::new(Cell::new(false));
        {
            let (checks, restored) = (Local::new(checks.clone()), Local::new(restored.clone()));
            let b: winui3::Microsoft::UI::Xaml::Controls::HyperlinkButton = find(&fe, "Defaults");
            rt::keep(b.Click(move |_, _| {
                for (c, b) in Col::ALL.iter().zip(checks.get()) {
                    set_checked(b, crate::table::DEFAULT_COLUMNS.contains(c));
                }
                restored.get().set(true);
                Ok(())
            }));
        }
        let d = self.create(tr!("columns.title"), &panel.cast().unwrap(), Some(tr!("button.ok")), tr!("button.cancel"), None);
        if self.show(&d).await != ContentDialogResult::Primary {
            return None;
        }
        let wanted: Vec<Col> = Col::ALL.iter().zip(&checks).filter(|(_, b)| checked(*b)).map(|(c, _)| *c).collect();
        if restored.get() && wanted == crate::table::DEFAULT_COLUMNS.to_vec() {
            return Some(Vec::new());
        }
        // Keep the current order and widths; add new columns before Message.
        let mut out: Vec<ColState> = current.iter().filter(|s| wanted.contains(&s.col)).copied().collect();
        for c in wanted {
            if !out.iter().any(|s| s.col == c) {
                let at = out.iter().position(|s| s.col == Col::Message).unwrap_or(out.len());
                out.insert(at, ColState { col: c, width: c.default_width() });
            }
        }
        Some(out)
    }
}
