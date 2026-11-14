//! A small XML reader for the documents this app handles (event XML, QueryLists, custom view
//! files) and the text renderings built from them.

#[derive(Clone, Debug, Default)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Element>,
    pub text: String,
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
                let (el, len, self_closing) = parse_tag(&src[i..])?;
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
