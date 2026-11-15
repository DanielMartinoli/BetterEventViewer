//! The Licenses view's content, made from LICENSE and THIRD-PARTY-NOTICES.md: the Markdown
//! those files use, shown as the app's own text rather than as Markdown. Headings become
//! section titles, tables a list of components (name, then license and copyright), "###"
//! sections (the license texts) collapsed expanders, and **bold**, *italic*, `code` and
//! [links](https://…) inline formatting. HTML comments (notes for maintainers) are left out.

use crate::xaml::esc;

#[derive(Debug, PartialEq, Eq)]
enum Block {
    /// `## Heading`
    Heading(String),
    /// `### Heading`: what follows, up to the next heading, is collapsed under it.
    Collapsed(String),
    Paragraph(String),
    /// A table row: component, license, copyright.
    Item(String, String, String),
}

fn blocks(md: &str) -> Vec<Block> {
    // Comments out first (they can span lines).
    let mut text = String::new();
    let mut rest = md;
    while let Some(i) = rest.find("<!--") {
        text.push_str(&rest[..i]);
        rest = rest[i..].find("-->").map_or("", |e| &rest[i + e + 3..]);
    }
    text.push_str(rest);

    let mut out = Vec::new();
    let mut para: Vec<&str> = Vec::new();
    let flush = |para: &mut Vec<&str>, out: &mut Vec<Block>| {
        if !para.is_empty() {
            out.push(Block::Paragraph(para.join(" ")));
            para.clear();
        }
    };
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            flush(&mut para, &mut out);
        } else if let Some(h) = line.strip_prefix("### ") {
            flush(&mut para, &mut out);
            out.push(Block::Collapsed(h.to_string()));
        } else if let Some(h) = line.strip_prefix("## ") {
            flush(&mut para, &mut out);
            out.push(Block::Heading(h.to_string()));
        } else if line.starts_with("# ") {
            // The file's title: the dialog has its own.
            flush(&mut para, &mut out);
        } else if line.starts_with('|') {
            flush(&mut para, &mut out);
            let cells: Vec<String> = line.trim_matches('|').split('|').map(|c| c.trim().to_string()).collect();
            // The header row and the "---" row under it.
            let header =
                cells.first().is_some_and(|c| c == "Component") || cells.iter().all(|c| c.chars().all(|ch| ch == '-' || ch == ':'));
            if !header && cells.len() >= 3 {
                out.push(Block::Item(cells[0].clone(), cells[1].clone(), cells[2].clone()));
            }
        } else {
            para.push(line);
        }
    }
    flush(&mut para, &mut out);
    out
}

