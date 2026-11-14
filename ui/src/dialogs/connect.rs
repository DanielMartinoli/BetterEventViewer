//! Connect to Another Computer: the computer's name, and whether to connect as another user.

use super::{Dialogs, checked, focus_select, set_text, text_of};
use crate::rt::{self, Local};
use crate::xaml::{find, load};
use windows_core::Interface;
use winui3::Microsoft::UI::Xaml::Controls::{Button, CheckBox, ContentDialogResult, StackPanel, TextBox};
use winui3::Microsoft::UI::Xaml::FrameworkElement;

impl Dialogs {
    /// The computer to connect to, and whether to connect as another user (the credentials
    /// are then asked for by the standard Windows Security prompt).
    pub async fn connect(&self, owner: isize) -> Option<(String, bool)> {
        let panel: StackPanel = load(
            r#"<StackPanel {NS} Spacing="16" Width="440">
                <TextBlock Text="$(connect.intro)" TextWrapping="Wrap" />
                <StackPanel Spacing="6">
                    <TextBlock Text="$(connect.name)" />
                    <Grid ColumnSpacing="8">
                        <Grid.ColumnDefinitions><ColumnDefinition Width="*" /><ColumnDefinition Width="Auto" /></Grid.ColumnDefinitions>
                        <TextBox x:Name="Computer" IsSpellCheckEnabled="False" PlaceholderText="$(connect.placeholder)"
                                 AutomationProperties.Name="$(connect.name)" AutomationProperties.IsRequiredForForm="True" VerticalAlignment="Center" />
                        <Button x:Name="Browse" Grid.Column="1" Content="$(button.browse)" MinWidth="96" VerticalAlignment="Stretch"
                                AutomationProperties.Name="$(connect.browse)" />
                    </Grid>
                </StackPanel>
                <StackPanel Spacing="2">
                    <CheckBox x:Name="Other" Content="$(connect.other)" AutomationProperties.HelpText="$(connect.other.hint)" />
                    <TextBlock FontSize="12" TextWrapping="Wrap" Margin="28,0,0,0" Foreground="{ThemeResource TextFillColorSecondaryBrush}"
                               Text="$(connect.other.hint)" />
                </StackPanel>
            </StackPanel>"#,
        )
        .ok()?;
        let fe: FrameworkElement = panel.cast().ok()?;
        let computer: TextBox = find(&fe, "Computer");
        let other: CheckBox = find(&fe, "Other");
        {
            let c = Local::new(computer.clone());
            let b: Button = find(&fe, "Browse");
            rt::keep(b.Click(move |_, _| {
                let c = c.get().clone();
                rt::spawn(async move {
                    let picked = rt::sta(move || crate::platform::pick_computer(owner)).await;
                    if let Ok(Some(name)) = picked {
                        set_text(&c, name.trim_start_matches('\\'));
                    }
                });
                Ok(())
            }));
        }
        let d = self.create(tr!("connect.title"), &panel.cast().unwrap(), Some(tr!("button.connect")), tr!("button.cancel"), None);
        let _ = d.SetIsPrimaryButtonEnabled(false);
        {
            local!(computer, d);
            rt::keep(computer.get().clone().TextChanged(move |_, _| {
                let name = text_of(computer.get());
                let _ = d.get().SetIsPrimaryButtonEnabled(!name.trim().trim_start_matches('\\').is_empty());
                Ok(())
            }));
        }
        {
            local!(computer);
            rt::keep(d.Opened(move |_, _| {
                focus_select(computer.get());
                Ok(())
            }));
        }
        if self.show(&d).await != ContentDialogResult::Primary {
            return None;
        }
        let name = text_of(&computer).trim().trim_start_matches('\\').to_string();
        if name.is_empty() {
            return None;
        }
        Some((name, checked(&other)))
    }
}
