//! Reads Markdown back: code, links, tags and the words it holds.

use super::url;
use markdown::mdast::Node;
use markdown::{to_mdast, ParseOptions};
use std::collections::{BTreeMap, BTreeSet};

/// The closing line of a fence, if `line` is one.
fn closing_fence(line: &str) -> &str {
    line.trim_start_matches([' ', '\t', '>'])
        .trim_end_matches([' ', '\t'])
}

/// The fence a line opens: after quote marks and an optional list marker.
fn opening_fence(line: &str) -> Option<(char, usize)> {
    let mut rest = line.trim_start_matches([' ', '\t', '>']);
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let marker = if rest.starts_with(['-', '*']) {
        Some(1)
    } else {
        (digits > 0 && rest[digits..].starts_with('.')).then_some(digits + 1)
    };
    if let Some(length) = marker {
        if rest[length..].starts_with([' ', '\t']) {
            rest = rest[length..].trim_start_matches([' ', '\t']);
        }
    }
    let mark = rest.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let run = rest.len() - rest.trim_start_matches(mark).len();
    (run >= 3).then_some((mark, run))
}

fn without_fences(markdown: &str) -> String {
    let lines: Vec<&str> = markdown.split('\n').collect();
    let mut out = Vec::with_capacity(lines.len());
    let mut at = 0;
    while at < lines.len() {
        let close = opening_fence(lines[at]).and_then(|(mark, run)| {
            (3..=run).rev().find_map(|length| {
                let fence = mark.to_string().repeat(length);
                (at + 1..lines.len()).find(|&end| closing_fence(lines[end]) == fence)
            })
        });
        match close {
            Some(end) => {
                out.push("");
                at = end + 1;
            }
            None => {
                out.push(lines[at]);
                at += 1;
            }
        }
    }
    out.join("\n")
}

/// Whether a blank line starts at this newline.
fn ends_paragraph(rest: &[u8]) -> bool {
    rest.first() == Some(&b'\n')
        && rest[1..]
            .iter()
            .take_while(|b| b.is_ascii_whitespace())
            .any(|b| *b == b'\n')
}

fn backticks(bytes: &[u8]) -> usize {
    bytes.iter().take_while(|b| **b == b'`').count()
}

/// The end of the code span opened by `run` backticks before `from`.
fn span_end(bytes: &[u8], from: usize, run: usize) -> Option<usize> {
    let mut at = from;
    while at < bytes.len() {
        let found = backticks(&bytes[at..]);
        if found == run && at > from {
            return Some(at + found);
        }
        if ends_paragraph(&bytes[at..]) {
            return None;
        }
        at += found.max(1);
    }
    None
}

fn without_code_spans(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let (mut kept, mut at) = (0, 0);
    while at < bytes.len() {
        let run = backticks(&bytes[at..]);
        if run == 0 {
            at += 1;
            continue;
        }
        let escaped = at > 0 && bytes[at - 1] == b'\\';
        match span_end(bytes, at + run, run).filter(|_| !escaped) {
            Some(end) => {
                out.push_str(&text[kept..at]);
                kept = end;
                at = end;
            }
            None => at += run,
        }
    }
    out.push_str(&text[kept..]);
    out
}

/// Markdown with fenced and inline code removed.
pub(crate) fn prose(markdown: &str) -> String {
    without_code_spans(&without_fences(markdown))
}

/// Whether any tag, comment or doctype is present. Autolinks (`<https://...>`)
/// and escaped `\<` do not match.
pub(crate) fn has_html_tag(text: &str) -> bool {
    text.match_indices('<').any(|(at, _)| {
        if text[..at].ends_with('\\') {
            return false;
        }
        let rest = &text[at + 1..];
        if rest.starts_with("!--") {
            return true;
        }
        if rest
            .get(..8)
            .is_some_and(|start| start.eq_ignore_ascii_case("!doctype"))
        {
            return !rest[8..].starts_with(|c: char| c.is_alphanumeric() || c == '_');
        }
        let name = rest.strip_prefix('/').unwrap_or(rest);
        name.starts_with(|c: char| c.is_ascii_alphabetic())
            && name
                .trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '-')
                .starts_with(|c: char| c.is_whitespace() || c == '/' || c == '>')
    })
}

/// The destination of a link whose `(` came just before `text`, with the
/// length up to and including the closing `)`. As in CommonMark, the
/// destination may hold balanced or escaped parentheses, or be wrapped in
/// `<...>`, and may be followed by a quoted or parenthesised title.
fn link_target(text: &str) -> Option<(String, usize)> {
    let mut rest = text.trim_start();
    let mut target = String::new();
    if let Some(inner) = rest.strip_prefix('<') {
        let end = inner.find(['>', '\n'])?;
        target.push_str(&inner[..end]);
        rest = inner[end..].strip_prefix('>')?;
    } else {
        let mut depth = 0usize;
        let mut chars = rest.char_indices().peekable();
        let mut end = rest.len();
        while let Some((at, c)) = chars.next() {
            match c {
                '\\' => match chars.next_if(|(_, next)| next.is_ascii_punctuation()) {
                    Some((_, escaped)) => target.push(escaped),
                    None => target.push(c),
                },
                '(' => {
                    depth += 1;
                    target.push(c);
                }
                ')' if depth > 0 => {
                    depth -= 1;
                    target.push(c);
                }
                c if c == ')' || c.is_whitespace() => {
                    end = at;
                    break;
                }
                _ => target.push(c),
            }
        }
        if depth > 0 {
            return None;
        }
        rest = &rest[end..];
    }
    let after = rest.trim_start();
    let close = match after.chars().next() {
        Some(quote @ ('"' | '\'')) => Some(quote),
        Some('(') => Some(')'),
        _ => None,
    };
    // A title must be set apart from the destination by whitespace.
    rest = match close.filter(|_| after.len() < rest.len()) {
        Some(close) => after[title_length(&after[1..], close)? + 1..].trim_start(),
        None => after,
    };
    let rest = rest.strip_prefix(')')?;
    (!target.is_empty()).then(|| (target, text.len() - rest.len()))
}

