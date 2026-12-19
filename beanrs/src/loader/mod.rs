//! Loading a journal: read the top file and its includes through a
//! [`Source`], then process them.
//!
//! This is the only module with an effect, and the effect lives in the
//! [`Source`] given by the caller.

mod documents;
mod paths;
mod source;

pub use documents::{add_documents, check_documents};
pub use paths::{expand, normalize, resolve, wildcard};
pub use source::{DiskSource, MemorySource, Source};

use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

use crate::core::{self, Code, Diagnostic, FileId, Ledger, Location, SourceFile};
use crate::plugins::{self, Registry};
use crate::syntax::{parse, ItemKind, Span, Undated};

/// Reads and parses `path` and everything it includes, in breadth-first order.
pub fn read_files(path: &Path, source: &dyn Source) -> (Vec<SourceFile>, Vec<Diagnostic>) {
    let mut files: Vec<SourceFile> = Vec::new();
    let mut problems = Vec::new();
    let mut seen: BTreeSet<PathBuf> = BTreeSet::new();
    let mut queue: VecDeque<(PathBuf, Location)> =
        VecDeque::from([(normalize(path), Location::default())]);
    while let Some((path, origin)) = queue.pop_front() {
        if !seen.insert(path.clone()) {
            problems.push(duplicate(&path, origin));
            continue;
        }
        match source.read(&path) {
            Ok(text) => {
                let file = SourceFile {
                    name: path.display().to_string(),
                    syntax: parse(&text),
                };
                let id = FileId(files.len());
                let (found, missing) = includes(&path, &file, id, source);
                queue.extend(found);
                problems.extend(missing);
                files.push(file);
            }
            Err(error) => problems.push(not_found(&path, &error.to_string(), origin)),
        }
    }
    problems.sort_by_key(|d| (d.location.file, d.location.span.start));
    (files, problems)
}

fn duplicate(path: &Path, origin: Location) -> Diagnostic {
    let message = format!("{} is included more than once", path.display());
    Diagnostic::new(Code::DuplicateInclude, message, origin)
}

fn not_found(path: &Path, why: &str, origin: Location) -> Diagnostic {
    let message = format!("cannot read {}: {why}", path.display());
    Diagnostic::new(Code::FileNotFound, message, origin)
}

/// The files a file includes, with the place of each `include`.
fn includes(
    path: &Path,
    file: &SourceFile,
    id: FileId,
    source: &dyn Source,
) -> (Vec<(PathBuf, Location)>, Vec<Diagnostic>) {
    let list = |dir: &Path| source.list(dir).unwrap_or_default();
    let mut found = Vec::new();
    let mut missing = Vec::new();
    for (target, span) in include_lines(file) {
        let location = Location { file: id, span };
        let resolved = resolve(path, target);
        if !paths::is_pattern(&resolved) {
            found.push((resolved, location));
            continue;
        }
        let matches = expand(&resolved, &list);
        if matches.is_empty() {
            missing.push(not_found(
                &resolved,
                "no file matches the pattern",
                location,
            ));
        }
        found.extend(matches.into_iter().map(|m| (m, location)));
    }
    (found, missing)
}

fn include_lines(file: &SourceFile) -> impl Iterator<Item = (&str, Span)> {
    file.syntax
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Undated(Undated::Include { path }, _) => Some((path.as_str(), item.span)),
            _ => None,
        })
}

/// Loads a journal with the built-in plugins; see [`load_with`].
pub fn load(path: &Path, source: &dyn Source) -> Ledger {
    load_with(path, source, &Registry::builtin())
}

/// Loads a journal: reads all files, books them, runs the plugins the
/// journal names (found in `registry`), then runs the final checks.
pub fn load_with(path: &Path, source: &dyn Source, registry: &Registry) -> Ledger {
    let (files, problems) = read_files(path, source);
    let mut ledger = core::prepare(&files);
    ledger.diagnostics.splice(0..0, problems);
    let ledger = documents::add_documents(ledger, path, source);
    let ledger = plugins::run(ledger, &plugins::plugin_calls(&files), registry);
    check_documents(core::check(ledger), path, source)
}
