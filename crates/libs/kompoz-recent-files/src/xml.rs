//! The little XML an XBEL file is, read into a tree and written back as it was: elements with their attributes in
//! their order, texts as written (their entities kept), comments, processing instructions and a doctype kept as they
//! are, so that what another app wrote in the list (its own metadata, a bookmark's title) survives our change.

/// A node of the tree.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Node {
    Element(Element),
    /// A text as written (its entities not read).
    Text(String),
    /// A comment, a processing instruction, a doctype or a CDATA section, as written.
    Other(String),
}

/// An element: its qualified name (`bookmark:application`), its attributes (their values read), what it holds.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Element {
    pub(crate) name: String,
    pub(crate) attributes: Vec<(String, String)>,
    pub(crate) children: Vec<Node>,
    /// Its start tag as it was read, up to its `>` or `/>` (none once an attribute changed): written back as it was.
    raw_start: Option<String>,
    /// Whether it was read as `<a/>`.
    self_closed: bool,
}

impl Element {
    pub(crate) fn new(name: &str) -> Element {
        Element { name: name.to_string(), ..Element::default() }
    }

    pub(crate) fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    pub(crate) fn set_attribute(&mut self, name: &str, value: impl Into<String>) {
        let value = value.into();
        if self.attribute(name) == Some(value.as_str()) {
            return;
        }
        self.raw_start = None;
        match self.attributes.iter_mut().find(|(n, _)| n == name) {
            Some((_, v)) => *v = value,
            None => self.attributes.push((name.to_string(), value)),
        }
    }

    pub(crate) fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|n| if let Node::Element(e) = n { Some(e) } else { None })
    }

    pub(crate) fn elements_mut(&mut self) -> impl Iterator<Item = &mut Element> {
        self.children.iter_mut().filter_map(|n| if let Node::Element(e) = n { Some(e) } else { None })
    }

    pub(crate) fn child(&self, name: &str) -> Option<&Element> {
        self.elements().find(|e| e.name == name)
    }

    /// The child `name`, made (at the end) where there is none.
    pub(crate) fn child_or_new(&mut self, name: &str) -> &mut Element {
        let at = match self.children.iter().position(|n| matches!(n, Node::Element(e) if e.name == name)) {
            Some(at) => at,
            None => {
                self.children.push(Node::Element(Element::new(name)));
                self.children.len() - 1
            }
        };
        match &mut self.children[at] {
            Node::Element(e) => e,
            _ => unreachable!("the child found is an element"),
        }
    }

    /// Its text (its texts' entities read).
    pub(crate) fn text(&self) -> String {
        let mut out = String::new();
        for n in &self.children {
            if let Node::Text(t) = n {
                out.push_str(&unescape(t));
            }
        }
        out
    }
}

/// A document: what comes before its root element, the root, what comes after.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Document {
    pub(crate) before: Vec<Node>,
    pub(crate) root: Element,
    pub(crate) after: Vec<Node>,
}

/// The entities of a text or an attribute's value read: the five XML's own and character references.
pub(crate) fn unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';') else { break };
        let entity = &rest[1..end];
        let ch = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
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

/// A text written for an attribute's value or an element's text, as GLib's `g_markup_escape_text` writes it.
pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => out.push_str(&format!("&#x{:x};", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// What reading stopped at: where, and why.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ParseError(pub usize, pub &'static str);

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn fail<T>(&self, why: &'static str) -> Result<T, ParseError> {
        Err(ParseError(self.at, why))
    }

    /// What is up to `end` (and `end` itself), as written.
    fn until(&mut self, end: &str) -> Result<&'a str, ParseError> {
        match self.rest().find(end) {
            Some(i) => {
                let s = &self.rest()[..i + end.len()];
                self.at += i + end.len();
                Ok(s)
            }
            None => self.fail("cut short"),
        }
    }

    fn skip_space(&mut self) {
        let skipped = self.rest().len() - self.rest().trim_start().len();
        self.at += skipped;
    }

    fn name(&mut self) -> Result<&'a str, ParseError> {
        let rest = self.rest();
        let end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '=' | '/' | '>' | '<' | '"' | '\''))
            .unwrap_or(rest.len());
        if end == 0 {
            return self.fail("a name was expected");
        }
        self.at += end;
        Ok(&rest[..end])
    }

    /// A node that isn't an element or a text (`<!-- -->`, `<? ?>`, `<!DOCTYPE >`, `<![CDATA[ ]]>`), if one is next.
    fn other(&mut self) -> Result<Option<Node>, ParseError> {
        let rest = self.rest();
        let end = if rest.starts_with("<!--") {
            "-->"
        } else if rest.starts_with("<?") {
            "?>"
        } else if rest.starts_with("<![CDATA[") {
            "]]>"
        } else if rest.starts_with("<!") {
            ">"
        } else {
            return Ok(None);
        };
        Ok(Some(Node::Other(self.until(end)?.to_string())))
    }

    /// The element whose `<` is next.
    fn element(&mut self, depth: usize) -> Result<Element, ParseError> {
        if depth > 64 {
            return self.fail("nested too deep");
        }
        let start = self.at;
        self.at += 1;
        let mut element = Element::new(self.name()?);
        loop {
            self.skip_space();
            let rest = self.rest();
            if rest.starts_with("/>") {
                element.raw_start = Some(self.text[start..self.at].to_string());
                element.self_closed = true;
                self.at += 2;
                return Ok(element);
            }
            if rest.starts_with('>') {
                element.raw_start = Some(self.text[start..self.at].to_string());
                self.at += 1;
                break;
            }
            let name = self.name()?.to_string();
            self.skip_space();
            if !self.rest().starts_with('=') {
                return self.fail("an attribute's = was expected");
            }
            self.at += 1;
            self.skip_space();
            let quote = match self.rest().chars().next() {
                Some(q @ ('"' | '\'')) => q,
                _ => return self.fail("an attribute's value was expected"),
            };
            self.at += 1;
            let value = self.until(&quote.to_string())?;
            element.attributes.push((name, unescape(&value[..value.len() - 1])));
        }
        loop {
            let rest = self.rest();
            if rest.is_empty() {
                return self.fail("an element isn't closed");
            }
            if let Some(close) = rest.strip_prefix("</") {
                let end = close.find('>').unwrap_or(close.len());
                if close[..end].trim() != element.name {
                    return self.fail("an element is closed by another's end tag");
                }
                self.at += 2 + end + 1;
                return Ok(element);
            }
            if let Some(other) = self.other()? {
                element.children.push(other);
            } else if rest.starts_with('<') {
                element.children.push(Node::Element(self.element(depth + 1)?));
            } else {
                let end = rest.find('<').unwrap_or(rest.len());
                element.children.push(Node::Text(rest[..end].to_string()));
                self.at += end;
            }
        }
    }
}

