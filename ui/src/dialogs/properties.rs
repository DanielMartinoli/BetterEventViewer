//! Log Properties: a log's details and, for administrators, its settings.

use super::{Dialogs, PropsAction, checked, set_checked};
use crate::overview::size_text;
use crate::rt::{self, Local};
use crate::xaml::{esc, find, load};
use evtcore::channels::{ChannelConfig, FullPolicy, LogInfo};
use std::rc::Rc;
use windows_core::{HSTRING, Interface};
use winui3::Microsoft::UI::Xaml::Controls::{Button, CheckBox, ContentDialogResult, NumberBox, RadioButton, StackPanel, TextBlock};
use winui3::Microsoft::UI::Xaml::{FrameworkElement, Visibility};

impl Dialogs {
    /// Log details and settings. `editable` is false without administrator rights; the
    /// dialog then says so and offers to restart elevated (`elevate` is called).
    #[allow(clippy::too_many_arguments)]
    pub async fn log_properties(
        &self,
        display: &str,
        full_name: &str,
        info: Option<&LogInfo>,
        config: Option<&ChannelConfig>,
        editable: bool,
        format_time: &dyn Fn(u64) -> String,
        elevate: Option<Rc<dyn Fn()>>,
    ) -> Option<PropsAction> {
        let t = |ft: u64| if ft == 0 { "—".to_string() } else { format_time(ft) };
        let size = info
            .map(|i| tr!("props.size.value", size = size_text(i.file_size), bytes = crate::nav::thousands(i.file_size)))
            .unwrap_or_else(|| "—".into());
        let records = info.map(|i| crate::nav::thousands(i.records)).unwrap_or_else(|| "—".into());
        let path = config.map(|c| c.log_path.clone()).filter(|p| !p.is_empty()).unwrap_or_else(|| full_name.to_string());
        let kind = config.map(|c| c.kind.name()).unwrap_or(tr!("logtype.saved"));
        let notice = if config.is_some() && !editable {
            r#"<InfoBar IsOpen="True" IsClosable="False" Severity="Informational" Title="$(props.readonly)"
                        Message="$(props.readonly.message)">
                    <InfoBar.ActionButton><Button x:Name="Elevate" Content="$(props.elevate)" HorizontalAlignment="Right" /></InfoBar.ActionButton>
                </InfoBar>"#
        } else {
            ""
        };
        let config_xaml = if config.is_some() {
            r#"<Border Height="1" Background="{ThemeResource DividerStrokeColorDefaultBrush}" />
                <CheckBox x:Name="Enabled" Content="$(props.enable)" />
                <NumberBox x:Name="MaxSize" Header="$(props.maxsize)" SpinButtonPlacementMode="Inline" Minimum="1028" Maximum="17179869184"
                           SmallChange="64" LargeChange="1024" MinWidth="260" HorizontalAlignment="Left" />
                <StackPanel>
                    <TextBlock x:Name="FullLabel" Text="$(props.full)" Margin="0,0,0,4" TextWrapping="Wrap" />
                    <RadioButton x:Name="Overwrite" Content="$(props.full.overwrite)" GroupName="full" />
                    <RadioButton x:Name="Archive" Content="$(props.full.archive)" GroupName="full" />
                    <RadioButton x:Name="Keep" Content="$(props.full.keep)" GroupName="full" />
                </StackPanel>
                <TextBlock x:Name="Note" Style="{StaticResource Hint}" />"#
        } else {
            ""
        };
        let row = |i: usize, label: &str, value: &str| {
            format!(
                r#"<TextBlock Grid.Row="{i}" Text="{}" Style="{{StaticResource FieldLabel}}" /><TextBlock Grid.Row="{i}" Grid.Column="1" Text="{}" Style="{{StaticResource FieldValue}}" />"#,
                esc(label),
                esc(value)
            )
        };
        let fields = [
            (tr!("props.name"), full_name.to_string()),
            (tr!("props.path"), path),
            (tr!("props.type"), kind.to_string()),
            (tr!("props.size"), size),
            (tr!("props.events"), records),
            (tr!("props.created"), info.map(|i| t(i.created)).unwrap_or_default()),
            (tr!("props.modified"), info.map(|i| t(i.written)).unwrap_or_default()),
            (tr!("props.accessed"), info.map(|i| t(i.accessed)).unwrap_or_default()),
        ];
        let rows: String = fields.iter().enumerate().map(|(i, (l, v))| row(i, l, v)).collect();
        let row_defs: String = fields.iter().map(|_| r#"<RowDefinition Height="Auto" />"#).collect();
        let width = self.room(560.0, 600.0).0;
        let panel: StackPanel = load(&format!(
            r#"<StackPanel {{NS}} Spacing="16" Width="{width}">
                {notice}
                <Grid ColumnSpacing="16" RowSpacing="6">
                    <Grid.ColumnDefinitions><ColumnDefinition Width="Auto" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
                    <Grid.RowDefinitions>{row_defs}</Grid.RowDefinitions>
                    {rows}
                </Grid>
                {config_xaml}
            </StackPanel>"#
        ))
        .ok()?;
        let fe: FrameworkElement = panel.cast().ok()?;
        let title = tr!("props.title", name = display);
        let Some(c) = config else {
            let d = self.create(&title, &panel.cast().unwrap(), None, tr!("button.close"), Some(640.0));
            self.show(&d).await;
            return None;
        };
        let enabled: CheckBox = find(&fe, "Enabled");
        let max: NumberBox = find(&fe, "MaxSize");
        let radios: [RadioButton; 3] = [find(&fe, "Overwrite"), find(&fe, "Archive"), find(&fe, "Keep")];
        let note: TextBlock = find(&fe, "Note");
        set_checked(&enabled, c.enabled);
        let _ = max.SetValue((c.max_size / 1024) as f64);
        let idx = match c.full_policy() {
            FullPolicy::Overwrite => 0,
            FullPolicy::Archive => 1,
            FullPolicy::DoNotOverwrite => 2,
        };
        set_checked(&radios[idx], true);
        let note_text = if editable && c.kind.is_trace() { tr!("props.trace.note") } else { "" };
        let _ = note.SetText(&HSTRING::from(note_text));
        let _ = note.SetVisibility(if note_text.is_empty() { Visibility::Collapsed } else { Visibility::Visible });
        let controls: Vec<winui3::Microsoft::UI::Xaml::Controls::Control> =
            [enabled.cast(), max.cast()].into_iter().chain(radios.iter().map(|r| r.cast())).filter_map(Result::ok).collect();
        for e in &controls {
            let _ = e.SetIsEnabled(editable);
        }
        let d = if editable {
            let d = self.create(&title, &panel.cast().unwrap(), Some(tr!("button.save")), tr!("button.cancel"), Some(640.0));
            let _ = d.SetSecondaryButtonText(&HSTRING::from(tr!("props.clearlog")));
            d
        } else {
            self.create(&title, &panel.cast().unwrap(), None, tr!("button.close"), Some(640.0))
        };
        if let (false, Some(elevate)) = (editable, elevate) {
            let b: Button = find(&fe, "Elevate");
            let f = Local::new(elevate);
            rt::keep(b.Click(move |_, _| {
                (f.get())();
                Ok(())
            }));
        }
        match self.show(&d).await {
            ContentDialogResult::Primary => {
                let policy = if checked(&radios[1]) {
                    FullPolicy::Archive
                } else if checked(&radios[2]) {
                    FullPolicy::DoNotOverwrite
                } else {
                    FullPolicy::Overwrite
                };
                let kb = max.Value().unwrap_or((c.max_size / 1024) as f64);
                let kb = if kb.is_nan() { (c.max_size / 1024) as f64 } else { kb };
                // The log service needs a multiple of 64 KB.
                let bytes = ((kb.max(1028.0) as u64 * 1024).div_ceil(65536)) * 65536;
                Some(PropsAction::Apply { enabled: checked(&enabled), max_size: bytes, policy })
            }
            ContentDialogResult::Secondary => Some(PropsAction::Clear),
            _ => None,
        }
    }
}
