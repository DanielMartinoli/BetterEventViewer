//! Help: one dialog with three tabs, Search and Shortcuts (the search syntax, the keyboard
//! shortcuts and what a visualisation tab is), Command Line and About; and Licenses, which About leads to.

use super::Dialogs;
use crate::rt::{self, Local};
use crate::strings;
use crate::xaml::{esc, find, load, visibility};
use std::cell::Cell;
use std::rc::Rc;
use windows_core::Interface;
use winui3::Microsoft::UI::Xaml::Controls::{HyperlinkButton, RadioButton, ScrollViewer};
use winui3::Microsoft::UI::Xaml::{FrameworkElement, UIElement};

/// What to type in the search box (its examples are translated).
const MONO: &str = r#"FontFamily="Cascadia Mono, Consolas" FontSize="13""#;
/// A command line: typed left to right in every language, so it reads that way in a
/// right-to-left window too (from the start of the line, like the text around it).
const CODE: &str = r#"FontFamily="Cascadia Mono, Consolas" FontSize="13" FlowDirection="LeftToRight" HorizontalAlignment="Left" IsTextSelectionEnabled="True""#;
/// A key.
const KEY: &str = r#"FontWeight="SemiBold""#;

/// A help table: what to type or press on the left (in `style`: `MONO`, `CODE` or `KEY`),
/// what it does on the right.
fn table(rows: &[(&str, &str)], style: &str) -> String {
    let defs: String = rows.iter().map(|_| r#"<RowDefinition Height="Auto" />"#).collect();
    let cells: String = rows
        .iter()
        .enumerate()
        .map(|(i, (k, v))| {
            format!(
                r#"<TextBlock Grid.Row="{i}" Text="{}" {style} VerticalAlignment="Top" TextWrapping="Wrap" /><TextBlock Grid.Row="{i}" Grid.Column="1" Text="{}" TextWrapping="Wrap" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />"#,
                esc(k),
                esc(v)
            )
        })
        .collect();
    format!(
        r#"<Grid ColumnSpacing="20" RowSpacing="6"><Grid.ColumnDefinitions><ColumnDefinition Width="Auto" MinWidth="160" MaxWidth="260" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions><Grid.RowDefinitions>{defs}</Grid.RowDefinitions>{cells}</Grid>"#
    )
}

/// Command Line: the switches BetterEventViewer takes (Event Viewer's), with examples.
/// `problem` says why the command line it was started with was not used.
fn command_line(problem: Option<&str>) -> String {
    let (computer, log, file, query) =
        (tr!("cmdline.arg.computer"), tr!("cmdline.arg.log"), tr!("cmdline.arg.file"), tr!("cmdline.arg.query"));
    let syntax = format!("BetterEventViewer [{computer}] [/c:{log}] [/l:{file}] [/v:{file}] [/f:{query}] [/?]");
    let switches = table(
        &[
            (computer, tr!("cmdline.switch.computer")),
            (&format!("/c:{log}"), tr!("cmdline.switch.c")),
            (&format!("/l:{file}"), tr!("cmdline.switch.l")),
            (&format!("/v:{file}"), tr!("cmdline.switch.v")),
            (&format!("/f:{query}"), tr!("cmdline.switch.f")),
            ("/?", tr!("cmdline.switch.help")),
        ],
        CODE,
    );
    // Each example: what it opens, then the command to copy.
    let examples: String = [
            (tr!("cmdline.example.errors"), r#"BetterEventViewer /c:System /f:"*[System[(Level=2)]]""#),
            (tr!("cmdline.example.remote"), "BetterEventViewer SERVER01 /c:Application"),
            (tr!("cmdline.example.file"), r#"BetterEventViewer /l:"D:\Logs\System.evtx""#),
        ]
        .iter()
        .map(|(what, command)| {
            format!(
                r#"<StackPanel Spacing="2"><TextBlock Text="{}" TextWrapping="Wrap" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" /><TextBlock Text="{}" {CODE} TextWrapping="Wrap" /></StackPanel>"#,
                esc(what),
                esc(command)
            )
        })
        .collect();
    let notice = problem.map_or(String::new(), |p| {
        format!(r#"<InfoBar IsOpen="True" IsClosable="False" Severity="Error" Title="$(cmdline.problem)" Message="{}" />"#, esc(p))
    });
    format!(
        r#"{notice}
                <TextBlock Text="$(cmdline.intro)" TextWrapping="Wrap" />
                <TextBlock Text="{}" {CODE} TextWrapping="Wrap" />
                <TextBlock Text="$(cmdline.switches)" Style="{{StaticResource Section}}" Margin="0,8,0,0" />
                {switches}
                <TextBlock Text="$(cmdline.rule)" Style="{{StaticResource Hint}}" />
                <TextBlock Text="$(cmdline.examples)" Style="{{StaticResource Section}}" Margin="0,8,0,0" />
                <StackPanel Spacing="10">{examples}</StackPanel>"#,
        esc(&syntax)
    )
}

/// Search and Shortcuts: what to type in the search box, and the keys.
fn search_help() -> String {
    // The left column is what to type: search syntax is the same in every language (the
    // word examples are translated), and keys are named as the language names them.
    let k = strings::keys;
    let syntax = table(
        &[
            (tr!("help.syntax.words.example"), tr!("help.syntax.words")),
            ("4624", tr!("help.syntax.number")),
            ("id:4624,4625", tr!("help.syntax.id")),
            ("source:Kernel", tr!("help.syntax.source")),
            ("time:2026-11-11", tr!("help.syntax.time")),
            ("level:error", tr!("help.syntax.fields")),
            (tr!("help.syntax.phrase.example"), tr!("help.syntax.phrase")),
            (tr!("help.syntax.exclude.example"), tr!("help.syntax.exclude")),
        ],
        MONO,
    );
    let rows: Vec<(String, String)> = vec![
        (k("Ctrl+F"), tr!("help.key.search", key = k("Ctrl+E"))),
        (format!("{}, F3", k("Enter")), tr!("help.key.next", key1 = k("Shift+Enter"), key2 = k("Shift+F3"))),
        (k("Esc"), tr!("help.key.clear").to_string()),
        (k("Ctrl+Shift+F"), tr!("help.key.filter").to_string()),
        (k("Ctrl+L"), tr!("help.key.findlog").to_string()),
        (format!("{}, {}", k("NumPlus"), k("NumMinus")), tr!("help.key.expand").to_string()),
        (k("NumStar"), tr!("help.key.expandall").to_string()),
        (k("Ctrl+B"), tr!("help.key.tree").to_string()),
        (format!("F6, {}", k("Shift+F6")), tr!("help.key.panes").to_string()),
        (k("F5"), tr!("help.key.refresh").to_string()),
        (k("Enter"), tr!("help.key.properties").to_string()),
        (k("Ctrl+C"), tr!("help.key.copy").to_string()),
        (format!("{}, {}", k("Shift+F10"), k("Menu")), tr!("help.key.menu").to_string()),
        (format!("{}, {}", k("Ctrl+Left"), k("Ctrl+Right")), tr!("help.key.column").to_string()),
        (format!("{} / {}", k("Ctrl+S"), k("Ctrl+O")), tr!("help.key.files").to_string()),
    ];
    let rows: Vec<(&str, &str)> = rows.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let keys = table(&rows, KEY);
    let (enter, arrows) = (k("Enter"), format!("{}, {}", k("Right"), k("Left")));
    let visuals = table(&[(&enter, tr!("help.visuals.enter")), (&arrows, tr!("help.visuals.open"))], KEY);
    format!(
        r#"<TextBlock Text="$(help.intro)" TextWrapping="Wrap" />
                <TextBlock Text="$(help.syntax)" Style="{{StaticResource Section}}" Margin="0,8,0,0" />
                {syntax}
                <TextBlock Text="$(help.keys)" Style="{{StaticResource Section}}" Margin="0,8,0,0" />
                {keys}
                <TextBlock Text="$(help.visuals)" Style="{{StaticResource Section}}" Margin="0,8,0,0" />
                <TextBlock Text="$(help.visuals.intro)" TextWrapping="Wrap" />
                {visuals}"#
    )
}

/// About: the app, its version, author and license, and the link to the license texts.
fn about(elevated: bool) -> String {
    format!(
        r#"<StackPanel Orientation="Horizontal" Spacing="14">
                    <Image x:Name="AboutIcon" Width="40" Height="40" VerticalAlignment="Center" AutomationProperties.AccessibilityView="Raw" />
                    <StackPanel VerticalAlignment="Center">
                        <TextBlock Text="BetterEventViewer" FontSize="20" FontWeight="SemiBold" AutomationProperties.HeadingLevel="Level1" />
                        <TextBlock Text="{}" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />
                    </StackPanel>
                </StackPanel>
                <TextBlock TextWrapping="Wrap" Text="$(about.text)" />
                <StackPanel Spacing="2">
                    <TextBlock TextWrapping="Wrap" IsTextSelectionEnabled="True" Text="{}" />
                    <TextBlock TextWrapping="Wrap" Text="$(about.license)" />
                </StackPanel>
                <TextBlock Style="{{StaticResource Hint}}" Text="{}" />
                <HyperlinkButton x:Name="Licenses" Content="$(about.licenses)" Style="{{StaticResource Link}}" />"#,
        esc(&tr!("about.version", version = env!("CARGO_PKG_VERSION"))),
        esc(&tr!("about.byline", author = env!("CARGO_PKG_AUTHORS"))),
        esc(if elevated { tr!("about.admin") } else { tr!("about.user") })
    )
}

impl Dialogs {
    /// Help, open at `tab` (0 Search and Shortcuts, 1 Command Line, 2 About). `problem` is
    /// shown on the Command Line tab: why the command line the app was started with was not
    /// used. The license texts (the app's own and the third-party notices, which are part of
    /// the executable so they travel with every copy of it) take the dialog's place when
    /// About's link asks for them.
    pub async fn help(&self, tab: usize, problem: Option<&str>, elevated: bool) {
        // The tabs stay put and the tab's text scrolls under them, in a scroll area that takes
        // focus so that it scrolls with the keyboard too. Sized to the window: the same for
        // every tab, so the dialog does not change size from one to the next.
        let (w, h) = self.room(640.0, 520.0);
        let markup = format!(
            r#"<Grid {{NS}} Width="{w}" RowSpacing="10">
                <Grid.RowDefinitions><RowDefinition Height="Auto" /><RowDefinition Height="Auto" /></Grid.RowDefinitions>
                <StackPanel Orientation="Horizontal" Spacing="2" Margin="-10,0,0,0">
                    <RadioButton x:Name="Tab0" Style="{{StaticResource Tab}}" Content="$(help.title)" />
                    <RadioButton x:Name="Tab1" Style="{{StaticResource Tab}}" Content="$(cmdline.title)" />
                    <RadioButton x:Name="Tab2" Style="{{StaticResource Tab}}" Content="$(about.title)" />
                </StackPanel>
                <ScrollViewer x:Name="Scroller" Grid.Row="1" Height="{h}" VerticalScrollBarVisibility="Auto" HorizontalScrollMode="Disabled"
                              HorizontalScrollBarVisibility="Disabled" IsTabStop="True" UseSystemFocusVisuals="True">
                    <!-- Inset so that the focus border, drawn inside the scroll area's edge, does not cover the text. -->
                    <Grid Margin="6,6,16,6">
                        <StackPanel x:Name="Pane0" Spacing="12" Visibility="Collapsed">{search}</StackPanel>
                        <StackPanel x:Name="Pane1" Spacing="12" Visibility="Collapsed">{cmdline}</StackPanel>
                        <StackPanel x:Name="Pane2" Spacing="14" Visibility="Collapsed">{about}</StackPanel>
                    </Grid>
                </ScrollViewer>
            </Grid>"#,
            search = search_help(),
            cmdline = command_line(problem),
            about = about(elevated)
        );
        let Ok(panel) = load::<FrameworkElement>(&markup) else { return };
        let tabs: [RadioButton; 3] = [find(&panel, "Tab0"), find(&panel, "Tab1"), find(&panel, "Tab2")];
        let panes: [FrameworkElement; 3] = [find(&panel, "Pane0"), find(&panel, "Pane1"), find(&panel, "Pane2")];
        let scroller: ScrollViewer = find(&panel, "Scroller");
        crate::xaml::wire_tabs(&tabs);
        for (i, t) in tabs.iter().enumerate() {
            let (panes, scroller) = (Local::new(panes.clone()), Local::new(scroller.clone()));
            // Checked rather than Click: the arrow keys select tabs too.
            rt::keep(t.Checked(move |_, _| {
                for (n, p) in panes.get().iter().enumerate() {
                    let _ = p.SetVisibility(visibility(n == i));
                }
                // The scroll area is the tab's page: it has the tab's name, and starts at the top.
                crate::a11y::set_name(scroller.get(), tr!(["help.title", "cmdline.title", "about.title"][i]));
                let _ = scroller.get().ChangeView(None, Some(0.0), None);
                Ok(())
            }));
        }
        let _ = tabs[tab.min(2)].SetIsChecked(Some(true));
        {
            let image: winui3::Microsoft::UI::Xaml::Controls::Image = find(&panel, "AboutIcon");
            rt::spawn(async move {
                // (Drawn for 40 DIPs at up to 240%: XAML scales it down.)
                if let Ok(icon) = crate::window::icon_image(96.0).await {
                    let _ = image.SetSource(&icon);
                }
            });
        }
        let Ok(content) = panel.cast::<UIElement>() else { return };
        let d = self.create(tr!("toolbar.help"), &content, None, tr!("button.close"), Some(740.0));
        let licenses = Rc::new(Cell::new(false));
        {
            let (asked, dialog) = (Local::new(licenses.clone()), Local::new(d.clone()));
            rt::keep(find::<HyperlinkButton>(&panel, "Licenses").Click(move |_, _| {
                asked.get().set(true);
                let _ = dialog.get().Hide();
                Ok(())
            }));
        }
        self.show(&d).await;
        if licenses.get() {
            self.licenses().await;
        }
    }

    /// The license texts: BetterEventViewer's own, then the third-party notices.
    async fn licenses(&self) {
        const LICENSE: &str = include_str!("../../../LICENSE");
        const NOTICES: &str = include_str!("../../../THIRD-PARTY-NOTICES.md");
        let content = super::notices::xaml(tr!("about.licenses.app"), LICENSE, tr!("about.licenses.thirdparty"), NOTICES);
        let (w, h) = self.room(640.0, 520.0);
        let panel: UIElement = load(&format!(
            r#"<ScrollViewer {{NS}} Width="{w}" MaxHeight="{h}" VerticalScrollBarVisibility="Auto" IsTabStop="True" UseSystemFocusVisuals="True"
                             AutomationProperties.Name="$(about.licenses.title)">
                <!-- Inset so that the focus border, drawn inside the scroll area's edge, does not cover the text. -->
                <StackPanel Spacing="10" Margin="6,4,16,4" FlowDirection="LeftToRight">{content}</StackPanel>
            </ScrollViewer>"#
        ))
        .ok()
        .unwrap_or_else(|| Self::text(LICENSE));
        let d = self.create(tr!("about.licenses.title"), &panel, None, tr!("button.close"), Some(720.0));
        self.show(&d).await;
    }
}