/// `text` read as a document.
pub(crate) fn parse(text: &str) -> Result<Document, ParseError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut r = Reader { text, at: 0 };
    let mut before = Vec::new();
    loop {
        let space_at = r.at;
        r.skip_space();
        if r.at > space_at {
            before.push(Node::Text(text[space_at..r.at].to_string()));
        }
        if let Some(other) = r.other()? {
            before.push(other);
            continue;
        }
        if r.rest().starts_with('<') {
            break;
        }
        return r.fail("no root element");
    }
    let root = r.element(0)?;
    let mut after = Vec::new();
    loop {
        let space_at = r.at;
        r.skip_space();
        if r.at > space_at {
            after.push(Node::Text(text[space_at..r.at].to_string()));
        }
        if r.rest().is_empty() {
            break;
        }
        match r.other()? {
            Some(other) => after.push(other),
            None => return r.fail("something after the root element"),
        }
    }
    Ok(Document { before, root, after })
}

fn write_element(e: &Element, out: &mut String) {
    match &e.raw_start {
        Some(raw) => out.push_str(raw),
        None => {
            out.push('<');
            out.push_str(&e.name);
            for (name, value) in &e.attributes {
                out.push(' ');
                out.push_str(name);
                out.push_str("=\"");
                out.push_str(&escape(value));
                out.push('"');
            }
        }
    }
    if e.children.is_empty() && (e.self_closed || e.raw_start.is_none()) {
        out.push_str("/>");
        return;
    }
    out.push('>');
    for n in &e.children {
        write_node(n, out);
    }
    out.push_str("</");
    out.push_str(&e.name);
    out.push('>');
}

fn write_node(n: &Node, out: &mut String) {
    match n {
        Node::Element(e) => write_element(e, out),
        Node::Text(t) | Node::Other(t) => out.push_str(t),
    }
}

/// The document as text.
pub(crate) fn write(doc: &Document) -> String {
    let mut out = String::new();
    for n in &doc.before {
        write_node(n, &mut out);
    }
    write_element(&doc.root, &mut out);
    for n in &doc.after {
        write_node(n, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_is_written_back_as_it_was_read() {
        let text = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- a list -->\n<xbel version=\"1.0\"\n      \
                    xmlns:bookmark=\"http://www.freedesktop.org/standards/desktop-bookmarks\">\n  <bookmark \
                    href=\"file:///a%20b\" added=\"x\"><title>A &amp; B</title><info><metadata owner=\"o\"><x:y \
                    z='1'/><![CDATA[<raw>]]></metadata></info></bookmark>\n</xbel>\n";
        let doc = parse(text).unwrap();
        assert_eq!(doc.root.name, "xbel");
        let b = doc.root.child("bookmark").unwrap();
        assert_eq!(b.attribute("href"), Some("file:///a%20b"));
        assert_eq!(b.child("title").unwrap().text(), "A & B");
        assert_eq!(write(&doc), text, "byte for byte");
        let mut changed = doc.clone();
        changed.root.child_or_new("bookmark").set_attribute("added", "y");
        assert!(
            write(&changed).contains("<bookmark href=\"file:///a%20b\" added=\"y\">"),
            "a tag changed is written anew"
        );
    }

    #[test]
    fn entities_are_read_and_written() {
        assert_eq!(unescape("a&amp;b &lt;&gt; &quot;&apos; &#233;&#xE9; &bogus; &"), "a&b <> \"' éé &bogus; &");
        assert_eq!(escape("'okular %u' <a & \"b\">"), "&apos;okular %u&apos; &lt;a &amp; &quot;b&quot;&gt;");
        let doc = parse("<a v=\"&apos;x %u&apos;\"/>").unwrap();
        assert_eq!(doc.root.attribute("v"), Some("'x %u'"));
        assert_eq!(write(&doc), "<a v=\"&apos;x %u&apos;\"/>");
    }

    #[test]
    fn what_isnt_a_document_is_refused() {
        for bad in ["", "text", "<a>", "<a></b>", "<a b></a>", "<a b=c/>", "<a/><b/>", "<a><b></a>"] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
        let deep = "<a>".repeat(100) + &"</a>".repeat(100);
        assert!(parse(&deep).is_err(), "nested too deep");
    }

    #[test]
    fn children_are_found_and_made() {
        let mut doc = parse("<info><metadata owner=\"x\"/></info>").unwrap();
        doc.root.child_or_new("metadata").set_attribute("owner", "y");
        doc.root.child_or_new("other").set_attribute("a", "1");
        assert_eq!(write(&doc), "<info><metadata owner=\"y\"/><other a=\"1\"/></info>");
    }
}
