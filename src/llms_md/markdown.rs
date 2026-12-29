//! Renders the content of a built page as Markdown.

use super::html::{Kid, Node};
use super::url;

/// Tables that mark yes/partial/no with an icon alone would otherwise lose it.
const ICON_WORDS: &[(&str, &str)] = &[
    ("fa-check", "Yes"),
    ("fa-minus", "Partial"),
    ("fa-xmark", "No"),
    ("fa-times", "No"),
];

/// How whitespace in page text is collapsed.
#[derive(Clone, Copy, PartialEq)]
enum Lines {
    Join,
    Keep,
}

pub(crate) fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn text_of(node: &Node, raw: bool) -> String {
    let mut out = String::new();
    for kid in &node.kids {
        match kid {
            Kid::Text(text) => out.push_str(text),
            Kid::Element(element) if raw || !element.hidden() => {
                if element.tag == "br" {
                    out.push('\n');
                } else {
                    out.push_str(&text_of(element, raw));
                }
            }
            Kid::Element(_) => {}
        }
    }
    out
}

fn input_text(node: &Node) -> String {
    match node.attr("type").unwrap_or("text").to_lowercase().as_str() {
        "hidden" => String::new(),
        "submit" | "button" => format!(" {} ", node.attr("value").unwrap_or_default()),
        _ => ["aria-label", "placeholder"]
            .iter()
            .find_map(|name| node.attr(name).filter(|value| !value.is_empty()))
            .map_or_else(String::new, |name| format!(" (Field: {name}) ")),
    }
}

/// Page text as Markdown: no tags, and no literal fence that opens a code block.
fn plain_text(text: &str, lines: Lines) -> String {
    let mut collapsed = String::with_capacity(text.len());
    let mut in_space = false;
    for c in text.chars() {
        let space = c.is_whitespace() && (lines == Lines::Join || c != '\n');
        if !space {
            collapsed.push(c);
        } else if !in_space {
            collapsed.push(' ');
        }
        in_space = space;
    }
    escape_fences(&collapsed.replace('<', "\\<"))
}

fn escape_fences(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['`', '~']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let mark = if rest.starts_with('`') { '`' } else { '~' };
        let run = rest.len() - rest.trim_start_matches(mark).len();
        for _ in 0..run {
            if run >= 3 {
                out.push('\\');
            }
            out.push(mark);
        }
        rest = &rest[run..];
    }
    out.push_str(rest);
    out
}

/// Inline Markdown for `kids`, with a space between adjacent elements (which
/// are laid out by CSS only).
fn inline<'a>(kids: impl IntoIterator<Item = &'a Kid>, base: &str, lines: Lines) -> String {
    let mut out = String::new();
    let mut after_element = false;
    for kid in kids {
        match kid {
            Kid::Text(text) => {
                out.push_str(&plain_text(text, lines));
                after_element = false;
            }
            Kid::Element(element) => {
                if after_element {
                    out.push(' ');
                }
                after_element = true;
                if !element.hidden() {
                    out.push_str(&inline_element(element, base, lines));
                }
            }
        }
    }
    out
}

fn inline_element(node: &Node, base: &str, lines: Lines) -> String {
    match node.tag.as_str() {
        "br" => "\n".to_string(),
        "input" => input_text(node),
        "option" => format!(" {};", collapse(&text_of(node, false))),
        "img" => image(node, base),
        "code" | "kbd" | "samp" => code_span(node),
        _ if node.is_block() => format!("\n\n{}\n\n", blocks(node, base)),
        _ => {
            let body = inline(&node.kids, base, lines);
            let lead = body.starts_with(char::is_whitespace);
            let tail = body.ends_with(char::is_whitespace);
            format!(
                "{}{}{}",
                if lead { " " } else { "" },
                decorate(node, body.trim(), base),
                if tail { " " } else { "" }
            )
        }
    }
}

fn image(node: &Node, base: &str) -> String {
    match (node.attr("alt"), node.attr("src")) {
        (Some(alt), Some(src)) if !alt.is_empty() && !src.is_empty() => {
            format!(
                "![{}]({})",
                label(alt).replace('<', "\\<"),
                url::join(base, src)
            )
        }
        _ => String::new(),
    }
}

