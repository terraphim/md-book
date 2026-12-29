//! Reads Markdown back: code, links, tags and the words it holds.

use super::url;
use std::collections::BTreeSet;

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

/// The leading run of `text` that holds no whitespace and none of `stop`,
/// provided `close` follows it.
fn destination(text: &str, stop: char) -> Option<&str> {
    let end = text.find(|c: char| c.is_whitespace() || c == stop)?;
    (end > 0 && text[end..].starts_with(stop)).then(|| &text[..end])
}

fn is_web(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

/// Link, image and autolink destinations outside code.
pub(crate) fn targets(markdown: &str) -> BTreeSet<String> {
    let text = prose(markdown);
    let links = text
        .match_indices("](")
        .filter_map(|(at, _)| destination(&text[at + 2..], ')'));
    let autolinks = text
        .match_indices('<')
        .filter_map(|(at, _)| destination(&text[at + 1..], '>'))
        .filter(|url| is_web(url));
    links.chain(autolinks).map(str::to_string).collect()
}

/// The destination of a `- [label](destination)` list item.
pub(crate) fn link_item(line: &str) -> Option<&str> {
    let mut rest = line.trim_start().strip_prefix(['-', '*'])?;
    rest = rest.strip_prefix(" [")?;
    loop {
        let at = rest.find(['[', ']'])?;
        if rest[at..].starts_with(']') {
            return destination(rest[at + 1..].strip_prefix('(')?, ')');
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
    let through = |from: usize, stop: char| {
        let rest = &text[from..];
        let end = rest.find(|c: char| c.is_whitespace() || c == stop)?;
        rest[end..].starts_with(stop).then_some(from + end + 1)
    };
    if let Some(image) = text.strip_prefix("![") {
        let close = 2 + image.find(']')?;
        return text[close..]
            .starts_with("](")
            .then(|| through(close + 2, ')'))
            .flatten();
    }
    if text.starts_with("<http://") || text.starts_with("<https://") {
        return through(1, '>');
    }
    text.starts_with("](").then(|| through(2, ')')).flatten()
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

/// Site-relative path of a URL under `base`.
pub(crate) fn relative_path(base: &str, address: &str) -> String {
    let path = url::unquote(&url::split(address).path);
    let root = url::split(base).path;
    path.strip_prefix(&root)
        .unwrap_or(&path)
        .trim_start_matches('/')
        .to_string()
}
