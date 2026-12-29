use super::check::{check, known_pairs, Known, Options};
use super::{run, Command};
use clap::Parser;
use std::fs;
use std::path::Path;
use tempfile::TempDir;

const BASE: &str = "https://example.test/";
const SOURCE: &str = "Knowledge graphs for engineers with automata. first item second item \
                      fn main Name Value alpha beta\n";

fn page(title: &str) -> String {
    format!(
        r#"<!doctype html><html><head><title>{title}</title>
<meta name="description" content="About {title}"></head><body>
<nav><a href="/">Home</a></nav><main><h1>{title}</h1>
<p>Knowledge graphs for <a href="/docs/">engineers</a> with <code>automata</code>.</p>
<ul><li>first item<li>second item</ul><pre><code class="language-rust">fn main() {{}}</code></pre>
<table><tr><th>Name</th><th>Value</th></tr><tr><td>alpha</td><td>beta</td></tr></table>
</main></body></html>"#
    )
}

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

/// Run a command line as `md-book llms-md` would; `true` means it succeeded.
fn cli(args: &[&str]) -> bool {
    let parsed = Cli::try_parse_from(std::iter::once("llms-md").chain(args.iter().copied()))
        .expect("arguments parse");
    run(&parsed.command).expect("command runs")
}

struct Site {
    dir: TempDir,
}

impl Site {
    fn new() -> Self {
        let site = Site {
            dir: tempfile::tempdir().unwrap(),
        };
        site.write("index.html", &page("Home"));
        site.write("docs/index.html", &page("Docs"));
        site.write("docs/start.html", &page("Start"));
        site.write("404.html", "<html><body>missing</body></html>");
        site.write(
            "old/index.html",
            r#"<meta http-equiv="refresh" content="0; url=/docs/">"#,
        );
        site
    }

    /// The fixture, plus one page whose `<main>` is `content`.
    fn with(rel: &str, content: &str) -> Self {
        let site = Self::new();
        site.write(
            rel,
            &format!("<html><body><main>{content}</main></body></html>"),
        );
        site
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn arg(&self) -> &str {
        self.path().to_str().unwrap()
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.path().join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.path().join(rel)).unwrap()
    }

    fn exists(&self, rel: &str) -> bool {
        self.path().join(rel).exists()
    }

    fn remove(&self, rel: &str) {
        fs::remove_file(self.path().join(rel)).unwrap();
    }

    fn build_with(&self, extra: &[&str]) {
        let mut args = vec![
            "build",
            self.arg(),
            "--base-url",
            BASE,
            "--title",
            "Example",
            "--summary",
            "An example.",
        ];
        args.extend(extra);
        assert!(cli(&args));
    }

    fn build(&self) {
        self.build_with(&[]);
    }

    fn passes(&self, extra: &[&str]) -> bool {
        let mut args = vec!["check", self.arg(), "--base-url", BASE];
        args.extend(extra);
        cli(&args)
    }

    fn check(&self, options: Options) -> Vec<String> {
        check(&Options {
            site: self.path(),
            base: BASE,
            ..options
        })
        .unwrap()
        .1
    }

    fn errors(&self) -> Vec<String> {
        self.check(options())
    }

    fn append(&self, rel: &str, text: &str) {
        self.write(rel, &(self.read(rel) + text));
    }
}

fn options<'a>() -> Options<'a> {
    Options {
        site: Path::new(""),
        base: BASE,
        excludes: &[],
        authored: &[],
        external: &[],
        aggregate: &[],
        known: Known::new(),
    }
}

fn assert_contains(text: &str, part: &str) {
    assert!(text.contains(part), "{part:?} not in {text:?}");
}

const NONE: [&str; 0] = [];

#[test]
fn test_valid_build_passes() {
    let site = Site::new();
    site.build();
    assert_eq!(site.errors(), NONE);
    assert!(site.passes(&[]));
    let md = site.read("docs/start.md");
    for part in [
        "# Start",
        "[engineers](https://example.test/docs/)",
        "`automata`",
        "- first item\n- second item",
        "```rust\nfn main() {}",
        "| alpha | beta |",
    ] {
        assert_contains(&md, part);
    }
    assert!(!md.contains("[Home]"));
    assert!(!site.exists("404.md"));
    assert!(!site.exists("old/index.md"));
}