fn code_span(node: &Node) -> String {
    let text = text_of(node, false);
    let code = text.trim();
    if code.is_empty() {
        return String::new();
    }
    let fence = if code.contains('`') { "``" } else { "`" };
    format!("{fence}{code}{fence}")
}

/// The href of a link that leads somewhere.
fn target(node: &Node) -> Option<&str> {
    node.attr("href").filter(|href| {
        !href.is_empty() && !href.starts_with('#') && !href.starts_with("javascript:")
    })
}

/// Wrap inline text in the Markdown for its element.
fn decorate(node: &Node, core: &str, base: &str) -> String {
    if core.is_empty() {
        return String::new();
    }
    // md-book renders landing-page links as <sl-button href>.
    if matches!(node.tag.as_str(), "a" | "sl-button") {
        if let Some(href) = target(node) {
            return format!("[{}]({})", collapse(core), url::join(base, href));
        }
    }
    let mark = match node.tag.as_str() {
        "strong" | "b" => "**",
        "em" | "i" => "*",
        _ => "",
    };
    format!("{mark}{core}{mark}")
}

fn tidy(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').map(str::trim).collect();
    lines.join("\n").trim().to_string()
}

fn is_inline(kid: &Kid) -> bool {
    match kid {
        Kid::Text(_) => true,
        Kid::Element(node) => !node.hidden() && !node.walk().iter().any(|n| n.is_block()),
    }
}

/// Render a block-level node's children as Markdown blocks.
pub(crate) fn blocks(node: &Node, base: &str) -> String {
    let mut out = Vec::new();
    let mut run: Vec<&Kid> = Vec::new();
    for kid in &node.kids {
        if is_inline(kid) {
            run.push(kid);
            continue;
        }
        if !run.is_empty() {
            out.push(tidy(&inline(run.drain(..), base, Lines::Join)));
        }
        if let Kid::Element(element) = kid {
            if !element.hidden() {
                out.push(block(element, base));
            }
        }
    }
    if !run.is_empty() {
        out.push(tidy(&inline(run, base, Lines::Join)));
    }
    out.retain(|part| !part.is_empty());
    out.join("\n\n")
}

fn heading_level(tag: &str) -> Option<usize> {
    match tag.as_bytes() {
        [b'h', level @ b'1'..=b'6'] => Some(usize::from(level - b'0')),
        _ => None,
    }
}

/// Whether paragraph text is a pipe table that was never rendered.
fn is_pipe_table(text: &str) -> bool {
    let text = text.trim_start();
    let Some((_, rest)) = text.split_once('\n') else {
        return false;
    };
    let Some(rule) = rest.trim_start_matches([' ', '\t']).strip_prefix('|') else {
        return false;
    };
    let end = rule
        .find(|c: char| !" \t:|-".contains(c))
        .unwrap_or(rule.len());
    text.starts_with('|') && rule[..end].contains("---")
}

/// Render one block-level element.
fn block(node: &Node, base: &str) -> String {
    if let Some(level) = heading_level(&node.tag) {
        let text = collapse(&inline(&node.kids, base, Lines::Join));
        return if text.is_empty() {
            text
        } else {
            format!("{} {text}", "#".repeat(level))
        };
    }
    if node.tag == "p" && is_pipe_table(&text_of(node, false)) {
        // md-book leaves pipe tables as paragraph text; keep the row breaks.
        return tidy(&inline(&node.kids, base, Lines::Keep));
    }
    if node.tag == "a" {
        if let Some(href) = target(node) {
            return card_link(node, href, base);
        }
    }
    match node.tag.as_str() {
        "pre" => code_block(node),
        "ul" | "ol" => item_list(node, base),
        "table" => table(node, base),
        "blockquote" => quotation(node, base),
        "hr" => "---".to_string(),
        _ => blocks(node, base),
    }
}

/// The text of a heading line that does not already hold a link.
fn unlinked_heading(line: &str) -> Option<(&str, &str)> {
    let level = line.len() - line.trim_start_matches('#').len();
    if !(1..=6).contains(&level) {
        return None;
    }
    let text = line[level..].strip_prefix(' ')?;
    (!text.is_empty() && !text.contains("](")).then(|| (&line[..=level], text))
}

