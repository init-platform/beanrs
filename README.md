# beanrs

[Русская версия](README.ru.md)

A clean-room implementation of the [Beancount](https://beancount.github.io/)
plain-text double-entry accounting format in Rust, under the MIT license.

> Status: early development. The API is not stable yet.

## Goals

- The whole format: every directive, metadata, tags and links, `pushtag`/`poptag`,
  `pushmeta`/`popmeta`, `include`, options, arithmetic in amounts.
- Full semantics: interpolation of missing amounts, lots and booking methods
  (`STRICT`, `FIFO`, `LIFO`, `HIFO`, `AVERAGE`, `NONE`), tolerances, `balance`
  and `pad`, account and commodity checks.
- A lossless formatter: parse → print → parse gives the same journal.
- Plugins written in Rust: a `Plugin` trait, a registry by name and native
  versions of Beancount's built-in plugins. Python plugins are not supported.
- The Beancount Query Language (BQL).
- Diagnostics as values with exact positions; parsing continues after errors.
- No I/O outside one place: journals are read through a `Source` you can
  replace (disk, memory, your own storage).

## Crates

| Crate | What |
| --- | --- |
| `beanrs` | the library |
| `beanrs-cli` | the `beanrs` command: `check`, `format`, `query` |

## Clean room

beanrs is written only from the published format documentation, without
looking at other implementations. See [CLEAN-ROOM.md](CLEAN-ROOM.md).

## License

MIT, see [LICENSE](LICENSE).