/// Markdown inline formatting as XAML inlines (Runs, Bold, Italic, Hyperlink).
fn inlines(text: &str) -> String {
    let run = |s: &str| if s.is_empty() { String::new() } else { format!(r#"<Run Text="{}" />"#, esc(s)) };
    let mut out = String::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let take = |prefix: &str, close: &str| -> Option<(String, usize)> {
            let body = rest.strip_prefix(prefix)?;
            let end = body.find(close)?;
            Some((body[..end].to_string(), prefix.len() + end + close.len()))
        };
        if let Some((inner, used)) = take("**", "**") {
            out.push_str(&run(&std::mem::take(&mut plain)));
            out.push_str(&format!("<Bold>{}</Bold>", run(&inner)));
            rest = &rest[used..];
        } else if let Some((inner, used)) = take("`", "`") {
            // Names of crates and files: plain text, without the backticks.
            plain.push_str(&inner);
            rest = &rest[used..];
        } else if let Some((inner, used)) = take("*", "*") {
            out.push_str(&run(&std::mem::take(&mut plain)));
            out.push_str(&format!("<Italic>{}</Italic>", run(&inner)));
            rest = &rest[used..];
        } else if let Some((label, used)) = take("[", "](") {
            let after = &rest[used..];
            match after.find(')') {
                Some(e) if after[..e].starts_with("https://") => {
                    out.push_str(&run(&std::mem::take(&mut plain)));
                    out.push_str(&format!(r#"<Hyperlink NavigateUri="{}">{}</Hyperlink>"#, esc(&after[..e]), run(&inlines_plain(&label))));
                    rest = &after[e + 1..];
                }
                _ => {
                    plain.push('[');
                    rest = &rest[1..];
                }
            }
        } else {
            plain.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out.push_str(&run(&plain));
    out
}

/// Text with inline formatting marks removed (for a link's label).
fn inlines_plain(text: &str) -> String {
    text.replace('`', "").replace("**", "")
}

fn paragraph(text: &str) -> String {
    format!(r#"<TextBlock TextWrapping="Wrap" IsTextSelectionEnabled="True">{}</TextBlock>"#, inlines(text))
}

fn heading(text: &str) -> String {
    format!(
        r#"<TextBlock Style="{{StaticResource Section}}" Margin="0,10,0,0" TextWrapping="Wrap" AutomationProperties.HeadingLevel="Level2">{}</TextBlock>"#,
        inlines(text)
    )
}

/// The two parts of the view (the app, the third-party software), over their sections.
fn part(text: &str) -> String {
    format!(
        r#"<TextBlock Text="{}" FontSize="18" FontWeight="SemiBold" Margin="0,14,0,0" TextWrapping="Wrap" AutomationProperties.HeadingLevel="Level1" />"#,
        esc(text)
    )
}

fn collapsed(header: &str, body: &str) -> String {
    format!(
        r#"<Expander Header="{}" HorizontalAlignment="Stretch" HorizontalContentAlignment="Stretch"><StackPanel Spacing="8">{body}</StackPanel></Expander>"#,
        esc(&inlines_plain(header))
    )
}

/// The content of the Licenses view: the app's license (`license`, the LICENSE file), under
/// `app` as its heading, then the third-party notices (`notices`) under `third_party`.
pub fn xaml(app: &str, license: &str, third_party: &str, notices: &str) -> String {
    let mut out = part(app).replace(r#"Margin="0,14,0,0""#, r#"Margin="0""#);
    // LICENSE: the license's name, the copyright line, then the text.
    let paras: Vec<String> =
        license.split("\n\n").map(|p| p.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|p| !p.is_empty()).collect();
    if let [name, copyright, text @ ..] = paras.as_slice() {
        out.push_str(&paragraph(copyright));
        out.push_str(&collapsed(name, &text.iter().map(|p| paragraph(p)).collect::<String>()));
    }
    out.push_str(&part(third_party));
    // An open "###" section collects what follows until the next heading.
    let mut open: Option<(String, String)> = None;
    let close = |open: &mut Option<(String, String)>, out: &mut String| {
        if let Some((h, body)) = open.take() {
            out.push_str(&collapsed(&h, &body));
        }
    };
    for b in blocks(notices) {
        match b {
            Block::Heading(h) => {
                close(&mut open, &mut out);
                out.push_str(&heading(&h));
            }
            Block::Collapsed(h) => {
                close(&mut open, &mut out);
                open = Some((h, String::new()));
            }
            Block::Paragraph(p) => match &mut open {
                Some((_, body)) => body.push_str(&paragraph(&p)),
                None => out.push_str(&paragraph(&p)),
            },
            Block::Item(name, license, copyright) => {
                let item = format!(
                    r#"<StackPanel Spacing="1"><TextBlock TextWrapping="Wrap" FontWeight="SemiBold" IsTextSelectionEnabled="True">{}</TextBlock><TextBlock TextWrapping="Wrap" FontSize="12" IsTextSelectionEnabled="True" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}">{}</TextBlock></StackPanel>"#,
                    inlines(&name),
                    inlines(&format!("{license} · {copyright}"))
                );
                match &mut open {
                    Some((_, body)) => body.push_str(&item),
                    None => out.push_str(&item),
                }
            }
        }
    }
    close(&mut open, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_becomes_blocks() {
        let md = "# Title\n\nIntro line one\nline two.\n\n<!-- for maintainers\nonly -->\n\n## Built in\n\n| Component | License | Copyright |\n| --- | --- | --- |\n| `a` | MIT | Ann |\n\n### Full text\n\nWords.";
        assert_eq!(
            blocks(md),
            vec![
                Block::Paragraph("Intro line one line two.".into()),
                Block::Heading("Built in".into()),
                Block::Item("`a`".into(), "MIT".into(), "Ann".into()),
                Block::Collapsed("Full text".into()),
                Block::Paragraph("Words.".into()),
            ]
        );
    }

    #[test]
    fn inline_formatting_becomes_runs() {
        assert_eq!(inlines("`std` and **bold**"), r#"<Run Text="std and " /><Bold><Run Text="bold" /></Bold>"#);
        assert_eq!(
            inlines("see [windows-rs](https://github.com/microsoft/windows-rs)."),
            r#"<Run Text="see " /><Hyperlink NavigateUri="https://github.com/microsoft/windows-rs"><Run Text="windows-rs" /></Hyperlink><Run Text="." />"#
        );
        assert_eq!(inlines("*terms*"), r#"<Italic><Run Text="terms" /></Italic>"#);
        assert_eq!(inlines("[not a link]"), r#"<Run Text="[not a link]" />"#);
    }

    #[test]
    fn the_real_notices_show_no_markdown_or_maintainer_notes() {
        let x = xaml("App", include_str!("../../../LICENSE"), "Third", include_str!("../../../THIRD-PARTY-NOTICES.md"));
        for leftover in ["`", "**", "| ---", "notices.rs", "<!--", "package.ps1"] {
            assert!(!x.contains(leftover), "{leftover} is shown");
        }
        assert!(x.contains("<Expander"), "the license texts are collapsed");
    }
}
