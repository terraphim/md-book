//! Verifies the Markdown versions and `llms.txt` against the built pages.

use super::build::BEGIN;
use super::html::{Kid, Node};
use super::markdown::collapse;
use super::scan::{self, letters, words};
use super::site::{self, Page};
use super::url;
use anyhow::{Context, Result};
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::Path;

/// A known broken link: the Markdown file and the destination.
pub(crate) type Known = BTreeSet<(String, String)>;

/// What to verify.
pub(crate) struct Options<'a> {
    pub site: &'a Path,
    pub base: &'a str,
    pub excludes: &'a [String],
    pub authored: &'a [String],
    pub external: &'a [String],
    pub aggregate: &'a [String],
    pub known: Known,
}

/// Page words, extracted without the Markdown renderer.
fn visible_words(tree: &Node) -> BTreeSet<String> {
    fn visit(node: &Node, out: &mut String) {
        for kid in &node.kids {
            match kid {
                Kid::Text(text) => out.push_str(text),
                Kid::Element(element) if !element.hidden() => {
                    visit(element, out);
                    out.push(' ');
                }
                Kid::Element(_) => {}
            }
        }
    }
    let mut out = String::new();
    visit(site::content_root(tree), &mut out);
    words(&out)
}

/// Page text split at block boundaries, extracted without the Markdown renderer.
fn text_blocks(tree: &Node) -> Vec<String> {
    fn visit(node: &Node, out: &mut Vec<String>, run: &mut String) {
        for kid in &node.kids {
            match kid {
                Kid::Text(text) => run.push_str(text),
                Kid::Element(element) if !element.hidden() => {
                    if element.is_block() {
                        out.push(std::mem::take(run));
                    }
                    visit(element, out, run);
                    if element.is_block() {
                        out.push(std::mem::take(run));
                    }
                }
                Kid::Element(_) => {}
            }
        }
    }
    let (mut out, mut run) = (Vec::new(), String::new());
    visit(site::content_root(tree), &mut out, &mut run);
    out.push(run);
    out
}

/// The first block of page text that the Markdown lacks or has out of order.
fn missing_block(tree: &Node, markdown: &str) -> Option<String> {
    let have = letters(markdown);
    let mut start = 0;
    for text in text_blocks(tree) {
        let want = letters(&text);
        match have[start..].find(&want) {
            Some(at) => start += at + want.len(),
            None => return Some(collapse(&text).chars().take(60).collect()),
        }
    }
    None
}

/// Record one line under an H2; return an error if it is not a link item.
fn section_item(
    line: &str,
    current: &mut (String, usize),
    links: &mut BTreeSet<String>,
) -> Option<String> {
    if line.trim() == BEGIN {
        return None;
    }
    if let Some(link) = scan::link_item(line) {
        current.1 += 1;
        links.insert(link);
        return None;
    }
    let start: String = line.trim().chars().take(60).collect();
    Some(format!(
        "llms.txt: section '{}' has a line that is not a link item: {start}",
        current.0
    ))
}

/// Errors, and the links listed under an H2, of an `llms.txt` document.
fn parse_llms(text: &str) -> (Vec<String>, BTreeSet<String>) {
    let mut links = BTreeSet::new();
    let lines: Vec<&str> = text
        .trim_start_matches('\u{feff}')
        .trim()
        .split('\n')
        .filter(|line| !line.trim().is_empty())
        .collect();
    let Some(first) = lines.first() else {
        return (vec!["llms.txt: missing or empty".to_string()], links);
    };
    let mut errors = Vec::new();
    let mut report = |message: &str| errors.push(message.to_string());
    if !first.starts_with("# ") {
        report("llms.txt: first line is not an H1 title");
    }
    let summarised = lines.get(1).is_some_and(|line| {
        line.starts_with('>') && !line.trim_start_matches(['>', ' ']).trim().is_empty()
    });
    if !summarised {
        report("llms.txt: no blockquote summary after the title");
    }
    let prose = scan::prose(text);
    if prose.split('\n').filter(|l| l.starts_with("# ")).count() > 1 {
        report("llms.txt: more than one H1");
    }
    // Sections and their link counts, in the order they first appear.
    let mut sections: Vec<(String, usize)> = Vec::new();
    let mut current = None;
    for line in &lines[1..] {
        if let Some(name) = line.strip_prefix("## ") {
            let at = sections.iter().position(|(section, _)| section == name);
            current = Some(at.unwrap_or_else(|| {
                sections.push((name.to_string(), 0));
                sections.len() - 1
            }));
        } else if let Some(at) = current {
            errors.extend(section_item(line, &mut sections[at], &mut links));
        }
    }
    if scan::has_html_tag(&prose.replace(BEGIN, "")) {
        errors.push("llms.txt: contains HTML".to_string());
    }
    if sections.is_empty() {
        errors.push("llms.txt: no H2 section".to_string());
    }
    errors.extend(
        sections
            .iter()
            .filter(|(_, count)| *count == 0)
            .map(|(name, _)| format!("llms.txt: section '{name}' has no link list")),
    );
    (errors, links)
}

