# Clean-room record

[Русская версия](CLEAN-ROOM.ru.md)

beanrs is an independent implementation of the Beancount file format, written
from the published description of the format. It contains no code, grammar,
test files or examples taken from other Beancount implementations.

## Sources used

Only prose documentation of the format, read for facts (syntax, semantics,
option names). No text is copied from it.

| Source | Used for |
| --- | --- |
| https://beancount.github.io/docs/beancount_language_syntax/ | syntax and directives |
| https://beancount.github.io/docs/beancount_options_reference/ | option names and meaning |
| https://beancount.github.io/docs/how_inventories_work/ | inventories, lots, booking methods |
| https://beancount.github.io/docs/precision_tolerances/ | tolerance rules |
| https://beancount.github.io/docs/rounding_precision_in_beancount/ | rounding |
| https://beancount.github.io/docs/balance_assertions_in_beancount/ | balance and pad semantics |
| https://beancount.github.io/docs/beancount_scripting_plugins/ | plugin model |
| https://beancount.github.io/docs/beancount_query_language/ | BQL |
| https://beancount.github.io/docs/the_double_entry_counting_method/ | OPEN, CLOSE and CLEAR of a period |
| https://beancount.github.io/docs/beancount_design_doc/ | overall processing model |
| https://beancount.github.io/docs/beancount_cheat_sheet/ | quick reference |
| https://beancount.github.io/docs/beancount_v3/ | names of the built-in plugins |

The `api_reference` pages of that site render source code and are not used.

## Deliberately not opened

- Source code, grammars and test files of Beancount (Python/C) and
  any other Beancount implementation.
- Example journals from those repositories.

## Tests

All test journals in this repository are written by hand for beanrs.
They were also run through Beancount 3.2 installed from PyPI, as a black box
(only its output was compared; its source was not opened).
