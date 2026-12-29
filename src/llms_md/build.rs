//! Writes the Markdown versions and `llms.txt`.

use super::markdown::{blocks, label};
use super::site::{self, Page};
use super::url;
use anyhow::{Context, Result};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

pub(crate) const BEGIN: &str = "<!-- llms-md: generated page list -->";

/// What to generate.
pub(crate) struct Options<'a> {
    pub site: &'a Path,
    pub base: &'a str,
    pub title: &'a str,
    pub summary: &'a str,
    pub excludes: &'a [String],
    pub authored: &'a [String],
}

fn write(path: &Path, text: &str) -> Result<()> {
    fs::write(path, text).with_context(|| format!("Failed to write {}", path.display()))
}

fn write_markdown(options: &Options, page: &Page) -> Result<()> {
    let target = options.site.join(&page.md_rel);
    // Hand-written Markdown (--authored, or a shipped sibling) is only linked.
    if target.is_file() && site::is_authored(page, options.authored) {
        return Ok(());
    }
    let page_url = url::join(options.base, &url::quote(&page.url));
    let mut body = blocks(site::content_root(&page.tree), &page_url);
    if !body.split('\n').any(|line| line.starts_with("# ")) {
        body = format!("# {}\n\n{body}", site::meta(page).0);
    }
    write(&target, &format!("{}\n\nSource: {page_url}\n", body.trim()))
}

/// Capitalise the first letter of every word.
fn title_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_word = false;
    for c in text.chars() {
        if in_word {
            out.extend(c.to_lowercase());
        } else {
            out.extend(c.to_uppercase());
        }
        in_word = c.is_lowercase() || c.is_uppercase();
    }
    out
}

/// `llms.txt` list items by section, leaving out links the intro already has.
fn page_sections(base: &str, found: &[Page], head: &str) -> Vec<(String, Vec<String>)> {
    let first = |url: &str| url.split('/').next().unwrap_or_default().to_string();
    let tops: BTreeSet<String> = found
        .iter()
        .filter(|page| page.url.trim_end_matches('/').contains('/'))
        .map(|page| first(&page.url))
        .collect();
    let mut sections: Vec<(String, Vec<String>)> = Vec::new();
    for page in found {
        let link = url::join(base, &url::quote(&page.md_rel));
        if head.contains(&format!("]({link})")) {
            continue;
        }
        let (title, description) = site::meta(page);
        let top = first(&page.url);
        let name = if tops.contains(&top) {
            title_case(&top.replace('-', " "))
        } else {
            "Pages".to_string()
        };
        let mut item = format!("- [{}]({link})", label(&title));
        if !description.is_empty() {
            item = format!("{item}: {description}");
        }
        match sections.iter_mut().find(|(section, _)| *section == name) {
            Some((_, items)) => items.push(item),
            None => sections.push((name, vec![item])),
        }
    }
    sections
}

/// Generate every Markdown version and `llms.txt`; returns the page count.
pub(crate) fn build(options: &Options) -> Result<usize> {
    let found = site::pages(options.site, options.excludes)?;
    let current: BTreeSet<&str> = found.iter().map(|page| page.md_rel.as_str()).collect();
    for path in site::stale_markdown(options.site, options.base, &current)? {
        fs::remove_file(&path).with_context(|| format!("Failed to remove {}", path.display()))?;
    }
    let llms = options.site.join("llms.txt");
    // A hand-written llms.txt is kept; the generated list is appended below it.
    let existing = if llms.exists() {
        site::read_text(&llms)?
    } else {
        String::new()
    };
    let mut head = existing
        .split(BEGIN)
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_string();
    for page in &found {
        write_markdown(options, page)?;
    }
    let mut sections = page_sections(options.base, &found, &head);
    if head.is_empty() {
        head = format!("# {}\n\n> {}", options.title, options.summary);
    }
    sections.sort_by(|(a, _), (b, _)| (a != "Pages", a).cmp(&(b != "Pages", b)));
    let body: Vec<String> = sections
        .iter()
        .map(|(name, items)| format!("## {name}\n\n{}", items.join("\n")))
        .collect();
    write(
        &llms,
        &format!("{head}\n\n{BEGIN}\n\n{}\n", body.join("\n\n")),
    )?;
    Ok(found.len())
}
