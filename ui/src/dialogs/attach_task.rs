//! Attach Task To This Event (or To This Log): the task's name and description, and the
//! program it runs when the event is logged.

use windows_core::Interface;
use winui3::Microsoft::UI::Xaml::Controls::{Button, ContentDialogResult, StackPanel, TextBlock, TextBox};
use winui3::Microsoft::UI::Xaml::{FrameworkElement, Visibility};

use super::{Dialogs, focus_select, set_text, text_of};
use crate::platform::tasks::{Action, EventTrigger};
use crate::rt::{self, Local};
use crate::xaml::{esc, find, load};

/// What the dialog asks for.
#[derive(Clone, Debug, Default)]
pub struct TaskForm {
    pub name: String,
    pub description: String,
    pub action: Action,
}

impl Dialogs {
    /// Asks for the task to attach to `trigger`, starting from `form`, and showing `error`
    /// (the reason the last attempt failed) when there is one.
    pub async fn attach_task(&self, owner: isize, trigger: &EventTrigger, form: &TaskForm, error: Option<&str>) -> Option<TaskForm> {
        let what = match (&trigger.source, trigger.event_id) {
            (Some(source), Some(id)) => tr!("task.trigger.event", log = trigger.log, source = source, id = id),
            _ => tr!("task.trigger.log", log = trigger.log),
        };
        let panel: StackPanel = load(&format!(
            r#"<StackPanel {{NS}} Spacing="14" Width="480">
                <StackPanel Spacing="4">
                    <TextBlock Text="$(task.when)" Style="{{StaticResource FieldLabel}}" />
                    <TextBlock Text="{what}" TextWrapping="Wrap" IsTextSelectionEnabled="True" />
                </StackPanel>
                <TextBox x:Name="Name" Header="$(task.name)" IsSpellCheckEnabled="False" AutomationProperties.IsRequiredForForm="True" />
                <TextBox x:Name="Description" Header="$(task.description)" PlaceholderText="$(filter.optional)" />
                <StackPanel Spacing="6">
                    <TextBlock Text="$(task.program)" />
                    <Grid ColumnSpacing="8">
                        <Grid.ColumnDefinitions><ColumnDefinition Width="*" /><ColumnDefinition Width="Auto" /></Grid.ColumnDefinitions>
                        <TextBox x:Name="Program" IsSpellCheckEnabled="False" AutomationProperties.Name="$(task.program)"
                                 AutomationProperties.IsRequiredForForm="True" PlaceholderText="C:\Tools\notify.exe" VerticalAlignment="Center" />
                        <Button x:Name="Browse" Grid.Column="1" Content="$(button.browse)" MinWidth="96" VerticalAlignment="Stretch"
                                AutomationProperties.Name="$(task.browse)" />
                    </Grid>
                </StackPanel>
                <Grid ColumnSpacing="12">
                    <Grid.ColumnDefinitions><ColumnDefinition Width="*" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
                    <TextBox x:Name="Arguments" Header="$(task.arguments)" PlaceholderText="$(filter.optional)" IsSpellCheckEnabled="False" />
                    <TextBox x:Name="StartIn" Grid.Column="1" Header="$(task.startin)" PlaceholderText="$(filter.optional)" IsSpellCheckEnabled="False" />
                </Grid>
                <TextBlock Style="{{StaticResource Hint}}" Text="$(task.hint)" />
                <Grid x:Name="ErrorRow" ColumnSpacing="8" Visibility="Collapsed">
                    <Grid.ColumnDefinitions><ColumnDefinition Width="Auto" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
                    <TextBlock Text="&#xE783;" Style="{{StaticResource Glyph}}" VerticalAlignment="Top" Margin="0,3,0,0" Foreground="{{ThemeResource SystemFillColorCriticalBrush}}" />
                    <TextBlock x:Name="Error" Grid.Column="1" Foreground="{{ThemeResource SystemFillColorCriticalBrush}}" TextWrapping="Wrap"
                               IsTextSelectionEnabled="True" AutomationProperties.LiveSetting="Assertive" />
                </Grid>
            </StackPanel>"#,
            what = esc(&what)
        ))
        .ok()?;
        let fe: FrameworkElement = panel.cast().ok()?;
        let name: TextBox = find(&fe, "Name");
        let description: TextBox = find(&fe, "Description");
        let program: TextBox = find(&fe, "Program");
        let arguments: TextBox = find(&fe, "Arguments");
        let start_in: TextBox = find(&fe, "StartIn");
        set_text(&name, &form.name);
        set_text(&description, &form.description);
        set_text(&program, &form.action.program);
        set_text(&arguments, &form.action.arguments);
        set_text(&start_in, &form.action.start_in);
        if let Some(e) = error {
            let _ = find::<TextBlock>(&fe, "Error").SetText(&windows_core::HSTRING::from(e));
            let _ = find::<FrameworkElement>(&fe, "ErrorRow").SetVisibility(Visibility::Visible);
        }
        {
            let p = Local::new(program.clone());
            let b: Button = find(&fe, "Browse");
            rt::keep(b.Click(move |_, _| {
                let p = p.get().clone();
                rt::spawn(async move {
                    let filters = vec![
                        crate::platform::filter(
                            &format!("{} (*.exe;*.cmd;*.bat;*.ps1)", tr!("file.type.programs")),
                            "*.exe;*.cmd;*.bat;*.ps1",
                        ),
                        crate::platform::filter(&format!("{} (*.*)", tr!("file.type.all")), "*.*"),
                    ];
                    let title = tr!("task.browse").to_string();
                    let picked = rt::sta(move || crate::platform::pick_file_typed(owner, false, &title, &filters, "", "")).await;
                    if let Some((path, _)) = picked {
                        set_text(&p, &path);
                    }
                });
                Ok(())
            }));
        }
        let d = self.create(tr!("task.title"), &panel.cast().unwrap(), Some(tr!("task.create")), tr!("button.cancel"), None);
        // Create is only possible with a name and a program.
        let update = {
            let (name, program, d) = (name.clone(), program.clone(), d.clone());
            move || {
                let ok = !text_of(&name).trim().is_empty() && !text_of(&program).trim().is_empty();
                let _ = d.SetIsPrimaryButtonEnabled(ok);
            }
        };
        update();
        for b in [&name, &program] {
            let u = Local::new(update.clone());
            rt::keep(b.TextChanged(move |_, _| {
                (u.get())();
                Ok(())
            }));
        }
        {
            local!(program, name);
            let error = error.is_some();
            rt::keep(d.Opened(move |_, _| {
                focus_select(if error { program.get() } else { name.get() });
                Ok(())
            }));
        }
        if self.show(&d).await != ContentDialogResult::Primary {
            return None;
        }
        Some(TaskForm {
            name: crate::platform::tasks::clean_name(&text_of(&name)),
            description: text_of(&description).trim().to_string(),
            action: Action {
                program: text_of(&program).trim().trim_matches('"').to_string(),
                arguments: text_of(&arguments).trim().to_string(),
                start_in: text_of(&start_in).trim().trim_matches('"').to_string(),
            },
        })
    }
}
