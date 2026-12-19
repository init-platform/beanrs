# Syntax: reading and printing

`beanrs::syntax::parse(text)` reads one file into a `SyntaxFile`: the
top-level items in file order with their byte positions, plus diagnostics.
It never fails. Text that cannot be read becomes an `Invalid` item kept as
written, with a diagnostic that points at the problem, and parsing goes on
with the next line at column 0.

`beanrs::syntax::format(file)` prints the file back:

- directives get one canonical layout (single spaces, `YYYY-MM-DD` dates,
  the currencies of all postings aligned to one column);
- comments, blank lines, ignored lines and invalid text are kept as written;
- formatting is stable: formatting the output again changes nothing;
- the output parses to the same directives as the input.

Includes are not followed here; the loader does that.

## Choices where the format documentation is silent

| Question | beanrs |
| --- | --- |
| Blank line inside a transaction | ends the directive; indented lines after it are reported |
| Line at column 0 that is not a directive | ignored if it starts with a symbol (org-mode `*` headings); reported if it starts with a letter or digit |
| Transaction flags | `*`, `!`, `&`, `#`, `?`, `%` and capital letters `A`–`Z` |
| Escapes in strings | `\"` and `\\`; any other backslash is kept as written |
| Thousands separators in numbers | not supported |
| Booking methods | `STRICT`, `NONE`, `FIFO`, `LIFO`, `AVERAGE` (the documented ones) |
| Metadata after a posting | belongs to that posting, whatever its indentation |
| Diagnostic codes | own stable names such as `syntax/invalid-date` |
| `option "documents"` | relative roots start at the directory of the top-level journal (not the working directory); a file becomes a `document` entry only when its folders name an opened account |

## Compared with Beancount 3

The test journals were also run through Beancount 3.2 (`bean-check`,
`bean-query`) as a black box. Results agree, except where beanrs follows the
documentation and Beancount 3 does not, or where beanrs goes further:

| Case | Beancount 3.2 | beanrs |
| --- | --- | --- |
| `AVERAGE` booking | not supported | supported, as documented |
| Cost with `#` (per-unit and total) | not supported | supported, as documented |
| `account_rounding` | no posting is added | residual posted, as documented |
| `use_legacy_fixed_tolerances`, `experiment_explicit_tolerances` | unknown options | accepted, as in the options reference |
| One-letter metadata keys (`a:`) | rejected | accepted, as documented |
| `weight()` in BQL | no such function | available |
| Row order of `BALANCES` | by account type | by account name |
| Division by zero in an amount | crash | reported as an error |