/// The files that could serve a site-relative path, as a directory or a page.
fn candidates(rel: &str, page: String) -> [String; 3] {
    let index = format!("{}/index.html", rel.trim_end_matches('/'));
    [
        rel.to_string(),
        index.trim_start_matches('/').to_string(),
        page,
    ]
}

/// Resolves same-site links against the built directory.
struct Links<'a> {
    site: &'a Path,
    base: &'a str,
    external: &'a [String],
    redirects: HashSet<String>,
}

impl<'a> Links<'a> {
    fn new(options: &Options<'a>) -> Result<Self> {
        let path = options.site.join("_redirects");
        let text = if path.is_file() {
            site::read_text(&path)?
        } else {
            String::new()
        };
        let redirects = text
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| line.split_whitespace().next())
            .map(|source| source.trim_end_matches('/').to_string())
            .collect();
        Ok(Self {
            site: options.site,
            base: options.base,
            external: options.external,
            redirects,
        })
    }

    /// Whether a same-site URL is served by a file in the built directory.
    fn resolves(&self, address: &str) -> bool {
        let path = url::unquote(&url::split(address).path);
        let under = scan::relative_path(self.base, address);
        let named = under
            .as_deref()
            .unwrap_or_else(|| path.trim_start_matches('/'));
        if site::matches_any(self.external, named)
            || self.redirects.contains(path.trim_end_matches('/'))
        {
            return true;
        }
        // Outside the deployment prefix, the built directory serves nothing.
        let Some(rel) = under else {
            return false;
        };
        let page = format!("{}.html", rel.trim_end_matches('/'));
        candidates(&rel, page)
            .iter()
            .any(|c| self.site.join(c).is_file())
    }

    fn broken(&self, link: &str, parent: &str) -> bool {
        let address = url::join(parent, link);
        let parts = url::split(&address);
        matches!(parts.scheme.as_str(), "http" | "https")
            && parts.netloc == url::split(self.base).netloc
            && !self.resolves(&address)
    }
}

/// Site-relative paths of the same-host links.
fn local_paths(base: &str, links: &BTreeSet<String>) -> HashSet<String> {
    let host = url::split(base).netloc;
    links
        .iter()
        .map(|link| url::join(base, link))
        .filter(|address| url::split(address).netloc == host)
        .filter_map(|address| scan::relative_path(base, &address))
        .collect()
}

/// Site-relative paths of the same-host links listed under an H2 of an
/// `llms.txt`. `build` and `check` share this, so what one counts as listed
/// the other does too.
pub(crate) fn listed_paths(base: &str, llms: &str) -> HashSet<String> {
    local_paths(base, &parse_llms(llms).1)
}

/// Why this Markdown is not a version of the page.
fn markdown_error(body: &str, tree: &Node, authored: bool) -> Option<String> {
    let has_content = body.split('\n').any(|line| {
        !line.starts_with('#') && !line.starts_with("Source:") && !line.trim().is_empty()
    });
    let want = visible_words(tree);
    let have = words(body);
    // A page that consists of headings only is not empty.
    if body.trim().is_empty() || (!has_content && !want.is_subset(&have)) {
        return Some("empty".to_string());
    }
    if scan::has_html_tag(&scan::prose(body)) {
        return Some("is HTML, not Markdown".to_string());
    }
    // At least four in five of the page's words.
    if want.intersection(&have).count() * 5 < want.len() * 4 {
        return Some("does not correspond to its page".to_string());
    }
    // Generated Markdown must be complete; hand-written Markdown may reword.
    if authored {
        return None;
    }
    missing_block(tree, body).map(|lost| format!("incomplete, page text missing: '{lost}'"))
}

fn page_errors(options: &Options, page: &Page, links: &Links) -> Result<Vec<String>> {
    let md_rel = &page.md_rel;
    let path = options.site.join(md_rel);
    if !path.is_file() {
        let url = if page.url.is_empty() { "/" } else { &page.url };
        return Ok(vec![format!("{url}: no Markdown version ({md_rel})")]);
    }
    let body = site::read_text(&path)?;
    let authored = site::is_authored(page, options.authored);
    let mut errors: Vec<String> = markdown_error(&body, &page.tree, authored)
        .map(|problem| format!("{md_rel}: {problem}"))
        .into_iter()
        .collect();
    // An aggregate page repeats other pages, each of which has its links checked.
    if !site::matches_any(options.aggregate, &page.rel) {
        // Relative links resolve from the Markdown file, not the HTML page.
        let md_url = url::join(options.base, &url::quote(md_rel));
        errors.extend(
            scan::targets(&body)
                .iter()
                .filter(|link| links.broken(link, &md_url))
                .map(|link| format!("{md_rel}: broken link {link}")),
        );
    }
    Ok(errors)
}

