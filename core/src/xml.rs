//! A small XML reader for the documents this app handles (event XML, QueryLists, custom view
//! files) and the text renderings built from them.

#[derive(Clone, Debug, Default)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Element>,
    pub text: String,
    /// Where the element starts in the document it was read from (a byte offset).
    pub pos: usize,
}

impl Element {
    /// The local name (without a namespace prefix).
    pub fn local(&self) -> &str {
        self.name.rsplit(':').next().unwrap_or(&self.name)
    }
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name || k.rsplit(':').next() == Some(name)).map(|(_, v)| v.as_str())
    }
    pub fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|c| c.local() == name)
    }
    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.children.iter().filter(move |c| c.local() == name)
    }
    /// The text of this element and its descendants.
    pub fn all_text(&self) -> String {
        let mut s = self.text.clone();
        for c in &self.children {
            s.push_str(&c.all_text());
        }
        s
    }
}

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';') else { break };
        let ent = &rest[1..end];
        let ch = match ent {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Parses a document and returns its root element.
pub fn parse(src: &str) -> Option<Element> {
    let mut stack: Vec<Element> = Vec::new();
    let mut root = None;
    let b = src.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'<' {
            if src[i..].starts_with("<!--") {
                i = src[i..].find("-->").map(|e| i + e + 3)?;
            } else if src[i..].starts_with("<![CDATA[") {
                let end = src[i..].find("]]>").map(|e| i + e)?;
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&src[i + 9..end]);
                }
                i = end + 3;
            } else if src[i..].starts_with("<?") || src[i..].starts_with("<!") {
                i = src[i..].find('>').map(|e| i + e + 1)?;
            } else if src[i..].starts_with("</") {
                let end = src[i..].find('>').map(|e| i + e)?;
                let el = stack.pop()?;
                match stack.last_mut() {
                    Some(parent) => parent.children.push(el),
                    None => root = Some(el),
                }
                i = end + 1;
            } else {
                let (mut el, len, self_closing) = parse_tag(&src[i..])?;
                el.pos = i;
                i += len;
                if self_closing {
                    match stack.last_mut() {
                        Some(parent) => parent.children.push(el),
                        None => root = Some(el),
                    }
                } else {
                    stack.push(el);
                }
            }
        } else {
            let end = src[i..].find('<').map_or(b.len(), |e| i + e);
            if let Some(top) = stack.last_mut() {
                top.text.push_str(&unescape(&src[i..end]));
            }
            i = end;
        }
        if root.is_some() && stack.is_empty() {
            break;
        }
    }
    root
}

/// Parses "<name a='1' b="2">" or "<name/>": returns the element, the tag's length and
/// whether it closes itself.
fn parse_tag(s: &str) -> Option<(Element, usize, bool)> {
    let b = s.as_bytes();
    let mut i = 1;
    let start = i;
    while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' && b[i] != b'/' {
        i += 1;
    }
    let mut el = Element { name: s[start..i].to_string(), ..Default::default() };
    loop {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() {
            return None;
        }
        if b[i] == b'>' {
            return Some((el, i + 1, false));
        }
        if b[i] == b'/' {
            let close = s[i..].find('>')? + i;
            return Some((el, close + 1, true));
        }
        let ns = i;
        while i < b.len() && b[i] != b'=' && !b[i].is_ascii_whitespace() && b[i] != b'>' {
            i += 1;
        }
        let name = s[ns..i].to_string();
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'=') {
            i += 1;
        }
        if i >= b.len() {
            return None;
        }
        let q = b[i];
        if q != b'"' && q != b'\'' {
            el.attrs.push((name, String::new()));
            continue;
        }
        let vs = i + 1;
        let ve = s[vs..].find(q as char)? + vs;
        el.attrs.push((name, unescape(&s[vs..ve])));
        i = ve + 1;
    }
}

/// Indented XML for display ("XML View").
pub fn pretty(src: &str) -> String {
    match parse(src) {
        Some(root) => {
            let mut out = String::new();
            write_pretty(&root, 0, &mut out);
            out
        }
        None => src.to_string(),
    }
}

