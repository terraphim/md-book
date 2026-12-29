//! The small part of URL handling the Markdown versions need.
//!
//! Links are resolved without normalising them, so a destination reads in the
//! Markdown the way it was written on the page.

/// The components of a URL reference.
#[derive(Debug, Default)]
pub(crate) struct Url {
    pub scheme: String,
    pub netloc: String,
    pub path: String,
    query: String,
    fragment: String,
}

pub(crate) fn split(url: &str) -> Url {
    let cleaned: String = url
        .trim_start_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\r' | '\n'))
        .collect();
    let mut parts = Url::default();
    let mut rest = cleaned.as_str();
    if let Some((scheme, after)) = rest.split_once(':') {
        if scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
        {
            parts.scheme = scheme.to_ascii_lowercase();
            rest = after;
        }
    }
    if let Some(after) = rest.strip_prefix("//") {
        let end = after.find(['/', '?', '#']).unwrap_or(after.len());
        parts.netloc = after[..end].to_string();
        rest = &after[end..];
    }
    if let Some((before, fragment)) = rest.split_once('#') {
        parts.fragment = fragment.to_string();
        rest = before;
    }
    if let Some((before, query)) = rest.split_once('?') {
        parts.query = query.to_string();
        rest = before;
    }
    parts.path = rest.to_string();
    parts
}

fn unsplit(parts: &Url) -> String {
    let mut url = String::new();
    if !parts.scheme.is_empty() {
        url = format!("{}:", parts.scheme);
    }
    if !parts.netloc.is_empty() {
        url.push_str("//");
        url.push_str(&parts.netloc);
        if !parts.path.is_empty() && !parts.path.starts_with('/') {
            url.push('/');
        }
    }
    url.push_str(&parts.path);
    for (mark, value) in [('?', &parts.query), ('#', &parts.fragment)] {
        if !value.is_empty() {
            url.push(mark);
            url.push_str(value);
        }
    }
    url
}

/// Resolve `reference` against `base` (RFC 3986 section 5).
pub(crate) fn join(base: &str, reference: &str) -> String {
    if reference.is_empty() {
        return base.to_string();
    }
    let base = split(base);
    let mut target = split(reference);
    if target.scheme.is_empty() {
        target.scheme.clone_from(&base.scheme);
    }
    if target.scheme != base.scheme || !matches!(target.scheme.as_str(), "http" | "https" | "") {
        return reference.to_string();
    }
    if !target.netloc.is_empty() {
        return unsplit(&target);
    }
    target.netloc.clone_from(&base.netloc);
    if target.path.is_empty() {
        target.path = base.path;
        if target.query.is_empty() {
            target.query = base.query;
        }
        return unsplit(&target);
    }
    target.path = merge_paths(&base.path, &target.path);
    unsplit(&target)
}

fn merge_paths(base: &str, path: &str) -> String {
    let segments: Vec<&str> = if path.starts_with('/') {
        path.split('/').collect()
    } else {
        let mut merged: Vec<&str> = base.split('/').collect();
        if merged.last() != Some(&"") {
            merged.pop();
        }
        merged.extend(path.split('/'));
        let last = merged.len().saturating_sub(1);
        merged
            .into_iter()
            .enumerate()
            .filter(|(at, part)| *at == 0 || *at == last || !part.is_empty())
            .map(|(_, part)| part)
            .collect()
    };
    let mut resolved = Vec::new();
    for segment in &segments {
        match *segment {
            ".." => {
                resolved.pop();
            }
            "." => {}
            other => resolved.push(other),
        }
    }
    if matches!(segments.last(), Some(&("." | ".."))) {
        resolved.push("");
    }
    let joined = resolved.join("/");
    if joined.is_empty() {
        "/".to_string()
    } else {
        joined
    }
}

/// Percent-encode a site-relative path, keeping `/`.
pub(crate) fn quote(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"_.-~/".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub(crate) fn unquote(path: &str) -> String {
    let bytes = path.as_bytes();
    let hex = |at: usize| bytes.get(at).and_then(|b| char::from(*b).to_digit(16));
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match (bytes[at], hex(at + 1), hex(at + 2)) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                at += 3;
            }
            (byte, _, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
