//! A lenient HTML tree for built pages.
//!
//! This is deliberately not a spec-conforming HTML5 parser: unknown and
//! unbalanced markup is kept as close to the source order as possible.

use std::collections::HashMap;

const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr",
];
const DROP: &[&str] = &[
    "script", "style", "nav", "noscript", "template", "svg", "iframe", "head",
];
const BLOCK: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "body",
    "dd",
    "details",
    "div",
    "dl",
    "dt",
    "figcaption",
    "figure",
    "footer",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "li",
    "main",
    "ol",
    "p",
    "pre",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "ul",
    "html",
];
/// md-book's previous/next page buttons sit inside `<main>` but are navigation.
const DROP_CLASSES: &[&str] = &["nav-footer"];

#[derive(Debug)]
pub(crate) enum Kid {
    Text(String),
    Element(Node),
}

#[derive(Debug, Default)]
pub(crate) struct Node {
    pub tag: String,
    attrs: HashMap<String, String>,
    pub kids: Vec<Kid>,
}

impl Node {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.get(name).map(String::as_str)
    }

    pub fn classes(&self) -> impl Iterator<Item = &str> {
        self.attr("class").unwrap_or_default().split_whitespace()
    }

    pub fn is_block(&self) -> bool {
        BLOCK.contains(&self.tag.as_str())
    }

    /// Whether the element carries no page content.
    ///
    /// The `hidden` attribute is not a reason to drop content: tab panels and
    /// download lists carry it until a script reveals them.
    pub fn hidden(&self) -> bool {
        DROP.contains(&self.tag.as_str())
            || self.attr("aria-hidden") == Some("true")
            || self.classes().any(|class| DROP_CLASSES.contains(&class))
    }

    pub fn elements(&self) -> impl Iterator<Item = &Node> {
        self.kids.iter().filter_map(|kid| match kid {
            Kid::Element(node) => Some(node),
            Kid::Text(_) => None,
        })
    }

    /// This node and every descendant, in document order.
    pub fn walk(&self) -> Vec<&Node> {
        let mut found = Vec::new();
        let mut pending = vec![self];
        while let Some(node) = pending.pop() {
            found.push(node);
            let first_child = pending.len();
            pending.extend(node.elements());
            pending[first_child..].reverse();
        }
        found
    }
}

/// Open elements; the first entry is the document root.
struct Tree {
    stack: Vec<Node>,
}

impl Tree {
    fn top(&self) -> &str {
        self.stack.last().map_or("", |node| node.tag.as_str())
    }

    fn pop(&mut self) {
        if self.stack.len() > 1 {
            if let Some(node) = self.stack.pop() {
                self.push_kid(Kid::Element(node));
            }
        }
    }

    fn push_kid(&mut self, kid: Kid) {
        if let Some(parent) = self.stack.last_mut() {
            parent.kids.push(kid);
        }
    }

    fn data(&mut self, text: &str) {
        if !text.is_empty() {
            self.push_kid(Kid::Text(text.to_string()));
        }
    }

    fn start(&mut self, node: Node, self_closing: bool) {
        if self_closing {
            self.push_kid(Kid::Element(node));
            return;
        }
        // Implied end tags, so unclosed <p>/<li>/<td> do not nest forever.
        if node.is_block() && self.top() == "p" {
            self.pop();
        }
        let closes: &[&str] = match node.tag.as_str() {
            "li" => &["li"],
            "tr" => &["tr", "td", "th"],
            "td" | "th" => &["td", "th"],
            "dt" | "dd" => &["dt", "dd"],
            _ => &[],
        };
        while closes.contains(&self.top()) {
            self.pop();
        }
        if VOID.contains(&node.tag.as_str()) {
            self.push_kid(Kid::Element(node));
        } else {
            self.stack.push(node);
        }
    }

    fn end(&mut self, tag: &str) {
        if let Some(open) = self.stack.iter().skip(1).rposition(|node| node.tag == tag) {
            while self.stack.len() > open + 1 {
                self.pop();
            }
        }
    }