#[test]
fn test_hidden_panels_and_icon_cells_are_kept() {
    let site = Site::with(
        "tabs/index.html",
        r#"<h1>Tabs</h1><div hidden><a href="/dl/">Linux download</a></div><table>
<tr><th>Local</th><td><i class="fa-solid fa-check" aria-hidden="true"></i></td></tr></table>"#,
    );
    site.write("dl/index.html", &page("Downloads"));
    site.build();
    let md = site.read("tabs/index.md");
    assert_contains(&md, "[Linux download](https://example.test/dl/)");
    assert_contains(&md, "| Local | Yes |");
    assert_eq!(site.errors(), NONE);
}

#[test]
fn test_heading_only_page_is_not_empty() {
    let site = Site::new();
    site.write(
        "embed.html",
        "<html><body><header><h1>Embed example</h1></header><div></div></body></html>",
    );
    site.build();
    assert_eq!(site.errors(), NONE);
}

#[test]
fn test_authored_markdown_is_not_overwritten() {
    let site = Site::new();
    let source = format!("# Start\n\n{SOURCE}");
    site.write("docs/start.md", &source);
    site.build_with(&["--authored", "docs/*.html"]);
    assert_eq!(site.read("docs/start.md"), source);
    assert_eq!(site.errors(), NONE);
}

#[test]
fn test_rebuild_is_idempotent_and_keeps_hand_written_intro() {
    let site = Site::new();
    site.write("llms.txt", "# Mine\n\n> Curated.\n");
    site.build();
    let first = site.read("llms.txt");
    site.build();
    assert_eq!(site.read("llms.txt"), first);
    assert!(first.starts_with("# Mine\n\n> Curated.\n"));
}

#[test]
fn test_links_wrapping_blocks_keep_their_target() {
    let site = Site::with(
        "cards.html",
        r#"<h1>Cards</h1><a class="card" href="/docs/"><span>core</span><h3>Docs card</h3><p>Read it.</p></a>
<a href="/docs/start.html"><div>No heading here</div></a>"#,
    );
    site.build();
    let md = site.read("cards.md");
    assert_contains(&md, "### [Docs card](https://example.test/docs/)");
    assert_contains(
        &md,
        "No heading here\n\n<https://example.test/docs/start.html>",
    );
    assert_eq!(site.errors(), NONE);
}

#[test]
fn test_shipped_sibling_markdown_is_used_and_not_listed_twice() {
    let site = Site::new();
    let source = format!("# Docs\n\n{SOURCE}");
    site.write("docs.md", &source);
    site.write(
        "llms.txt",
        &format!("# Mine\n\n> Curated.\n\n## Posts\n\n- [Docs]({BASE}docs.md)\n"),
    );
    site.build();
    assert_eq!(site.read("docs.md"), source);
    assert!(!site.exists("docs/index.md"));
    assert_eq!(site.read("llms.txt").matches("docs.md").count(), 1);
    assert_eq!(site.errors(), NONE);
    // Its links resolve from where docs.md is served, not from docs/.
    site.write("docs.md", &format!("{source}\n[Start](docs/start.md)\n"));
    assert_eq!(site.errors(), NONE);
    site.write("docs.md", &format!("{source}\n[Start](start.md)\n"));
    assert_eq!(site.errors(), ["docs.md: broken link start.md"]);
    site.remove("docs.md");
    assert!(site
        .errors()
        .contains(&"docs/: no Markdown version (docs/index.md)".to_string()));
}

#[test]
fn test_adjacent_inline_elements_stay_separate_words() {
    let site = Site::with(
        "tags.html",
        r#"<h1>Tags</h1><div><span>Rust</span><span>AI</span></div>
<p><a href="/docs/">One</a><a href="/">Two</a></p>"#,
    );
    site.build();
    let md = site.read("tags.md");
    assert_contains(&md, "Rust AI");
    assert_contains(
        &md,
        "[One](https://example.test/docs/) [Two](https://example.test/)",
    );
}

