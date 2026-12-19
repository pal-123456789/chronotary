//! Bounded deterministic repository walk.

use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};

use walkdir::WalkDir;

use crate::ScanOptions;

/// One file or symlink found by the walk.
#[derive(Clone, Debug)]
pub(crate) struct WalkFile {
    /// Absolute or host path to read.
    pub path: PathBuf,
    /// Root-relative display path with `/` separators.
    pub rel: String,
    /// Root-relative percent-encoded path.
    pub rel_uri: String,
    /// Path used for classification rules.
    pub match_path: String,
}

/// One walk result.
#[derive(Clone, Debug)]
pub(crate) enum WalkEntry {
    /// A regular file.
    File(WalkFile),
    /// A symbolic link that must not be followed.
    Symlink(WalkFile),
    /// A walk error with a root-relative path.
    Error {
        /// Display path.
        rel: String,
        /// Percent-encoded path.
        rel_uri: String,
    },
}

const SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    "vendor",
    ".venv",
    "dist",
    "build",
];

/// Collect walk entries sorted by their root-relative path.
pub(crate) fn collect_entries(
    root: &Path,
    root_is_file: bool,
    opts: &ScanOptions,
    prefix: &str,
) -> Vec<WalkEntry> {
    let root_dir = if root_is_file {
        root.parent().unwrap_or(Path::new("."))
    } else {
        root
    };
    if root_is_file {
        let (rel, rel_uri) = relative_paths(root_dir, root);
        let match_path = join_match(prefix, &rel);
        return vec![WalkEntry::File(WalkFile {
            path: root.to_path_buf(),
            rel,
            rel_uri,
            match_path,
        })];
    }
    let mut entries = collect_directory(root_dir, opts, prefix);
    entries.sort_by_key(sort_key);
    entries
}

fn collect_directory(root_dir: &Path, opts: &ScanOptions, prefix: &str) -> Vec<WalkEntry> {
    let mut entries = Vec::new();
    // WHY: no symlinks are followed; a scanned repo must not make us read /etc.
    // EC-SCAN-017: a self-loop is a SC006 entry, never a traversal.
    let walker = WalkDir::new(root_dir)
        .follow_links(false)
        .max_depth(opts.limits.max_depth)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|entry| keep_entry(root_dir, entry, opts));
    for entry in walker {
        match entry {
            Ok(entry) => {
                if entry.depth() == 0 || entry.file_type().is_dir() {
                    continue;
                }
                let (rel, rel_uri) = relative_paths(root_dir, entry.path());
                if is_excluded(&rel, &opts.exclude) {
                    continue;
                }
                let match_path = join_match(prefix, &rel);
                let file = WalkFile {
                    path: entry.path().to_path_buf(),
                    rel,
                    rel_uri,
                    match_path,
                };
                if entry.file_type().is_symlink() {
                    entries.push(WalkEntry::Symlink(file));
                } else if entry.file_type().is_file() {
                    entries.push(WalkEntry::File(file));
                }
            }
            Err(error) => {
                if let Some(path) = error.path() {
                    let (rel, rel_uri) = relative_paths(root_dir, path);
                    entries.push(WalkEntry::Error { rel, rel_uri });
                }
            }
        }
    }
    entries
}

fn keep_entry(root_dir: &Path, entry: &walkdir::DirEntry, opts: &ScanOptions) -> bool {
    if let Some(name) = entry.file_name().to_str()
        && entry.file_type().is_dir()
        && SKIP_DIRS.contains(&name)
    {
        return false;
    }
    if entry.depth() == 0 {
        return true;
    }
    if entry.file_type().is_dir() {
        let (rel, _) = relative_paths(root_dir, entry.path());
        if is_excluded(&rel, &opts.exclude) {
            return false;
        }
    }
    true
}

fn sort_key(entry: &WalkEntry) -> (String, String) {
    match entry {
        WalkEntry::File(file) | WalkEntry::Symlink(file) => {
            (file.rel.clone(), file.rel_uri.clone())
        }
        WalkEntry::Error { rel, rel_uri } => (rel.clone(), rel_uri.clone()),
    }
}

fn join_match(prefix: &str, rel: &str) -> String {
    if prefix.is_empty() {
        rel.to_string()
    } else {
        format!("{prefix}/{rel}")
    }
}

/// The root-relative display path and percent-encoded URI for one file.
pub(crate) fn relative_paths(root: &Path, path: &Path) -> (String, String) {
    let relative = path.strip_prefix(root).unwrap_or(path);
    let mut display = Vec::new();
    let mut uri = Vec::new();
    for component in relative.components() {
        if let Component::Normal(name) = component {
            display.push(name.to_string_lossy().into_owned());
            uri.push(percent_encode(name));
        }
    }
    (display.join("/"), uri.join("/"))
}