/// A card link wrapping headings and paragraphs: keep its target.
fn card_link(node: &Node, href: &str, base: &str) -> String {
    let body = blocks(node, base);
    if body.is_empty() {
        return body;
    }
    let url = url::join(base, href);
    let mut lines: Vec<String> = body.split('\n').map(str::to_string).collect();
    for line in &mut lines {
        if let Some((hashes, text)) = unlinked_heading(line) {
            *line = format!("{hashes}[{}]({url})", label(text));
            return lines.join("\n");
        }
    }
    format!("{body}\n\n<{url}>")
}

/// The language named by the first `language-x` class or attribute.
fn language(names: &str) -> &str {
    names
        .match_indices("language-")
        .map(|(at, mark)| {
            let rest = &names[at + mark.len()..];
            let end = rest
                .find(|c: char| !(c.is_alphanumeric() || "_+-".contains(c)))
                .unwrap_or(rest.len());
            &rest[..end]
        })
        .find(|name| !name.is_empty())
        .unwrap_or_default()
}

fn code_block(node: &Node) -> String {
    let text = text_of(node, false);
    let code = text.trim_matches('\n');
    let names: Vec<String> = node
        .walk()
        .iter()
        .map(|n| {
            format!(
                "{} {}",
                n.attr("class").unwrap_or_default(),
                n.attr("data-lang").unwrap_or_default()
            )
        })
        .collect();
    let names = names.join(" ");
    let fence = if code.contains("```") { "~~~" } else { "```" };
    format!("{fence}{}\n{code}\n{fence}", language(&names))
}

fn item_list(node: &Node, base: &str) -> String {
    let mut items = Vec::new();
    let entries = node.elements().filter(|kid| kid.tag == "li");
    for (at, entry) in entries.enumerate() {
        let marker = if node.tag == "ol" {
            format!("{}. ", at + 1)
        } else {
            "- ".to_string()
        };
        let body = blocks(entry, base).replace("\n\n", "\n");
        if !body.is_empty() {
            let indent = format!("\n{}", " ".repeat(marker.len()));
            items.push(format!("{marker}{}", body.replace('\n', &indent)));
        }
    }
    items.join("\n")
}

fn cell_text(cell: &Node, base: &str) -> String {
    let mut text = collapse(&inline(&cell.kids, base, Lines::Join));
    if text.is_empty() {
        let nodes = cell.walk();
        let words: Vec<&str> = ICON_WORDS
            .iter()
            .filter(|(icon, _)| nodes.iter().any(|n| n.classes().any(|c| c == *icon)))
            .map(|(_, word)| *word)
            .collect();
        text = words.join(" ");
    }
    text.replace('|', "\\|")
}

fn table(node: &Node, base: &str) -> String {
    let mut rows: Vec<Vec<String>> = node
        .walk()
        .iter()
        .filter(|n| n.tag == "tr")
        .map(|row| {
            row.elements()
                .filter(|cell| matches!(cell.tag.as_str(), "td" | "th"))
                .map(|cell| cell_text(cell, base))
                .collect()
        })
        .filter(|row: &Vec<String>| !row.is_empty())
        .collect();
    let Some(width) = rows.iter().map(Vec::len).max() else {
        return String::new();
    };
    for row in &mut rows {
        row.resize(width, String::new());
    }
    rows.insert(1, vec!["---".to_string(); width]);
    let lines: Vec<String> = rows
        .iter()
        .map(|row| format!("| {} |", row.join(" | ")))
        .collect();
    lines.join("\n")
}

fn quotation(node: &Node, base: &str) -> String {
    let body = blocks(node, base);
    if body.is_empty() {
        return body;
    }
    let lines: Vec<String> = body
        .split('\n')
        .map(|line| {
            if line.is_empty() {
                ">".to_string()
            } else {
                format!("> {line}")
            }
        })
        .collect();
    lines.join("\n")
}

/// Text safe to use inside a Markdown link label.
pub(crate) fn label(text: &str) -> String {
    text.replace('[', "(").replace(']', ")")
}