/// The `<loc>` values of a sitemap.
fn locations(xml: &str) -> impl Iterator<Item = &str> {
    xml.split("<loc>").skip(1).filter_map(|after| {
        after
            .trim_start()
            .split(|c: char| c == '<' || c.is_whitespace())
            .next()
            .filter(|loc| !loc.is_empty())
    })
}

/// Every sitemap entry must be a page we checked (or a deliberate skip).
fn sitemap_errors(site: &Path, base: &str, urls: &BTreeSet<String>) -> Result<Vec<String>> {
    let mut sitemaps = Vec::new();
    if site.is_dir() {
        for entry in
            fs::read_dir(site).with_context(|| format!("Failed to read {}", site.display()))?
        {
            let entry = entry?;
            if site::glob("sitemap*.xml", &entry.file_name().to_string_lossy()) {
                sitemaps.push(entry.path());
            }
        }
    }
    sitemaps.sort();
    let mut errors = Vec::new();
    for sitemap in sitemaps {
        for loc in locations(&site::read_text(&sitemap)?) {
            let built = scan::relative_path(base, loc).is_some_and(|rel| {
                rel.ends_with(".xml")
                    || urls.contains(&rel)
                    || candidates(&rel, format!("{rel}.html"))
                        .iter()
                        .any(|c| site.join(c).is_file())
            });
            if !built {
                errors.push(format!("sitemap: {loc} has no built page"));
            }
        }
    }
    Ok(errors)
}

/// Read a ratchet file of `page<TAB>link` pairs.
pub(crate) fn known_pairs(path: &Path) -> Result<Known> {
    site::read_text(path)?
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            line.split_once('\t')
                .map(|(page, link)| (page.to_string(), link.to_string()))
                .with_context(|| format!("{}: line without a tab: {line}", path.display()))
        })
        .collect()
}

/// Ratchet for broken links that predate the check: listed ones are tolerated,
/// new ones fail, and an entry that no longer matches must be removed.
fn ratchet(errors: Vec<String>, known: &Known) -> Vec<String> {
    let listed: BTreeSet<String> = known
        .iter()
        .map(|(page, link)| format!("{page}: broken link {link}"))
        .collect();
    let found: HashSet<&String> = errors.iter().collect();
    let stale: Vec<String> = listed
        .iter()
        .filter(|entry| !found.contains(entry))
        .map(|entry| format!("known-broken list: remove stale entry ({entry})"))
        .collect();
    errors
        .into_iter()
        .filter(|error| !listed.contains(error))
        .chain(stale)
        .collect()
}

/// Verify the site; returns the page count and every problem found.
pub(crate) fn check(options: &Options) -> Result<(usize, Vec<String>)> {
    let llms = options.site.join("llms.txt");
    let text = if llms.is_file() {
        site::read_text(&llms)?
    } else {
        String::new()
    };
    let mut errors = parse_llms(&text).0;
    let links = Links::new(options)?;
    errors.extend(
        scan::targets(&text)
            .iter()
            .filter(|link| links.broken(link, options.base))
            .map(|link| format!("llms.txt: broken link {link}")),
    );
    let local = listed_paths(options.base, &text);
    let pages = site::pages(options.site, options.excludes)?;
    for page in &pages {
        errors.extend(page_errors(options, page, &links)?);
        if options.site.join(&page.md_rel).is_file() && !local.contains(&page.md_rel) {
            errors.push(format!("llms.txt: {} is not linked", page.md_rel));
        }
    }
    if pages.is_empty() {
        errors.push("no HTML pages found; wrong SITE_DIR?".to_string());
    }
    let current = pages.iter().map(|page| page.md_rel.as_str()).collect();
    for path in site::orphaned_markdown(options.site, &current)? {
        errors.push(format!(
            "{}: orphaned Markdown, no page has this version",
            site::relative(options.site, &path)
        ));
    }
    let urls = pages.iter().map(|page| page.url.clone()).collect();
    errors.extend(sitemap_errors(options.site, options.base, &urls)?);
    if !options.known.is_empty() {
        errors = ratchet(errors, &options.known);
    }
    Ok((pages.len(), errors))
}
