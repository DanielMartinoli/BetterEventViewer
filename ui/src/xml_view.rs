//! A read-only XML view with syntax highlighting: a TextBlock coloured by TextHighlighters (one
//! per kind of token, from `evtcore::xml::highlight`), in one scroller (so the mouse wheel
//! scrolls down, and Shift with it sideways). Native XAML text: it draws with the rest of the pane, costs no process or
//! memory to speak of, and keeps selection, copying and screen reader access as they are for
//! any text. The colours are theme resources (`Xml…Brush` in app_resources.xaml), applied
//! again when the theme changes.

use std::cell::RefCell;
use std::rc::Rc;

use evtcore::xml::Token;
use windows_core::{HSTRING, Interface};
use winui3::Microsoft::UI::Xaml::Controls::TextBlock;
use winui3::Microsoft::UI::Xaml::Documents::{TextHighlighter, TextRange};
use winui3::Microsoft::UI::Xaml::FrameworkElement;

use crate::rt::{self, Local};
use crate::xaml::{esc, find, load};

/// Each kind of token and the theme brush it is drawn with.
const COLOURS: [(Token, &str); 6] = [
    (Token::Delimiter, "XmlDelimiterBrush"),
    (Token::Name, "XmlNameBrush"),
    (Token::Attribute, "XmlAttributeBrush"),
    (Token::Value, "XmlValueBrush"),
    (Token::Comment, "XmlCommentBrush"),
    (Token::Entity, "XmlEntityBrush"),
];

pub struct XmlView {
    /// The view: put it in the layout.
    pub root: FrameworkElement,
    code: TextBlock,
    /// TextBlocks (never shown) whose foreground is each kind's theme brush, in the order of
    /// `COLOURS`, and one with a transparent brush for the highlighters' background.
    probes: Vec<TextBlock>,
    clear: TextBlock,
    text: RefCell<String>,
}

impl XmlView {
    /// A view that screen readers call `label`.
    pub fn new(label: &str) -> windows_core::Result<Rc<XmlView>> {
        let probes: String = COLOURS
            .iter()
            .enumerate()
            .map(|(i, (_, brush))| {
                format!(r#"<TextBlock x:Name="Probe{i}" Visibility="Collapsed" Foreground="{{ThemeResource {brush}}}" />"#)
            })
            .collect();
        let root: FrameworkElement = load(&format!(
            r#"<ScrollViewer {{NS}} VerticalScrollBarVisibility="Auto" HorizontalScrollBarVisibility="Auto" HorizontalScrollMode="Auto"
                    FlowDirection="LeftToRight" Padding="14,10,14,12" IsTabStop="True" UseSystemFocusVisuals="True" AutomationProperties.Name="{label}">
                <Grid>
                    <TextBlock x:Name="Code" FontFamily="Cascadia Mono, Consolas" FontSize="12" IsTextSelectionEnabled="True" TextWrapping="NoWrap" />
                    {probes}
                    <TextBlock x:Name="Clear" Visibility="Collapsed" Foreground="Transparent" />
                </Grid>
            </ScrollViewer>"#,
            label = esc(label),
        ))?;
        let view = Rc::new(XmlView {
            code: find(&root, "Code"),
            probes: (0..COLOURS.len()).map(|i| find(&root, &format!("Probe{i}"))).collect(),
            clear: find(&root, "Clear"),
            text: RefCell::new(String::new()),
            root,
        });
        // The brushes change with the theme: colour the text again.
        let weak = Local::new(Rc::downgrade(&view));
        rt::keep(view.root.ActualThemeChanged(move |_, _| {
            if let Some(v) = weak.get().upgrade() {
                v.colour();
            }
            Ok(())
        }));
        Ok(view)
    }

    /// Shows `text` (XML, or a message), highlighted.
    pub fn set_text(&self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let _ = self.code.SetText(&HSTRING::from(text.as_str()));
        *self.text.borrow_mut() = text;
        self.colour();
        // Each text starts at its top-left.
        if let Ok(sv) = self.root.cast::<winui3::Microsoft::UI::Xaml::Controls::ScrollViewer>() {
            let _ = sv.ChangeViewWithOptionalAnimation(Some(0.0), Some(0.0), None, true);
        }
    }

    fn colour(&self) {
        let Ok(list) = self.code.TextHighlighters() else { return };
        let _ = list.Clear();
        let spans = evtcore::xml::highlight(&self.text.borrow());
        let Ok(clear) = self.clear.Foreground() else { return };
        for ((kind, _), probe) in COLOURS.iter().zip(&self.probes) {
            let (Ok(h), Ok(brush)) = (TextHighlighter::new(), probe.Foreground()) else { continue };
            let Ok(ranges) = h.Ranges() else { continue };
            for &(_, start, len) in spans.iter().filter(|(k, _, _)| k == kind) {
                let _ = ranges.Append(TextRange { StartIndex: start as i32, Length: len as i32 });
            }
            let _ = h.SetForeground(&brush);
            let _ = h.SetBackground(&clear);
            let _ = list.Append(&h);
        }
    }
}