    fn finish(mut self) -> Node {
        while self.stack.len() > 1 {
            self.pop();
        }
        self.stack.pop().unwrap_or_default()
    }
}

fn decode(text: &str) -> String {
    html_escape::decode_html_entities(text).into_owned()
}

fn ends_name(c: char) -> bool {
    c.is_ascii_whitespace() || c == '/' || c == '>'
}

/// Parse the start tag at the beginning of `source` (which starts with `<`).
/// Returns the node, whether it closed itself, and the bytes consumed.
fn start_tag(source: &str) -> Option<(Node, bool, usize)> {
    let mut rest = &source[1..];
    let name_end = rest.find(ends_name)?;
    let mut node = Node {
        tag: rest[..name_end].to_ascii_lowercase(),
        ..Node::default()
    };
    rest = &rest[name_end..];
    loop {
        let trimmed = rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
        let slash = rest[..rest.len() - trimmed.len()].ends_with('/');
        rest = trimmed;
        if let Some(after) = rest.strip_prefix('>') {
            return Some((node, slash, source.len() - after.len()));
        }
        let first = rest.chars().next()?.len_utf8();
        let end = first + rest[first..].find(|c| ends_name(c) || c == '=')?;
        let name = rest[..end].to_ascii_lowercase();
        rest = rest[end..].trim_start();
        let mut value = String::new();
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''));
            if let Some(quote) = quote {
                let length = after[1..].find(quote)?;
                value = decode(&after[1..1 + length]);
                rest = &after[length + 2..];
            } else {
                let length = after.find(|c: char| c.is_ascii_whitespace() || c == '>')?;
                value = decode(&after[..length]);
                rest = &after[length..];
            }
        }
        node.attrs.insert(name, value);
    }
}

/// The offset of the end tag that closes a raw-text element, or the length.
fn raw_text_end(source: &str, tag: &str) -> usize {
    let closing = format!("</{tag}");
    let lower = source.to_ascii_lowercase();
    lower
        .match_indices(&closing)
        .find(|(at, _)| lower[at + closing.len()..].starts_with(ends_name))
        .map_or(source.len(), |(at, _)| at)
}

/// Consume the markup at the start of `source` (which starts with `<`),
/// returning the number of bytes used.
fn markup(tree: &mut Tree, source: &str) -> usize {
    let past = |mark: &str, from: usize| {
        source[from..]
            .find(mark)
            .map_or(source.len(), |at| from + at + mark.len())
    };
    if source.starts_with("<!--") {
        return past("-->", 4);
    }
    if source.starts_with("<!") || source.starts_with("<?") {
        return past(">", 2);
    }
    if let Some(name) = source.strip_prefix("</") {
        if name.starts_with(|c: char| c.is_ascii_alphabetic()) {
            let end = name.find(ends_name).unwrap_or(name.len());
            tree.end(&name[..end].to_ascii_lowercase());
        }
        return past(">", 2);
    }
    if source[1..].starts_with(|c: char| c.is_ascii_alphabetic()) {
        let Some((node, self_closing, used)) = start_tag(source) else {
            // An unterminated tag at the end of the document is text.
            tree.data(&decode(source));
            return source.len();
        };
        let raw = !self_closing && matches!(node.tag.as_str(), "script" | "style");
        let tag = node.tag.clone();
        tree.start(node, self_closing);
        if !raw {
            return used;
        }
        let length = raw_text_end(&source[used..], &tag);
        tree.data(&source[used..used + length]);
        return used + length;
    }
    tree.data("<");
    1
}

/// Parse a document into a tree under a synthetic root.
pub(crate) fn parse(source: &str) -> Node {
    let mut tree = Tree {
        stack: vec![Node {
            tag: "#root".to_string(),
            ..Node::default()
        }],
    };
    let mut rest = source;
    while !rest.is_empty() {
        let text = rest.find('<').unwrap_or(rest.len());
        tree.data(&decode(&rest[..text]));
        rest = &rest[text..];
        if !rest.is_empty() {
            let used = markup(&mut tree, rest);
            rest = &rest[used..];
        }
    }
    tree.finish()
}