#[test]
fn test_llms_without_blockquote_or_section_links_fails() {
    let site = Site::new();
    site.build();
    let good = site.read("llms.txt");
    site.write("llms.txt", &good.replace("> An example.\n", ""));
    assert_eq!(
        site.errors(),
        ["llms.txt: no blockquote summary after the title"]
    );
    site.write("llms.txt", &format!("{good}\n## Empty\n"));
    assert_eq!(
        site.errors(),
        ["llms.txt: section 'Empty' has no link list"]
    );
    site.write(
        "llms.txt",
        "# T\n\n> S.\n\n- [Docs](docs/index.md)\n## X\n- [Home](index.md)\n",
    );
    assert!(site
        .errors()
        .contains(&"llms.txt: docs/index.md is not linked".to_string()));
}

#[test]
fn test_html_fragments_fail_but_code_and_literal_brackets_pass() {
    let site = Site::with(
        "tags.html",
        "<h1>Tags</h1><p>Use &lt;div&gt; and <code>&lt;span&gt;</code> here.</p>\
         <pre>&lt;p&gt;x&lt;/p&gt;</pre>",
    );
    site.build();
    assert_eq!(site.errors(), NONE);
    site.append("tags.md", "\n<div>Tags use and here</div>\n");
    assert_eq!(site.errors(), ["tags.md: is HTML, not Markdown"]);
}

#[test]
fn test_broken_link_inside_markdown_fails() {
    let site = Site::with(
        "shot.html",
        r#"<h1>Shot</h1><img src="/a.png" alt="shot"><a href="/docs">ok</a><a href="/api/x">api</a>"#,
    );
    site.build();
    let external = ["api/*".to_string()];
    let errors = || {
        site.check(Options {
            external: &external,
            ..options()
        })
    };
    assert_eq!(
        errors(),
        ["shot.md: broken link https://example.test/a.png"]
    );
    site.write("a.png", "x");
    assert_eq!(errors(), NONE);
}

#[test]
fn test_visible_control_text_is_kept() {
    let site = Site::with(
        "form.html",
        r#"<h1>Claim</h1><form><input placeholder="Your email">
<input type="submit" value="Send it"><button>Claim My Forge</button></form>"#,
    );
    site.build();
    let md = site.read("form.md");
    for part in ["(Field: Your email)", "Send it", "Claim My Forge"] {
        assert_contains(&md, part);
    }
}

#[test]
fn test_md_book_buttons_keep_links_and_drop_pager() {
    let site = Site::new();
    site.write(
        "index.html",
        r#"<html><head><title>Home</title></head><body><main>
<h1>Home</h1><sl-card><h3 slot="header">Guide</h3>
<sl-button href="docs/">Read More</sl-button></sl-card>
<div class="nav-footer"><sl-button href="docs/start.html">Next chapter</sl-button></div>
</main></body></html>"#,
    );
    site.build();
    let md = site.read("index.md");
    assert_contains(&md, "[Read More](https://example.test/docs/)");
    assert!(!md.contains("Next chapter"));
    assert_eq!(site.errors(), NONE);
}

#[test]
fn test_unrendered_pipe_table_keeps_its_rows() {
    let site = Site::new();
    site.write(
        "index.html",
        "<html><head><title>T</title></head><body><main><h1>T</h1>\
         <p>| Name | Value |\n|------|:-----:|\n| <code>a</code> | <strong>b</strong> |</p>\
         </main></body></html>",
    );
    site.build();
    assert_contains(
        &site.read("index.md"),
        "| Name | Value |\n|------|:-----:|\n| `a` | **b** |",
    );
    assert_eq!(site.errors(), NONE);
}

#[test]
fn test_dropping_any_one_paragraph_fails() {
    let site = Site::with(
        "long.html",
        "<h1>Long</h1><p>Knowledge graphs help engineers.</p>\
         <p>Engineers help knowledge graphs.</p><p>Run it <em>to</em>day, un<b>believ</b>able.</p>\
         <p>No.</p><p>Knowledge graphs help engineers.</p>",
    );
    site.build();
    assert_eq!(site.errors(), NONE);
    let good = site.read("long.md");
    let parts: Vec<&str> = good.split("\n\n").collect();
    for index in 1..parts.len() - 1 {
        let mut kept = parts.clone();
        kept.remove(index);
        site.write("long.md", &kept.join("\n\n"));
        assert_eq!(site.errors().len(), 1, "{}", parts[index]);
    }
}

