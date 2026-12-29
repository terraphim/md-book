//! The built directory: which files are pages and where their Markdown lives.

use super::html::{self, Node};
use super::markdown::{collapse, text_of};
use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// A built HTML page that needs a Markdown version.
pub(crate) struct Page {
    /// The HTML file, relative to the site.
    pub rel: String,
    /// The Markdown file, relative to the site.
    pub md_rel: String,
    /// The path the page is served at, relative to the base URL.
    pub url: String,
    pub tree: Node,
}

/// Shell-style matching where `*` also matches `/`.
pub(crate) fn glob(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    let (mut p, mut n) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        if pattern.get(p) == Some(&'*') {
            star = Some((p, n));
            p += 1;
        } else if let Some(used) = glob_one(&pattern[p..], name[n]) {
            p += used;
            n += 1;
        } else if let Some((at, matched)) = star {
            star = Some((at, matched + 1));
            p = at + 1;
            n = matched + 1;
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

/// Match one character, returning how much of the pattern it used.
fn glob_one(pattern: &[char], c: char) -> Option<usize> {
    match pattern.first()? {
        '?' => Some(1),
        '[' => {
            let negated = pattern.get(1) == Some(&'!');
            let start = if negated { 2 } else { 1 };
            // A `]` straight after the opening bracket is a member.
            let members = pattern.get(start + 1..).unwrap_or_default();
            let Some(length) = members.iter().position(|x| *x == ']') else {
                return (c == '[').then_some(1);
            };
            let set = &pattern[start..start + 1 + length];
            let mut found = false;
            let mut at = 0;
            while at < set.len() {
                if at + 2 < set.len() && set[at + 1] == '-' {
                    found |= (set[at]..=set[at + 2]).contains(&c);
                    at += 3;
                } else {
                    found |= set[at] == c;
                    at += 1;
                }
            }
            (found != negated).then_some(start + set.len() + 1)
        }
        &literal => (literal == c).then_some(1),
    }
}

pub(crate) fn matches_any(patterns: &[String], name: &str) -> bool {
    patterns.iter().any(|pattern| glob(pattern, name))
}

/// Read a file we are about to verify or edit; it must be UTF-8.
pub(crate) fn read_text(path: &Path) -> Result<String> {
    let text =
        fs::read_to_string(path).with_context(|| format!("Failed to read {}", path.display()))?;
    Ok(text.replace("\r\n", "\n"))
}

fn read_lossy(path: &Path) -> Result<String> {
    let bytes = fs::read(path).with_context(|| format!("Failed to read {}", path.display()))?;
    Ok(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"))
}

pub(crate) fn relative(site: &Path, path: &Path) -> String {
    let parts: Vec<_> = path
        .strip_prefix(site)
        .unwrap_or(path)
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect();
    parts.join("/")
}

/// Every file under the site with this extension, in path order.
fn files(site: &Path, extension: &str) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    if !site.is_dir() {
        return Ok(found);
    }
    for entry in WalkDir::new(site) {
        let path = entry?.into_path();
        if path.extension().is_some_and(|x| x == extension) && path.is_file() {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

/// Whether the page only sends the reader elsewhere.
fn is_redirect(tree: &Node) -> bool {
    tree.walk().iter().any(|node| {
        node.tag == "meta"
            && node
                .attr("http-equiv")
                .is_some_and(|value| value.eq_ignore_ascii_case("refresh"))
            && is_immediate(node.attr("content").unwrap_or_default())
    })
}

/// Whether a refresh `content` is `0`-`5` seconds followed by a URL.
fn is_immediate(content: &str) -> bool {
    let content = content.trim_start().to_ascii_lowercase();
    content
        .strip_prefix(|c: char| ('0'..='5').contains(&c))
        .and_then(|rest| rest.trim_start().strip_prefix(';'))
        .is_some_and(|rest| rest.trim_start().starts_with("url="))
}

/// Every content page of the site.
pub(crate) fn pages(site: &Path, excludes: &[String]) -> Result<Vec<Page>> {
    let mut found = Vec::new();
    for path in files(site, "html")? {
        let rel = relative(site, &path);
        let name = path.file_name().unwrap_or_default();
        if name == "404.html" || rel.starts_with("404/") || matches_any(excludes, &rel) {
            continue;
        }
        let tree = html::parse(&read_lossy(&path)?);
        if is_redirect(&tree) {
            continue;
        }
        let url = match rel.strip_suffix("index.html") {
            Some(directory) if name == "index.html" => directory.to_string(),
            _ => rel.clone(),
        };
        let bare = url.trim_end_matches('/');
        let sibling = format!("{bare}.md");
        let shipped = url.ends_with('/')
            && site.join(&sibling).is_file()
            && !site.join(format!("{bare}.html")).is_file();
        let md_rel = if shipped {
            sibling
        } else {
            default_markdown(&rel)
        };
        found.push(Page {
            rel,
            md_rel,
            url,
            tree,
        });
    }
    Ok(found)
}

fn default_markdown(rel: &str) -> String {
    format!("{}.md", rel.strip_suffix(".html").unwrap_or(rel))
}

/// Whether the page's Markdown is hand-written rather than generated.
pub(crate) fn is_authored(page: &Page, authored: &[String]) -> bool {
    page.md_rel != default_markdown(&page.rel) || matches_any(authored, &page.rel)
}

/// The page's title and description, safe to put in Markdown.
pub(crate) fn meta(page: &Page) -> (String, String) {
    let nodes = page.tree.walk();
    let title = nodes
        .iter()
        .find(|n| n.tag == "title")
        .map(|n| collapse(&text_of(n, true)))
        .unwrap_or_default();
    let description = nodes
        .iter()
        .find(|n| n.tag == "meta" && n.attr("name") == Some("description"))
        .and_then(|n| n.attr("content"))
        .unwrap_or_default();
    let title = [title.as_str(), page.url.as_str()]
        .into_iter()
        .find(|text| !text.is_empty())
        .unwrap_or("Home");
    (
        title.replace('<', "\\<"),
        collapse(description).replace('<', "\\<"),
    )
}

/// The element that holds the page content.
pub(crate) fn content_root(tree: &Node) -> &Node {
    let nodes = tree.walk();
    for tag in ["main", "body"] {
        let found: Vec<_> = nodes.iter().filter(|n| n.tag == tag).collect();
        if let [only] = found[..] {
            return only;
        }
    }
    tree
}

/// Generated Markdown (it ends in a Source line) whose page no longer exists.
pub(crate) fn stale_markdown(
    site: &Path,
    base: &str,
    current: &std::collections::BTreeSet<&str>,
) -> Result<Vec<PathBuf>> {
    let mark = format!("Source: {base}");
    let mut stale = Vec::new();
    for path in files(site, "md")? {
        if current.contains(relative(site, &path).as_str()) {
            continue;
        }
        let text = read_lossy(&path)?;
        let generated = text
            .trim_end()
            .rsplit_once('\n')
            .and_then(|(_, last)| last.strip_prefix(&mark))
            .is_some_and(|rest| !rest.contains(char::is_whitespace));
        if generated {
            stale.push(path);
        }
    }
    Ok(stale)
}