fn write_pretty(e: &Element, depth: usize, out: &mut String) {
    let pad = "  ".repeat(depth);
    out.push_str(&pad);
    out.push('<');
    out.push_str(&e.name);
    for (k, v) in &e.attrs {
        out.push_str(&format!(" {k}=\"{}\"", escape(v)));
    }
    let text = e.text.trim();
    if e.children.is_empty() && text.is_empty() {
        out.push_str(" />\n");
        return;
    }
    out.push('>');
    if e.children.is_empty() {
        out.push_str(&escape(text));
    } else {
        out.push('\n');
        if !text.is_empty() {
            out.push_str(&format!("{pad}  {}\n", escape(text)));
        }
        for c in &e.children {
            write_pretty(c, depth + 1, out);
        }
        out.push_str(&pad);
    }
    out.push_str(&format!("</{}>\n", e.name));
}

/// Event Viewer's "Friendly View": every element with its attributes and text, indented.
pub fn friendly(src: &str) -> Vec<(usize, String, String)> {
    let mut rows = Vec::new();
    if let Some(root) = parse(src) {
        for c in &root.children {
            write_friendly(c, 0, &mut rows);
        }
    }
    rows
}

fn write_friendly(e: &Element, depth: usize, rows: &mut Vec<(usize, String, String)>) {
    // <Data Name="X">v</Data> reads best as "X: v".
    if e.local() == "Data" && e.children.is_empty() {
        let name = e.attr("Name").filter(|n| !n.is_empty()).unwrap_or("Data").to_string();
        rows.push((depth, name, e.text.trim().to_string()));
        return;
    }
    rows.push((depth, e.local().to_string(), if e.children.is_empty() { e.text.trim().to_string() } else { String::new() }));
    for (k, v) in &e.attrs {
        if k.starts_with("xmlns") {
            continue;
        }
        rows.push((depth + 1, format!("[ {k}]"), v.clone()));
    }
    for c in &e.children {
        write_friendly(c, depth + 1, rows);
    }
}

/// Serializes an element (indented).
pub fn to_string(e: &Element) -> String {
    let mut out = String::new();
    write_pretty(e, 0, &mut out);
    out.trim_end().to_string()
}

/// The kinds of text `highlight` tells apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Token {
    /// `<`, `</`, `>`, `/>`, `=` and the brackets of CDATA sections.
    Delimiter,
    /// An element's name, and the name of a declaration or processing instruction.
    Name,
    /// An attribute's name.
    Attribute,
    /// An attribute's value, with its quotes.
    Value,
    /// A comment, `<!-- … -->`.
    Comment,
    /// An entity or character reference in text, such as `&amp;`.
    Entity,
}

