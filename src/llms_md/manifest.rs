//! The record of the Markdown files `build` generated, which is the only thing
//! that lets a later build delete one. Each line is a content fingerprint, a
//! tab and a site-relative path.

use super::site;
use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub(crate) const NAME: &str = "llms-md-manifest.txt";

/// Generated files by site-relative path, with their fingerprints.
pub(crate) type Manifest = BTreeMap<String, String>;

/// 64-bit FNV-1a, which gives the same value on every platform and release.
pub(crate) fn fingerprint(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

/// The manifest of the previous build; empty when there was none.
pub(crate) fn read(site_dir: &Path) -> Result<Manifest> {
    let path = site_dir.join(NAME);
    if !path.is_file() {
        return Ok(Manifest::new());
    }
    Ok(site::read_text(&path)?
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(hash, rel)| (rel.to_string(), hash.to_string()))
        .collect())
}

pub(crate) fn write(site_dir: &Path, manifest: &Manifest) -> Result<()> {
    let path = site_dir.join(NAME);
    let text: String = manifest
        .iter()
        .map(|(rel, hash)| format!("{hash}\t{rel}\n"))
        .collect();
    fs::write(&path, text).with_context(|| format!("Failed to write {}", path.display()))
}

/// Whether `rel` is still exactly what an earlier build generated. A file that
/// was since edited, or was never recorded, belongs to whoever wrote it.
pub(crate) fn is_unchanged(manifest: &Manifest, site_dir: &Path, rel: &str) -> Result<bool> {
    let Some(hash) = manifest.get(rel) else {
        return Ok(false);
    };
    let path = site_dir.join(rel);
    let bytes = fs::read(&path).with_context(|| format!("Failed to read {}", path.display()))?;
    Ok(fingerprint(&bytes) == *hash)
}
