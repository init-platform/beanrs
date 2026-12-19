//! The `documents` option: document entries found in directories that mirror
//! the chart of accounts, such as `stmts/Assets/Bank/2014-04-27.apr.pdf`.

use std::path::{Component, Path, PathBuf};

use super::paths::resolve;
use super::source::Source;
use crate::core::{sort_directives, Code, Diagnostic, Directive, Kind, Ledger, Location, Meta};
use crate::syntax::{Account, Date};

/// Adds a `document` entry for every file whose name starts with a date and
/// whose directory names an opened account. Relative roots are taken from the
/// directory of the top-level journal. Files already named by a `document`
/// entry of the same account are skipped.
pub fn add_documents(mut ledger: Ledger, journal: &Path, source: &dyn Source) -> Ledger {
    let roots: Vec<PathBuf> = ledger
        .options
        .documents
        .iter()
        .map(|r| resolve(journal, r))
        .collect();
    let mut found = Vec::new();
    for root in roots {
        walk(&root, &root, source, &mut found);
    }
    let opened: Vec<&Account> = ledger
        .directives
        .iter()
        .filter_map(|d| match &d.kind {
            Kind::Open { account, .. } => Some(account),
            _ => None,
        })
        .collect();
    let new: Vec<Directive> = found
        .into_iter()
        .filter(|(account, _, path)| {
            opened.contains(&account) && !already_listed(&ledger.directives, account, path)
        })
        .map(|(account, date, path)| Directive {
            date,
            kind: Kind::Document {
                account,
                path,
                tags: Vec::new(),
                links: Vec::new(),
            },
            meta: Meta::default(),
            location: Location::default(),
        })
        .collect();
    if !new.is_empty() {
        ledger.directives.extend(new);
        sort_directives(&mut ledger.directives);
    }
    ledger
}

fn already_listed(directives: &[Directive], account: &Account, path: &str) -> bool {
    directives.iter().any(|d| {
        matches!(&d.kind, Kind::Document { account: a, path: p, .. } if a == account && p == path)
    })
}

fn walk(root: &Path, dir: &Path, source: &dyn Source, found: &mut Vec<(Account, Date, String)>) {
    let mut children = source.list(dir).unwrap_or_default();
    children.sort();
    for child in children {
        let inner = source.list(&child).unwrap_or_default();
        if !inner.is_empty() {
            walk(root, &child, source, found);
            continue;
        }
        if let Some(doc) = document(root, &child) {
            found.push(doc);
        }
    }
}

fn document(root: &Path, file: &Path) -> Option<(Account, Date, String)> {
    let name = file.file_name()?.to_str()?;
    let date = Date::parse_from_str(name.get(..10)?, "%Y-%m-%d").ok()?;
    let dir = file.parent()?.strip_prefix(root).ok()?;
    let parts: Vec<&str> = dir
        .components()
        .map(|c| match c {
            Component::Normal(s) => s.to_str(),
            _ => None,
        })
        .collect::<Option<_>>()?;
    let account = Account::parse(&parts.join(":"))?;
    Some((account, date, file.display().to_string()))
}

/// Reports `document` entries whose file is missing. Relative paths are taken
/// from the directory of the file that holds the entry.
pub fn check_documents(mut ledger: Ledger, journal: &Path, source: &dyn Source) -> Ledger {
    let mut problems = Vec::new();
    for d in &ledger.directives {
        let Kind::Document { path, .. } = &d.kind else {
            continue;
        };
        let holder = ledger
            .files
            .get(d.location.file.0)
            .map_or(journal, |f| Path::new(f.as_str()));
        let full = resolve(holder, path);
        let exists = full
            .parent()
            .and_then(|dir| source.list(dir).ok())
            .is_some_and(|items| items.contains(&full));
        if !exists {
            let message = format!("document {} does not exist", full.display());
            problems.push(Diagnostic::new(Code::DocumentNotFound, message, d.location));
        }
    }
    ledger.diagnostics.extend(problems);
    ledger
}