/// The length of a title through its closing mark; it cannot span a blank line.
fn title_length(text: &str, close: char) -> Option<usize> {
    let mut escaped = false;
    for (at, c) in text.char_indices() {
        if c == close && !escaped {
            return Some(at + c.len_utf8());
        }
        if ends_paragraph(&text.as_bytes()[at..]) {
            return None;
        }
        escaped = c == '\\' && !escaped;
    }
    None
}

/// The leading run of `text` that holds no whitespace and none of `stop`,
/// provided `close` follows it.
fn destination(text: &str, stop: char) -> Option<&str> {
    let end = text.find(|c: char| c.is_whitespace() || c == stop)?;
    (end > 0 && text[end..].starts_with(stop)).then(|| &text[..end])
}

fn is_web(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

/// The reference links and definitions of a document.
#[derive(Default)]
struct References {
    /// Identifiers that a link or image refers to.
    used: BTreeSet<String>,
    /// The destination of each identifier's effective definition.
    defined: BTreeMap<String, String>,
    /// Where each definition sits, effective or not.
    spans: Vec<(usize, usize)>,
}

impl References {
    fn visit(&mut self, node: &Node) {
        match node {
            Node::LinkReference(link) => {
                self.used.insert(link.identifier.clone());
            }
            Node::ImageReference(image) => {
                self.used.insert(image.identifier.clone());
            }
            Node::Definition(definition) => {
                // As in CommonMark, the first definition of an identifier wins.
                self.defined
                    .entry(definition.identifier.clone())
                    .or_insert_with(|| definition.url.clone());
                if let Some(position) = &definition.position {
                    self.spans
                        .push((position.start.offset, position.end.offset));
                }
            }
            _ => {}
        }
        for child in node.children().into_iter().flatten() {
            self.visit(child);
        }
    }
}

/// Link, image, referenced definition and autolink destinations outside code.
pub(crate) fn targets(markdown: &str) -> BTreeSet<String> {
    let mut references = References::default();
    // Only MDX parsing can fail, so GFM (for its footnotes) always parses.
    if let Ok(tree) = to_mdast(markdown, &ParseOptions::gfm()) {
        references.visit(&tree);
    }
    let mut found: BTreeSet<String> = references
        .used
        .iter()
        .filter_map(|identifier| references.defined.get(identifier).cloned())
        .collect();
    // Definitions are done with; their titles must not be read as links.
    let mut rest = markdown.to_string();
    for (start, end) in references.spans.into_iter().rev() {
        rest.replace_range(start..end, "");
    }
    let text = prose(&rest);
    let mut at = 0;
    while let Some(next) = text[at..].find(['<', ']']) {
        at += next;
        let here = &text[at..];
        // Each link is consumed whole, so nothing in its title is scanned.
        if let Some((link, length)) = here.strip_prefix("](").and_then(link_target) {
            found.insert(link);
            at += 2 + length;
        } else if let Some(url) = here
            .strip_prefix('<')
            .and_then(|inner| destination(inner, '>'))
            .filter(|url| is_web(url))
        {
            found.insert(url.to_string());
            at += url.len() + 2;
        } else {
            at += 1;
        }
    }
    found
}

/// The destination of a `- [label](destination)` list item.
pub(crate) fn link_item(line: &str) -> Option<String> {
    let mut rest = line.trim_start().strip_prefix(['-', '*'])?;
    rest = rest.strip_prefix(" [")?;
    loop {
        let at = rest.find(['[', ']'])?;
        if rest[at..].starts_with(']') {
            return link_target(rest[at + 1..].strip_prefix('(')?).map(|(link, _)| link);
        }
        let nested = rest[at..].find(']')?;
        rest = &rest[at + nested + 1..];
    }
}

pub(crate) fn words(text: &str) -> BTreeSet<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() >= 3)
        .map(str::to_string)
        .collect()
}

/// The length of a link or image target that starts `text`.
fn target_length(text: &str) -> Option<usize> {
    let through = |from: usize| link_target(&text[from..]).map(|(_, length)| from + length);
    if let Some(image) = text.strip_prefix("![") {
        let close = 2 + image.find(']')?;
        return text[close..]
            .starts_with("](")
            .then(|| through(close + 2))
            .flatten();
    }
    if text.starts_with("<http://") || text.starts_with("<https://") {
        return destination(&text[1..], '>').map(|url| url.len() + 2);
    }
    text.starts_with("](").then(|| through(2)).flatten()
}

/// Text reduced to letters and digits, without link and image targets.
pub(crate) fn letters(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        if let Some(length) = target_length(rest) {
            rest = &rest[length..];
            continue;
        }
        kept.push(first);
        rest = &rest[first.len_utf8()..];
    }
    kept.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// Site-relative path of a URL under `base`, which ends with `/`; `None` if the
/// URL's path is outside it.
pub(crate) fn relative_path(base: &str, address: &str) -> Option<String> {
    let path = url::unquote(&url::split(address).path);
    let root = url::unquote(&url::split(base).path);
    // The root itself may be written without its trailing slash.
    if path == root.trim_end_matches('/') {
        return Some(String::new());
    }
    path.strip_prefix(&root)
        .map(|rel| rel.trim_start_matches('/').to_string())
}
