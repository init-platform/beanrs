//! Include paths: resolving, normalising and expanding `*` and `?` patterns.

use std::path::{Component, Path, PathBuf};

/// Resolves `include` relative to the directory of `from`, then normalises it.
pub fn resolve(from: &Path, include: &str) -> PathBuf {
    let dir = from.parent().unwrap_or(Path::new(""));
    normalize(&dir.join(include))
}

/// Removes `.` and folds `..` without touching the file system.
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if out.file_name().is_some() => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// Whether a path has a `*` or `?` in it.
pub fn is_pattern(path: &Path) -> bool {
    path.to_string_lossy().contains(['*', '?'])
}

/// Expands a pattern, component by component, using `list` to read
/// directories. Matches come out sorted.
pub fn expand(pattern: &Path, list: &dyn Fn(&Path) -> Vec<PathBuf>) -> Vec<PathBuf> {
    let mut current = vec![PathBuf::new()];
    for part in pattern.components() {
        let text = part.as_os_str().to_string_lossy();
        current = match is_pattern(Path::new(text.as_ref())) {
            false => current.into_iter().map(|p| p.join(part)).collect(),
            true => current
                .iter()
                .flat_map(|dir| matching(dir, &text, list))
                .collect(),
        };
    }
    current.sort();
    current
}

fn matching(dir: &Path, pattern: &str, list: &dyn Fn(&Path) -> Vec<PathBuf>) -> Vec<PathBuf> {
    list(dir)
        .into_iter()
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| wildcard(pattern, &n.to_string_lossy()))
        })
        .collect()
}

/// Matches `name` against a pattern with `*` (any run) and `?` (one character).
pub fn wildcard(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    let mut row = vec![false; n.len() + 1];
    row[0] = true;
    for pc in &p {
        let mut next = vec![false; n.len() + 1];
        next[0] = row[0] && *pc == '*';
        for j in 1..=n.len() {
            next[j] = match pc {
                '*' => next[j - 1] || row[j],
                '?' => row[j - 1],
                c => row[j - 1] && *c == n[j - 1],
            };
        }
        row = next;
    }
    row[n.len()]
}
