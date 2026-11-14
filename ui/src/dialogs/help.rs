//! Search and Shortcuts (the search syntax and the keyboard shortcuts) and About.

use super::Dialogs;
use crate::strings;
use crate::xaml::{esc, load};
use winui3::Microsoft::UI::Xaml::Controls::{ContentDialogButton, ContentDialogResult};
use winui3::Microsoft::UI::Xaml::UIElement;

impl Dialogs {
    pub async fn search_help(&self) {
        let table = |rows: &[(&str, &str)], mono: bool| -> String {
            let defs: String = rows.iter().map(|_| r#"<RowDefinition Height="Auto" />"#).collect();
            let cells: String = rows
                .iter()
                .enumerate()
                .map(|(i, (k, v))| {
                    let font = if mono { r#" FontFamily="Cascadia Mono, Consolas" FontSize="13""# } else { r#" FontWeight="SemiBold""# };
                    format!(
                        r#"<TextBlock Grid.Row="{i}" Text="{}"{font} VerticalAlignment="Top" TextWrapping="Wrap" /><TextBlock Grid.Row="{i}" Grid.Column="1" Text="{}" TextWrapping="Wrap" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />"#,
                        esc(k),
                        esc(v)
                    )
                })
                .collect();
            format!(
                r#"<Grid ColumnSpacing="20" RowSpacing="6"><Grid.ColumnDefinitions><ColumnDefinition Width="Auto" MinWidth="160" MaxWidth="260" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions><Grid.RowDefinitions>{defs}</Grid.RowDefinitions>{cells}</Grid>"#
            )
        };
        // The left column is what to type: search syntax is the same in every language (the
        // word examples are translated), and keys are named as the language names them.
        let k = strings::keys;
        let syntax = table(
            &[
                (tr!("help.syntax.words.example"), tr!("help.syntax.words")),
                ("4624", tr!("help.syntax.number")),
                ("id:4624,4625", tr!("help.syntax.id")),
                ("source:Kernel", tr!("help.syntax.source")),
                ("level:error", tr!("help.syntax.fields")),
                (tr!("help.syntax.phrase.example"), tr!("help.syntax.phrase")),
                (tr!("help.syntax.exclude.example"), tr!("help.syntax.exclude")),
            ],
            true,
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
        let keys = table(&rows, false);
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
            esc(&tr!("about.copyright", year = crate::COPYRIGHT_YEAR, author = env!("CARGO_PKG_AUTHORS"))),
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
        let panel: UIElement = load(&format!(
            r#"<ScrollViewer {{NS}} Width="640" MaxHeight="520" VerticalScrollBarVisibility="Auto" IsTabStop="True" UseSystemFocusVisuals="True"
                             AutomationProperties.Name="$(about.licenses.title)">
                <StackPanel Spacing="10" Margin="0,0,16,0" FlowDirection="LeftToRight">
                    <TextBlock Text="$(about.licenses.app)" Style="{{StaticResource Section}}" />
                    <TextBlock Text="{}" TextWrapping="Wrap" IsTextSelectionEnabled="True" FontSize="12" />
                    <TextBlock Text="$(about.licenses.thirdparty)" Style="{{StaticResource Section}}" Margin="0,8,0,0" />
                    <TextBlock Text="{}" TextWrapping="Wrap" IsTextSelectionEnabled="True" FontSize="12" />
                </StackPanel>
            </ScrollViewer>"#,
            esc(LICENSE.trim()),
            // (The heading above replaces the file's own title line.)
            esc(NOTICES.trim().trim_start_matches("# Third-party notices").trim())
        ))
        .ok()
        .unwrap_or_else(|| Self::text(LICENSE));
        let d = self.create(tr!("about.licenses.title"), &panel, None, tr!("button.close"), Some(720.0));
        self.show(&d).await;
    }
}
