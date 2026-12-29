//! Markdown versions of built HTML pages, plus `llms.txt`.
//!
//! `md-book llms-md build` writes them and `md-book llms-md check` verifies
//! them. The site directory is the built output that gets deployed, so new
//! pages are covered automatically. `about/index.html` gets `about/index.md`
//! and `x.html` gets `x.md`. When the site already ships `about.md` beside
//! `about/`, that file is the page's Markdown. 404 pages and meta-refresh
//! redirect stubs are not content and are skipped.
//!
//! `build` records what it generated in `llms-md-manifest.txt` and deletes
//! only those files when their page goes. `check` reports every other `.md`
//! file that is not the version of a page.

mod build;
mod check;
mod html;
mod manifest;
mod markdown;
mod scan;
mod site;
mod url;

#[cfg(test)]
mod tests;

use anyhow::Result;
use clap::builder::NonEmptyStringValueParser;
use clap::{Args, Subcommand};
use std::path::PathBuf;

/// Arguments shared by `build` and `check`.
#[derive(Args, Debug)]
pub struct SiteArgs {
    /// Built site directory
    #[arg(value_name = "SITE_DIR")]
    site: PathBuf,

    /// Address the site is published at
    #[arg(long)]
    base_url: String,

    /// HTML glob to leave out
    #[arg(long)]
    exclude: Vec<String>,

    /// HTML glob whose existing Markdown is a hand-written source
    #[arg(long)]
    authored: Vec<String>,
}

/// `md-book llms-md` subcommands.
#[derive(Subcommand, Debug)]
pub enum Command {
    /// Write a Markdown version of every page, and llms.txt
    Build {
        #[command(flatten)]
        site: SiteArgs,

        /// Title of a generated llms.txt
        #[arg(long, value_parser = NonEmptyStringValueParser::new())]
        title: String,

        /// Summary of a generated llms.txt
        #[arg(long, value_parser = NonEmptyStringValueParser::new())]
        summary: String,
    },
    /// Verify the Markdown versions and llms.txt
    Check {
        #[command(flatten)]
        site: SiteArgs,

        /// Path glob served outside SITE_DIR (dynamic route); say why in a comment
        #[arg(long)]
        external_path: Vec<String>,

        /// HTML glob repeating other pages; its own links are not resolved; say why
        #[arg(long)]
        aggregate_page: Vec<String>,

        /// File of page<TAB>link pairs already broken; it may only shrink
        #[arg(long)]
        known_broken: Option<PathBuf>,
    },
}

fn with_slash(base_url: &str) -> String {
    format!("{}/", base_url.trim_end_matches('/'))
}

/// Run a subcommand. Returns `false` when a check found problems.
pub fn run(command: &Command) -> Result<bool> {
    match command {
        Command::Build {
            site,
            title,
            summary,
        } => {
            let count = build::build(&build::Options {
                site: &site.site,
                base: &with_slash(&site.base_url),
                title,
                summary,
                excludes: &site.exclude,
                authored: &site.authored,
            })?;
            println!("llms-md: wrote {count} Markdown pages and llms.txt");
            Ok(true)
        }
        Command::Check {
            site,
            external_path,
            aggregate_page,
            known_broken,
        } => {
            let known = match known_broken {
                Some(path) => check::known_pairs(path)?,
                None => Default::default(),
            };
            if let Some(path) = known_broken.as_ref().filter(|_| !known.is_empty()) {
                println!(
                    "llms-md: {} known broken links listed in {}",
                    known.len(),
                    path.display()
                );
            }
            let (count, errors) = check::check(&check::Options {
                site: &site.site,
                base: &with_slash(&site.base_url),
                excludes: &site.exclude,
                authored: &site.authored,
                external: external_path,
                aggregate: aggregate_page,
                known,
            })?;
            for error in &errors {
                eprintln!("llms-md: {error}");
            }
            println!("llms-md: checked {count} pages, {} problems", errors.len());
            Ok(errors.is_empty())
        }
    }
}
