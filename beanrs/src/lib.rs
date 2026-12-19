//! # beanrs
//!
//! A clean-room implementation of the [Beancount](https://beancount.github.io/)
//! plain-text accounting format in Rust.
//!
//! The crate is organised as a table of contents of the format:
//!
//! | module    | what it does                                                     |
//! |-----------|------------------------------------------------------------------|
//! | `syntax`  | lexer, parser and lossless formatter; directives with positions  |
//! | `core`    | sorting, interpolation, booking of lots, balance and pad checks  |
//! | `plugins` | the `Plugin` trait, a registry by name, built-in plugins         |
//! | `query`   | the Beancount query language (BQL)                               |
//! | `loader`  | reads a journal with its includes through an injected source     |
//!
//! Modules only depend downwards in that table; an architecture test checks it.
//! Problems in a journal are returned as values with positions, never panics.
//!
//! The library is written from the public format documentation only; see
//! `CLEAN-ROOM.md` in the repository.

pub mod core;
pub mod loader;
pub mod plugins;
pub mod query;
pub mod syntax;

pub use loader::{load, load_with, DiskSource, MemorySource, Source};
pub use query::query;

/// Version of the crate, as declared in `Cargo.toml`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
