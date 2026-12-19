//! The `beanrs` command as a pure function: arguments and a [`Source`] in,
//! text and an exit code out. `main.rs` only connects it to the process.

use std::path::Path;

use beanrs::core::Severity;
use beanrs::query::{to_csv, to_text, Output};
use beanrs::syntax::{format, parse, LineIndex};
use beanrs::{load, Source};

/// What the command prints and how it exits.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Outcome {
    /// Text for standard output.
    pub stdout: String,
    /// Text for standard error.
    pub stderr: String,
    /// Exit code: 0 success, 1 problems in the journal, 2 wrong usage or query.
    pub code: i32,
}

impl Outcome {
    fn ok(stdout: String) -> Self {
        Self {
            stdout,
            ..Self::default()
        }
    }

    fn usage(message: &str) -> Self {
        Self {
            stderr: format!("beanrs: {message}\n\n{USAGE}"),
            code: 2,
            ..Self::default()
        }
    }
}

/// Help text.
pub const USAGE: &str = "\
Usage:
  beanrs check FILE                  report problems in a journal
  beanrs format FILE                 print the journal in canonical form
  beanrs query FILE QUERY [--csv]    run a BQL statement
  beanrs --version | --help
";

/// Runs the command with its arguments (without the program name).
pub fn run(args: &[String], source: &dyn Source) -> Outcome {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["--version" | "-V"] => Outcome::ok(format!("beanrs {}\n", beanrs::VERSION)),
        [] | ["--help" | "-h" | "help"] => Outcome::ok(USAGE.to_owned()),
        ["check", file] => check(Path::new(file), source),
        ["format", file] => format_file(Path::new(file), source),
        ["query", file, q] => query(Path::new(file), q, false, source),
        ["query", file, q, "--csv"] | ["query", file, "--csv", q] => {
            query(Path::new(file), q, true, source)
        }
        [command, ..] => Outcome::usage(&format!(
            "cannot understand `{command}` with these arguments"
        )),
    }
}

fn check(path: &Path, source: &dyn Source) -> Outcome {
    let ledger = load(path, source);
    let mut stdout = String::new();
    let mut errors = 0;
    for d in &ledger.diagnostics {
        let name = ledger
            .files
            .get(d.location.file.0)
            .cloned()
            .unwrap_or_else(|| path.display().to_string());
        let place = match source.read(Path::new(&name)) {
            Ok(text) => {
                let lc = LineIndex::new(&text).line_col(&text, d.location.span.start);
                format!("{name}:{}:{}", lc.line, lc.column)
            }
            Err(_) => name,
        };
        let level = match d.severity() {
            Severity::Error => {
                errors += 1;
                "error"
            }
            Severity::Warning => "warning",
        };
        stdout.push_str(&format!(
            "{place}: {level}[{}]: {}\n",
            d.code.as_str(),
            d.message
        ));
    }
    let warnings = ledger.diagnostics.len() - errors;
    stdout.push_str(&format!(
        "{} directives, {errors} errors, {warnings} warnings\n",
        ledger.directives.len()
    ));
    Outcome {
        stdout,
        stderr: String::new(),
        code: i32::from(errors > 0),
    }
}

fn format_file(path: &Path, source: &dyn Source) -> Outcome {
    match source.read(path) {
        Ok(text) => Outcome::ok(format(&parse(&text))),
        Err(e) => Outcome {
            stderr: format!("beanrs: cannot read {}: {e}\n", path.display()),
            code: 2,
            ..Outcome::default()
        },
    }
}

fn query(path: &Path, text: &str, csv: bool, source: &dyn Source) -> Outcome {
    let ledger = load(path, source);
    let mut stderr = String::new();
    let errors = ledger
        .diagnostics
        .iter()
        .filter(|d| d.severity() == Severity::Error)
        .count();
    if errors > 0 {
        stderr.push_str(&format!(
            "beanrs: the journal has {errors} errors; run `beanrs check` to see them\n"
        ));
    }
    match beanrs::query(&ledger, text) {
        Ok(Output::Table(t)) => Outcome {
            stdout: if csv { to_csv(&t) } else { to_text(&t) },
            stderr,
            code: 0,
        },
        Ok(Output::Entries(e)) => Outcome {
            stdout: beanrs::core::print(&e),
            stderr,
            code: 0,
        },
        Ok(Output::Explain(s)) => Outcome {
            stdout: format!("{s}\n"),
            stderr,
            code: 0,
        },
        Err(e) => Outcome {
            stdout: String::new(),
            stderr: format!("{stderr}beanrs: {e}\n"),
            code: 2,
        },
    }
}