#[test]
fn test_reordered_paragraphs_fail() {
    let site = Site::with(
        "two.html",
        "<h1>Two</h1><p>alpha beta</p><p>gamma delta</p>",
    );
    site.build();
    let swapped = site
        .read("two.md")
        .replace("alpha beta\n\ngamma delta", "gamma delta\n\nalpha beta");
    site.write("two.md", &swapped);
    assert_eq!(
        site.errors(),
        ["two.md: incomplete, page text missing: 'gamma delta'"]
    );
}

#[test]
fn test_raw_html_counterpart_fails() {
    let site = Site::new();
    site.build();
    let words = "Docs Knowledge graphs for engineers with automata first item second item";
    for tag in ["main", "article", "p", "div", "h1"] {
        site.write("docs/index.md", &format!("<{tag}>{words}</{tag}>\n"));
        assert_eq!(
            site.errors(),
            ["docs/index.md: is HTML, not Markdown"],
            "{tag}"
        );
    }
}

#[test]
fn test_known_broken_links_are_tolerated_but_only_shrink() {
    let site = Site::with("old.html", r#"<h1>Old</h1><a href="/gone">gone</a>"#);
    site.build();
    let outside = tempfile::tempdir().unwrap();
    let listed = outside.path().join("known");
    fs::write(
        &listed,
        "# pre-existing\nold.md\thttps://example.test/gone\n",
    )
    .unwrap();
    let args = ["--known-broken", listed.to_str().unwrap()];
    assert!(site.passes(&args));
    site.write(
        "new.html",
        r#"<html><body><main><h1>New</h1><a href="/nope">x</a></main></body></html>"#,
    );
    site.build();
    assert!(!site.passes(&args));
    site.remove("new.html");
    site.write("gone.html", &page("Gone"));
    site.build();
    let known = known_pairs(&listed).unwrap();
    assert_eq!(
        site.check(Options { known, ..options() }),
        ["known-broken list: remove stale entry \
          (old.md: broken link https://example.test/gone)"]
    );
}

#[test]
fn test_new_page_without_markdown_fails() {
    let site = Site::new();
    site.build();
    site.write("new/index.html", &page("New"));
    assert!(site
        .errors()
        .contains(&"new/: no Markdown version (new/index.md)".to_string()));
    assert!(!site.passes(&[]));
}

#[test]
fn test_unlinked_page_fails() {
    let site = Site::new();
    site.build();
    let kept: Vec<String> = site
        .read("llms.txt")
        .split('\n')
        .filter(|line| !line.contains("docs/start.md"))
        .map(str::to_string)
        .collect();
    site.write("llms.txt", &kept.join("\n"));
    assert_eq!(site.errors(), ["llms.txt: docs/start.md is not linked"]);
}

#[test]
fn test_empty_html_or_unrelated_markdown_fails() {
    let site = Site::new();
    site.build();
    for (body, expected) in [
        ("", "empty"),
        ("<!DOCTYPE html><p>x</p>", "is HTML"),
        ("# Docs\n\nsomething else entirely\n", "does not correspond"),
    ] {
        site.write("docs/index.md", body);
        let errors = site.errors();
        assert!(
            errors.iter().any(|e| e.contains(expected)),
            "{body:?}: {errors:?}"
        );
    }
}

#[test]
fn test_broken_link_and_invalid_llms_fail() {
    let site = Site::new();
    site.build();
    site.append("llms.txt", "- [Gone](gone.md)\n");
    assert!(site
        .errors()
        .contains(&"llms.txt: broken link gone.md".to_string()));
    site.write("llms.txt", "<!DOCTYPE html>");
    assert!(site
        .errors()
        .contains(&"llms.txt: first line is not an H1 title".to_string()));
    site.remove("llms.txt");
    assert!(site
        .errors()
        .contains(&"llms.txt: missing or empty".to_string()));
}

#[test]
fn test_sitemap_entry_without_page_fails() {
    let site = Site::new();
    site.build();
    site.write(
        "sitemap.xml",
        &format!(
            "<urlset><url><loc>{BASE}docs/</loc></url><url><loc>{BASE}ghost/</loc></url></urlset>"
        ),
    );
    assert_eq!(
        site.errors(),
        [format!("sitemap: {BASE}ghost/ has no built page")]
    );
}

#[test]
fn test_empty_blockquote_and_other_block_tags_fail() {
    let site = Site::new();
    site.build();
    let good = site.read("llms.txt");
    site.write("llms.txt", &good.replace("> An example.", ">"));
    assert_eq!(
        site.errors(),
        ["llms.txt: no blockquote summary after the title"]
    );
    site.write("llms.txt", &good);
    let body = site.read("docs/start.md");
    for tag in ["aside", "dl", "figure", "details"] {
        site.write("docs/start.md", &format!("{body}\n<{tag}>x</{tag}>\n"));
        assert_eq!(
            site.errors(),
            ["docs/start.md: is HTML, not Markdown"],
            "{tag}"
        );
    }
}

#[test]
fn test_wrapped_or_comment_prefixed_html_and_missing_page_link_fail() {
    let site = Site::new();
    site.build();
    let body = site.read("docs/start.md");
    for wrapped in [
        format!("<!-- c -->\n<html>\n{body}"),
        format!("<main><p>{body}</p></main>"),
        format!("<article>\n{body}"),
        format!("<p>{body}"),
    ] {
        site.write("docs/start.md", &wrapped);
        assert_eq!(
            site.errors(),
            ["docs/start.md: is HTML, not Markdown"],
            "{wrapped:?}"
        );
    }
    site.write(
        "docs/start.md",
        &format!("{body}\n[Gone](missing/index.md)\n"),
    );
    assert_eq!(
        site.errors(),
        ["docs/start.md: broken link missing/index.md"]
    );
}

#[test]
fn test_any_html_tag_fails_whatever_the_provenance() {
    let site = Site::new();
    site.build();
    let good = site.read("docs/start.md");
    let authored = ["docs/*".to_string()];
    let expected = "docs/start.md: is HTML, not Markdown".to_string();
    for tag in ["aside", "details", "canvas", "dialog", "time", "my-widget"] {
        let body = good.replace("# Start", &format!("# Start\n\n<{tag}>x</{tag}>"));
        site.write("docs/start.md", &body);
        assert!(site.errors().contains(&expected), "{tag}");
        let errors = site.check(Options {
            authored: &authored,
            ..options()
        });
        assert!(errors.contains(&expected), "{tag}");
    }
}

#[test]
fn test_llms_sections_hold_only_link_items() {
    let site = Site::new();
    site.build();
    let good = site.read("llms.txt");
    for line in ["Not a list.", "### Nested", "<div>x</div>"] {
        site.write("llms.txt", &format!("{good}{line}\n"));
        assert!(
            site.errors().iter().any(|e| e.contains("not a link item")),
            "{line}"
        );
    }
}

#[test]
fn test_missing_autolink_target_fails() {
    let site = Site::with(
        "auto.html",
        r#"<h1>Auto</h1><a href="/gone/"><div>Card without heading</div></a>"#,
    );
    site.build();
    assert_eq!(
        site.errors(),
        ["auto.md: broken link https://example.test/gone/"]
    );
}

#[test]
fn test_orphaned_generated_markdown_fails_and_rebuild_removes_it() {
    let site = Site::new();
    site.build();
    site.remove("docs/start.html");
    let kept: Vec<String> = site
        .read("llms.txt")
        .split('\n')
        .filter(|line| !line.contains("start.md"))
        .map(str::to_string)
        .collect();
    site.write("llms.txt", &kept.join("\n"));
    assert_eq!(site.errors(), [orphan("docs/start.md")]);
    site.build();
    assert!(!site.exists("docs/start.md"));
    assert_eq!(site.errors(), NONE);
}

fn orphan(rel: &str) -> String {
    format!("{rel}: orphaned Markdown, no page has this version")
}

#[test]
fn test_unmarked_orphan_markdown_fails() {
    let site = Site::new();
    site.build();
    site.write("NOTES.md", "# Notes\n");
    assert_eq!(site.errors(), [orphan("NOTES.md")]);
    assert!(!site.passes(&[]));
}

#[test]
fn test_orphan_from_a_previous_base_url_fails_and_rebuild_removes_it() {
    let site = Site::new();
    assert!(cli(&[
        "build",
        site.arg(),
        "--base-url",
        "https://previous.test/",
        "--title",
        "Example",
        "--summary",
        "An example.",
    ]));
    site.remove("docs/start.html");
    assert!(site.errors().contains(&orphan("docs/start.md")));
    site.remove("llms.txt");
    site.build();
    assert!(!site.exists("docs/start.md"));
    assert_eq!(site.errors(), NONE);
}

#[test]
fn test_rebuild_never_deletes_hand_written_markdown() {
    let site = Site::new();
    let notes = format!("# Notes\n\nMine.\n\nSource: {BASE}notes/\n");
    site.write("NOTES.md", &notes);
    site.build();
    // A generated file rewritten by hand is no longer the tool's to delete.
    let edited = format!("# Start\n\nMine now.\n\nSource: {BASE}docs/start.html\n");
    site.write("docs/start.md", &edited);
    site.remove("docs/start.html");
    site.build();
    assert_eq!(site.read("NOTES.md"), notes);
    assert_eq!(site.read("docs/start.md"), edited);
    assert_eq!(site.errors(), [orphan("NOTES.md"), orphan("docs/start.md")]);
}

#[test]
fn test_links_with_titles_are_checked() {
    let site = Site::new();
    site.build();
    let good = site.read("docs/start.md");
    for title in [
        "\"Home\"",
        "'Home'",
        "(Home)",
        "\"A \\\"quoted\\\" ) title\"",
    ] {
        site.write(
            "docs/start.md",
            &format!("{good}\n[Home](../index.md {title})\n"),
        );
        assert_eq!(site.errors(), NONE, "{title}");
        site.write(
            "docs/start.md",
            &format!("{good}\n[Guide](missing.md {title})\n"),
        );
        assert_eq!(
            site.errors(),
            ["docs/start.md: broken link missing.md"],
            "{title}"
        );
    }
    site.write("docs/start.md", &good);
    site.append("llms.txt", "- [Guide](missing.md \"Guide\")\n");
    assert_eq!(site.errors(), ["llms.txt: broken link missing.md"]);
}

#[test]
fn test_links_with_parentheses_are_checked_whole() {
    let site = Site::with(
        "chapter(1).html",
        "<h1>One</h1><p>See <a href=\"chapter(1).html\">this</a> for more.</p>",
    );
    site.build();
    assert_eq!(site.errors(), NONE);
    let good = site.read("docs/start.md");
    for link in [
        "../chapter(1).md",
        "../chapter\\(1\\).md",
        "<../chapter(1).md>",
    ] {
        site.write("docs/start.md", &format!("{good}\n[One]({link})\n"));
        assert_eq!(site.errors(), NONE, "{link}");
    }
    site.write("docs/start.md", &format!("{good}\n[Two](chapter(2).md)\n"));
    assert_eq!(site.errors(), ["docs/start.md: broken link chapter(2).md"]);
}

#[test]
fn test_introductory_link_does_not_replace_the_section_entry() {
    let site = Site::new();
    site.write(
        "llms.txt",
        &format!("# Mine\n\n> Curated.\n\n[Home]({BASE}index.md)\n"),
    );
    site.build();
    assert_eq!(site.read("llms.txt").matches("index.md)").count(), 3);
    assert_eq!(site.errors(), NONE);
}

#[test]
fn test_literal_fence_in_page_text_does_not_open_a_code_block() {
    // md-book can leave a fence as paragraph text; unescaped it would pair
    // with a later real fence and turn the code inside into prose.
    let site = Site::with(
        "fence.html",
        "<h1>Fence</h1><p>```schema\nname: search</p><p>~~~</p><h2>Code</h2>\
         <pre><code>let a: Vec&lt;f64&gt; = b;\n&lt;div x&gt;</code></pre>\
         <p><a href=\"/docs/\">Docs</a></p>",
    );
    site.build();
    assert_contains(&site.read("fence.md"), "\\`\\`\\`schema");
    assert_eq!(site.errors(), NONE);
}

#[test]
fn test_aggregate_page_skips_only_link_resolution() {
    let site = Site::with(
        "print.html",
        r#"<h1>All</h1><p>Start here.</p><a href="start.html">Start</a>"#,
    );
    site.build();
    assert_eq!(
        site.errors(),
        ["print.md: broken link https://example.test/start.html"]
    );
    let args = ["--aggregate-page", "print.html"];
    assert!(site.passes(&args));
    site.write("print.md", "# All\n");
    assert!(!site.passes(&args));
}

#[test]
fn test_links_resolve_like_a_browser() {
    let base = "https://example.test/a/b.html";
    for (reference, expected) in [
        ("", "https://example.test/a/b.html"),
        ("c.html", "https://example.test/a/c.html"),
        ("./c/", "https://example.test/a/c/"),
        ("../../up", "https://example.test/up"),
        ("..", "https://example.test/"),
        ("/d//e", "https://example.test/d//e"),
        ("?q=1", "https://example.test/a/b.html?q=1"),
        ("c?q#f", "https://example.test/a/c?q#f"),
        ("//other.test/p", "https://other.test/p"),
        ("mailto:a@b.test", "mailto:a@b.test"),
    ] {
        assert_eq!(super::url::join(base, reference), expected, "{reference:?}");
    }
    assert_eq!(super::url::quote("sp ace/é.md"), "sp%20ace/%C3%A9.md");
    assert_eq!(super::url::unquote("sp%20ace/%C3%A9%zz"), "sp ace/é%zz");
}

#[test]
fn test_globs_match_across_directories() {
    use super::site::glob;
    for (pattern, name) in [
        ("docs/*.html", "docs/a/b.html"),
        ("api/*", "api/x"),
        ("p?[0-9].html", "pa7.html"),
        ("[!a]*", "b"),
        ("[", "["),
    ] {
        assert!(glob(pattern, name), "{pattern} {name}");
    }
    for (pattern, name) in [("docs/*.html", "doc/a.html"), ("[!a]*", "a"), ("a?", "a")] {
        assert!(!glob(pattern, name), "{pattern} {name}");
    }
}

#[test]
fn test_links_outside_the_deployment_prefix_do_not_count() {
    const BOOK: &str = "https://example.test/book/";
    let site = Site::new();
    site.write(
        "llms.txt",
        "# Mine\n\n> Curated.\n\n## Posts\n\n- [Home](/index.md)\n",
    );
    assert!(cli(&[
        "build",
        site.arg(),
        "--base-url",
        BOOK,
        "--title",
        "Example",
        "--summary",
        "An example.",
    ]));
    let entry = format!("- [Home]({BOOK}index.md): About Home\n");
    let built = site.read("llms.txt");
    assert_contains(&built, &entry);
    let errors = || {
        check(&Options {
            site: site.path(),
            base: BOOK,
            ..options()
        })
        .unwrap()
        .1
    };
    let outside = "llms.txt: broken link /index.md".to_string();
    let unlinked = "llms.txt: index.md is not linked".to_string();
    assert!(errors().contains(&outside));
    assert!(!errors().contains(&unlinked));
    let without = built.replace(&entry, "");
    site.write("llms.txt", &without);
    assert!(errors().contains(&unlinked));
    site.write(
        "llms.txt",
        &without.replace("(/index.md)", "(/book/index.md)"),
    );
    assert!(!errors().contains(&unlinked));
    assert!(!errors().contains(&outside));
}

#[test]
fn test_reference_definitions_are_checked() {
    let site = Site::new();
    site.build();
    let good = site.read("docs/start.md");
    for definition in [
        "[install]: missing.md",
        "[install]: <missing.md> \"Install\"",
        "[install]:\n  missing.md",
        "> [install]: missing.md",
    ] {
        site.write(
            "docs/start.md",
            &format!("{good}\nRead the [guide][install].\n\n{definition}\n"),
        );
        assert_eq!(
            site.errors(),
            ["docs/start.md: broken link missing.md"],
            "{definition:?}"
        );
    }
    for harmless in [
        "[home][up]\n\n[up]: ../index.md \"[draft](missing.md) <https://example.test/gone/>\"",
        "Noted.[^1]\n\n[^1]: missing.md",
        "```\n[install]: missing.md\n```",
    ] {
        site.write("docs/start.md", &format!("{good}\n{harmless}\n"));
        assert_eq!(site.errors(), NONE, "{harmless:?}");
    }
}

#[test]
fn test_link_like_text_in_a_title_is_not_a_link() {
    let site = Site::new();
    site.build();
    let good = site.read("docs/start.md");
    for title in [
        "\"Example [draft](missing.md)\"",
        "'see <https://example.test/gone/>'",
    ] {
        site.write(
            "docs/start.md",
            &format!("{good}\n[Home](../index.md {title})\n"),
        );
        assert_eq!(site.errors(), NONE, "{title}");
        site.write(
            "docs/start.md",
            &format!("{good}\n[Home](../index.md {title}) [Gone](gone.md)\n"),
        );
        assert_eq!(
            site.errors(),
            ["docs/start.md: broken link gone.md"],
            "{title}"
        );
    }
}

/// A built site with a flat `guide.html`, which then moves to
/// `guide/index.html` with one word changed.
fn moved_page() -> Site {
    let site = Site::new();
    site.write("guide.html", &page("Guide"));
    site.build();
    site.remove("guide.html");
    site.write(
        "guide/index.html",
        &page("Guide").replace("<td>beta", "<td>UPDATED"),
    );
    site
}

#[test]
fn test_moved_page_regenerates_its_markdown() {
    let site = moved_page();
    for _ in 0..2 {
        site.build();
        assert!(!site.exists("guide.md"));
        let markdown = site.read("guide/index.md");
        assert_contains(&markdown, "UPDATED");
        assert_contains(&markdown, "Source: https://example.test/guide/\n");
        let llms = site.read("llms.txt");
        assert_contains(&llms, "(https://example.test/guide/index.md)");
        assert!(!llms.contains("guide.md"), "{llms}");
        assert_eq!(site.errors(), NONE);
    }
}

#[test]
fn test_stale_markdown_of_a_moved_page_fails_without_a_rebuild() {
    let site = moved_page();
    let errors = site.errors();
    for expected in [
        "guide/: no Markdown version (guide/index.md)",
        "guide.md: orphaned Markdown, no page has this version",
    ] {
        assert!(errors.iter().any(|e| e == expected), "{errors:?}");
    }
}

#[test]
fn test_edited_sibling_of_a_moved_page_is_preserved() {
    let site = moved_page();
    let edited = format!("{}\nHand-written note.\n", site.read("guide.md"));
    site.write("guide.md", &edited);
    for _ in 0..2 {
        site.build();
        assert_eq!(site.read("guide.md"), edited);
        assert!(!site.exists("guide/index.md"));
    }
}

#[test]
fn test_sibling_is_preserved_when_the_manifest_is_missing() {
    let site = moved_page();
    let previous = site.read("guide.md");
    site.remove("llms-md-manifest.txt");
    site.build();
    assert_eq!(site.read("guide.md"), previous);
}

#[test]
fn test_page_moving_back_to_a_flat_file_regenerates_its_markdown() {
    let site = moved_page();
    site.build();
    site.remove("guide/index.html");
    site.write("guide.html", &page("Guide"));
    site.build();
    assert!(!site.exists("guide/index.md"));
    assert_contains(
        &site.read("guide.md"),
        "Source: https://example.test/guide.html\n",
    );
    assert_eq!(site.errors(), NONE);
}

#[test]
fn test_unused_reference_definitions_are_not_checked() {
    let site = Site::new();
    site.build();
    let good = site.read("docs/start.md");
    for harmless in [
        "[unused]: missing.md",
        "[home][up]\n\n[up]: ../index.md\n[up]: missing.md",
        "[undefined][nowhere]\n\n[unused]: <missing.md> \"[x](gone.md)\"",
    ] {
        site.write("docs/start.md", &format!("{good}\n{harmless}\n"));
        assert_eq!(site.errors(), NONE, "{harmless:?}");
    }
}

#[test]
fn test_used_reference_links_and_images_are_checked() {
    let site = Site::new();
    site.build();
    let good = site.read("docs/start.md");
    for broken in [
        "[Guide][INSTALL]\n\n[install]: missing.md",
        "[install][]\n\n[install]: missing.md",
        "[install]\n\n[install]: missing.md",
        "![Logo][install]\n\n[install]: missing.md",
        "![install]\n\n[install]: missing.md",
        "> - [a][install]\n\n[install]: missing.md",
        "[a][install]\n\n[install]: missing.md\n[install]: ../index.md",
    ] {
        site.write("docs/start.md", &format!("{good}\n{broken}\n"));
        assert_eq!(
            site.errors(),
            ["docs/start.md: broken link missing.md"],
            "{broken:?}"
        );
    }
}
