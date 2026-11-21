//! Search and Shortcuts (the search syntax and the keyboard shortcuts), Command Line and
//! About.

use super::Dialogs;
use crate::strings;
use crate::xaml::{esc, load};
use winui3::Microsoft::UI::Xaml::Controls::{ContentDialogButton, ContentDialogResult};
use winui3::Microsoft::UI::Xaml::UIElement;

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

impl Dialogs {
    /// Command Line: the switches BetterEventViewer takes (Event Viewer's), with examples.
    /// `problem` says why the command line it was started with was not used.
    pub async fn command_line(&self, problem: Option<&str>) {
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
        let panel: UIElement = load(&format!(
            r#"<StackPanel {{NS}} Spacing="12" Width="620">
                {notice}
                <TextBlock Text="$(cmdline.intro)" TextWrapping="Wrap" />
                <TextBlock Text="{}" {CODE} TextWrapping="Wrap" />
                <TextBlock Text="$(cmdline.switches)" Style="{{StaticResource Section}}" Margin="0,8,0,0" />
                {switches}
                <TextBlock Text="$(cmdline.rule)" Style="{{StaticResource Hint}}" />
                <TextBlock Text="$(cmdline.examples)" Style="{{StaticResource Section}}" Margin="0,8,0,0" />
                <StackPanel Spacing="10">{examples}</StackPanel>
            </StackPanel>"#,
            esc(&syntax)
        ))
        .ok()
        .unwrap_or_else(|| Self::text(&syntax));
        let d = self.create(tr!("cmdline.title"), &panel, None, tr!("button.close"), Some(720.0));
        self.show(&d).await;
    }

    pub async fn search_help(&self) {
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
            (k("Ctrl+B"), tr!("help.key.tree").to_string()),
            (format!("F6, {}", k("Shift+F6")), tr!("help.key.panes").to_string()),
            (k("F5"), tr!("help.key.refresh").to_string()),
            (k("Enter"), tr!("help.key.properties").to_string()),
            (k("Ctrl+C"), tr!("help.key.copy").to_string()),
            (format!("{}, {}", k("Shift+F10"), k("Menu")), tr!("help.key.menu").to_string()),
            (format!("{}, {}", k("Ctrl+Left"), k("Ctrl+Right")), tr!("help.key.column").to_string()),
            (k("Alt"), tr!("help.key.alt").to_string()),
            (format!("{} / {}", k("Ctrl+S"), k("Ctrl+O")), tr!("help.key.files").to_string()),
        ];
        let rows: Vec<(&str, &str)> = rows.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let keys = table(&rows, KEY);
        let panel: UIElement = load(&format!(
            r#"<StackPanel {{NS}} Spacing="12" Width="620">
                <TextBlock Text="$(help.intro)" TextWrapping="Wrap" />
                <TextBlock Text="$(help.syntax)" Style="{{StaticResource Section}}" Margin="0,8,0,0" />
                {syntax}
                <TextBlock Text="$(help.keys)" Style="{{StaticResource Section}}" Margin="0,8,0,0" />
                {keys}
            </StackPanel>"#
        ))
        .ok()
        .unwrap_or_else(|| Self::text(tr!("help.title")));
        let d = self.create(tr!("help.title"), &panel, None, tr!("button.close"), Some(720.0));
        self.show(&d).await;
    }

    /// About: the app, its version, author and license. The Licenses button then shows the
    /// license texts (the app's own and the third-party notices, which are part of the
    /// executable so they travel with every copy of it).
    pub async fn about(&self, elevated: bool) {
        let panel: UIElement = load(&format!(
            r#"<StackPanel {{NS}} Spacing="14" Width="440">
                <StackPanel Orientation="Horizontal" Spacing="14">
                    <TextBlock Text="&#xE9D9;" Style="{{StaticResource Glyph}}" FontSize="36"
                               Foreground="{{ThemeResource AccentTextFillColorPrimaryBrush}}" />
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
            </StackPanel>"#,
            esc(&tr!("about.version", version = env!("CARGO_PKG_VERSION"))),
            esc(&tr!("about.byline", author = env!("CARGO_PKG_AUTHORS"))),
            esc(if elevated { tr!("about.admin") } else { tr!("about.user") })
        ))
        .ok()
        .unwrap_or_else(|| Self::text("BetterEventViewer"));
        let d = self.create(tr!("about.title"), &panel, Some(tr!("about.licenses")), tr!("button.close"), None);
        // Close is what Enter does here; Licenses is the other choice.
        let _ = d.SetDefaultButton(ContentDialogButton::Close);
        if self.show(&d).await == ContentDialogResult::Primary {
            self.licenses().await;
        }
    }

    /// The license texts: BetterEventViewer's own, then the third-party notices.
    async fn licenses(&self) {
        const LICENSE: &str = include_str!("../../../LICENSE");
        const NOTICES: &str = include_str!("../../../THIRD-PARTY-NOTICES.md");
        let content = super::notices::xaml(tr!("about.licenses.app"), LICENSE, tr!("about.licenses.thirdparty"), NOTICES);
        let panel: UIElement = load(&format!(
            r#"<ScrollViewer {{NS}} Width="640" MaxHeight="520" VerticalScrollBarVisibility="Auto" IsTabStop="True" UseSystemFocusVisuals="True"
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
