<p align="center"><img src="https://raw.githubusercontent.com/init-platform/beanrs/main/assets/icon-512.png" width="128" alt="beanrs logo"></p>

# beanrs

[Русская версия](https://github.com/init-platform/beanrs/blob/main/README.ru.md)

A clean-room implementation of the [Beancount](https://beancount.github.io/)
plain-text double-entry accounting format in Rust, under the MIT license.

> Status: early development. The API is not stable yet.

## Goals

- The whole format: every directive, metadata, tags and links, `pushtag`/`poptag`,
  `include`, options, arithmetic in amounts.
- Full semantics: interpolation of missing amounts, lots and booking methods
  (`STRICT`, `FIFO`, `LIFO`, `AVERAGE`, `NONE`), tolerances, `balance`
  and `pad`, account and commodity checks.
- A lossless formatter: parse → print → parse gives the same journal.
- Plugins written in Rust: a `Plugin` trait, a registry by name and native
  versions of Beancount's built-in plugins. Python plugins are not supported.
- The Beancount Query Language (BQL), see [docs/en/query.md](https://github.com/init-platform/beanrs/blob/main/docs/en/query.md).
- Diagnostics as values with exact positions; parsing continues after errors.
- No I/O outside one place: journals are read through a `Source` you can
  replace (disk, memory, your own storage).

## Crates

| Crate | What |
| --- | --- |
| `beanrs` | the library |
| `beanrs-cli` | the `beanrs` command: `check`, `format`, `query` |

## Usage

```rust
use std::path::Path;
use beanrs::{load, query, DiskSource};
use beanrs::query::{to_text, Output};

let ledger = load(Path::new("main.beancount"), &DiskSource);
for d in &ledger.diagnostics {
    eprintln!("{}: {}", d.code.as_str(), d.message);
}
if let Ok(Output::Table(t)) = query(&ledger, "BALANCES") {
    print!("{}", to_text(&t));
}
```

```sh
beanrs check main.beancount
beanrs format main.beancount
beanrs query main.beancount "SELECT account, sum(position) GROUP BY 1" --csv
```

Behaviour where the format documentation is silent:
[syntax and loading](https://github.com/init-platform/beanrs/blob/main/docs/en/syntax.md), [queries](https://github.com/init-platform/beanrs/blob/main/docs/en/query.md).

## Code style

The code follows the [Ergonomic approach](https://github.com/ergonomic-code/ergo-wiki):
pure transformations, with the only effect (reading journal files) kept in the
loader. The rule is checked by a test against
[docs/architecture/effects.toml](https://github.com/init-platform/beanrs/blob/main/docs/architecture/effects.toml).

## Clean room

beanrs is written only from the published format documentation, without
looking at other implementations. See [CLEAN-ROOM.md](https://github.com/init-platform/beanrs/blob/main/CLEAN-ROOM.md).

## License

MIT, see [LICENSE](https://github.com/init-platform/beanrs/blob/main/LICENSE).