/// The parts of XML text to colour, as (kind, start, length) with positions in UTF-16 code
/// units (what a TextBlock counts). Text between tags is left out. Works on any text,
/// well-formed or not: it never fails, it only colours less.
pub fn highlight(xml: &str) -> Vec<(Token, usize, usize)> {
    let chars: Vec<char> = xml.chars().collect();
    // The UTF-16 position of each char, and of the end.
    let mut pos = Vec::with_capacity(chars.len() + 1);
    let mut p = 0;
    for c in &chars {
        pos.push(p);
        p += c.len_utf16();
    }
    pos.push(p);
    let mut out: Vec<(Token, usize, usize)> = Vec::new();
    let mut push = |kind: Token, from: usize, to: usize| {
        if to > from {
            out.push((kind, pos[from], pos[to] - pos[from]));
        }
    };
    let starts = |i: usize, s: &str| s.chars().enumerate().all(|(k, c)| chars.get(i + k) == Some(&c));
    let find = |from: usize, s: &str| (from..chars.len()).find(|&i| starts(i, s));
    let is_name = |c: char| c.is_alphanumeric() || matches!(c, ':' | '_' | '-' | '.');
    let n = chars.len();
    let mut i = 0;
    while i < n {
        if chars[i] == '&' {
            // An entity: up to the ';' (if it comes soon).
            let end = (i + 1..n.min(i + 12)).find(|&k| chars[k] == ';');
            match end {
                Some(e) => {
                    push(Token::Entity, i, e + 1);
                    i = e + 1;
                }
                None => i += 1,
            }
            continue;
        }
        if chars[i] != '<' {
            i += 1;
            continue;
        }
        if starts(i, "<!--") {
            let end = find(i + 4, "-->").map_or(n, |e| e + 3);
            push(Token::Comment, i, end);
            i = end;
        } else if starts(i, "<![CDATA[") {
            push(Token::Delimiter, i, i + 9);
            match find(i + 9, "]]>") {
                Some(e) => {
                    push(Token::Delimiter, e, e + 3);
                    i = e + 3;
                }
                None => i = n,
            }
        } else {
            // A tag, a declaration (<!DOCTYPE …>) or a processing instruction (<?xml …?>).
            let mut j = i + 1;
            if j < n && matches!(chars[j], '/' | '?' | '!') {
                j += 1;
            }
            push(Token::Delimiter, i, j);
            let name = j;
            while j < n && is_name(chars[j]) {
                j += 1;
            }
            push(Token::Name, name, j);
            // Attributes, up to the end of the tag.
            while j < n && chars[j] != '>' && chars[j] != '<' {
                let c = chars[j];
                if c == '"' || c == '\'' {
                    let end = (j + 1..n).find(|&k| chars[k] == c).map_or(n, |e| e + 1);
                    push(Token::Value, j, end);
                    j = end;
                } else if c == '=' {
                    push(Token::Delimiter, j, j + 1);
                    j += 1;
                } else if (c == '/' || c == '?') && chars.get(j + 1) == Some(&'>') {
                    push(Token::Delimiter, j, j + 2);
                    j += 2;
                    break;
                } else if is_name(c) {
                    let start = j;
                    while j < n && is_name(chars[j]) {
                        j += 1;
                    }
                    push(Token::Attribute, start, j);
                } else {
                    j += 1;
                }
            }
            if j < n && chars[j] == '>' {
                push(Token::Delimiter, j, j + 1);
                j += 1;
            }
            i = j.max(i + 1);
        }
    }
    out
}

#[cfg(test)]
mod highlight_tests {
    use super::{Token, highlight};

    fn spans(xml: &str) -> Vec<(Token, String)> {
        let units: Vec<u16> = xml.encode_utf16().collect();
        highlight(xml).into_iter().map(|(t, s, l)| (t, String::from_utf16_lossy(&units[s..s + l]))).collect()
    }

    #[test]
    fn tags_attributes_and_values() {
        let s = spans(r#"<Provider Name="EventLog" Guid='{1}' />"#);
        assert_eq!(
            s,
            vec![
                (Token::Delimiter, "<".into()),
                (Token::Name, "Provider".into()),
                (Token::Attribute, "Name".into()),
                (Token::Delimiter, "=".into()),
                (Token::Value, "\"EventLog\"".into()),
                (Token::Attribute, "Guid".into()),
                (Token::Delimiter, "=".into()),
                (Token::Value, "'{1}'".into()),
                (Token::Delimiter, "/>".into()),
            ]
        );
    }

    #[test]
    fn text_comments_entities_and_closing_tags() {
        let s = spans("<a>x &amp; y<!-- note --></a>");
        assert_eq!(
            s,
            vec![
                (Token::Delimiter, "<".into()),
                (Token::Name, "a".into()),
                (Token::Delimiter, ">".into()),
                (Token::Entity, "&amp;".into()),
                (Token::Comment, "<!-- note -->".into()),
                (Token::Delimiter, "</".into()),
                (Token::Name, "a".into()),
                (Token::Delimiter, ">".into()),
            ]
        );
    }

    #[test]
    fn positions_are_in_utf16_units() {
        // "😀" is two UTF-16 units: the tag after it starts at 3, not 2.
        let h = highlight("é😀<b>");
        assert_eq!(h[0], (Token::Delimiter, 3, 1));
    }

    #[test]
    fn broken_xml_still_gives_spans() {
        assert!(!highlight("<a b=\"unclosed").is_empty());
        assert!(!highlight("<!-- unclosed").is_empty());
        assert!(highlight("plain text").is_empty());
        assert!(!highlight("<?xml version=\"1.0\"?><![CDATA[x]]>").is_empty());
    }
}
