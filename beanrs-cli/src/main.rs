//! `beanrs` command-line tool: check, format and query Beancount journals.

use std::process::ExitCode;

use beanrs::DiskSource;
use beanrs_cli::run;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let outcome = run(&args, &DiskSource);
    print!("{}", outcome.stdout);
    eprint!("{}", outcome.stderr);
    ExitCode::from(outcome.code as u8)
}