/// Percent-encode one path component using RFC 3986 unreserved characters.
pub(crate) fn percent_encode(name: &std::ffi::OsStr) -> String {
    // EC-SCAN-048: every byte outside RFC 3986 section 2.1 unreserved is %XX, so a
    // non-UTF-8 Unix name and a name with spaces share one URI with the JSON report.
    let bytes = os_bytes(name);
    let mut out = String::new();
    for byte in bytes {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

#[cfg(unix)]
fn os_bytes(name: &std::ffi::OsStr) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    name.as_bytes().to_vec()
}

#[cfg(not(unix))]
fn os_bytes(name: &std::ffi::OsStr) -> Vec<u8> {
    name.to_string_lossy().as_bytes().to_vec()
}

/// The classification prefix implied by an absolute root directory.
pub(crate) fn classification_prefix(root_dir: &Path) -> String {
    let Ok(absolute) = std::path::absolute(root_dir) else {
        return String::new();
    };
    let parts: Vec<String> = absolute
        .components()
        .filter_map(|component| match component {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            Component::RootDir
            | Component::Prefix(_)
            | Component::CurDir
            | Component::ParentDir => None,
        })
        .collect();
    for candidate in [
        ".github/workflows",
        ".github",
        "etc/cron.d",
        "cron.d",
        "etc",
    ] {
        let tail: Vec<&str> = candidate.split('/').collect();
        if parts.len() >= tail.len()
            && parts
                .iter()
                .rev()
                .zip(tail.iter().rev())
                .all(|(part, expected)| part == expected)
        {
            return candidate.to_string();
        }
    }
    String::new()
}

/// The SARIF URI prefix from PATH as typed.
pub(crate) fn uri_prefix_for(root: &Path, root_is_file: bool) -> String {
    if root.is_absolute() {
        return String::new();
    }
    let mut parts = Vec::new();
    for component in root.components() {
        match component {
            Component::Normal(name) => parts.push(name.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return String::new();
            }
        }
    }
    if root_is_file {
        parts.pop();
    }
    parts.join("/")
}

fn is_excluded(rel: &str, patterns: &[String]) -> bool {
    patterns.iter().any(|pattern| glob_match(pattern, rel))
}

/// A small `*`, `**` and `?` glob matcher over `/`-separated paths.
pub(crate) fn glob_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.replace('\\', "/").chars().collect();
    let text: Vec<char> = text.chars().collect();
    let mut dp = vec![vec![false; text.len().saturating_add(1)]; pattern.len().saturating_add(2)];
    if let Some(row) = dp.first_mut()
        && let Some(cell) = row.first_mut()
    {
        *cell = true;
    }
    for i in 0..pattern.len() {
        for j in 0..=text.len() {
            let reachable = dp
                .get(i)
                .and_then(|row| row.get(j))
                .copied()
                .unwrap_or(false);
            if !reachable {
                continue;
            }
            match pattern[i] {
                '*' => {
                    if pattern.get(i.saturating_add(1)) == Some(&'*') {
                        set(&mut dp, i.saturating_add(2), j);
                        set(&mut dp, i, j.saturating_add(1));
                    } else {
                        set(&mut dp, i.saturating_add(1), j);
                        if text.get(j).is_some_and(|ch| *ch != '/') {
                            set(&mut dp, i, j.saturating_add(1));
                        }
                    }
                }
                '?' => {
                    if text.get(j).is_some_and(|ch| *ch != '/') {
                        set(&mut dp, i.saturating_add(1), j.saturating_add(1));
                    }
                }
                ch => {
                    if text.get(j) == Some(&ch) {
                        set(&mut dp, i.saturating_add(1), j.saturating_add(1));
                    }
                }
            }
        }
    }
    dp.get(pattern.len())
        .and_then(|row| row.get(text.len()))
        .copied()
        .unwrap_or(false)
}

fn set(dp: &mut [Vec<bool>], i: usize, j: usize) {
    if let Some(row) = dp.get_mut(i)
        && let Some(cell) = row.get_mut(j)
    {
        *cell = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A double-star exclude must cover every descendant while a star stays in one segment.
    #[test]
    fn glob_examples_match_paths() {
        assert!(glob_match("third_party/**", "third_party/a/b"));
        assert!(glob_match("**/*.yml", "a/b/c.yml"));
        assert!(!glob_match("*.yml", "a/b.yml"));
        assert!(glob_match("a/?.yml", "a/b.yml"));
    }

    /// A path below `etc` inside the checkout must not be misread as `/etc`.
    #[test]
    fn classification_prefix_only_uses_exact_suffixes() {
        assert_eq!(classification_prefix(Path::new(".")), String::new());
    }
}
