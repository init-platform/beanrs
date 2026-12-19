# Query language (BQL)

`beanrs::query(&ledger, text)` runs one statement and returns a table, a
list of entries (`PRINT`) or the explained statement (`EXPLAIN`).
`to_text` and `to_csv` render a table.

```text
SELECT [DISTINCT] targets | *
  [FROM [filter] [OPEN ON date] [CLOSE [ON date]] [CLEAR]]
  [WHERE filter] [GROUP BY keys] [ORDER BY keys [ASC|DESC]] [LIMIT n]
JOURNAL ['regex'] [AT function] [FROM …]
BALANCES [AT function] [FROM …]
PRINT [FROM …]
EXPLAIN statement
```

`FROM` filters whole entries, `WHERE` filters postings. `GROUP BY` and
`ORDER BY` keys are a target position (`1`), a target name (`AS`) or an
expression. Without `GROUP BY`, an aggregated query groups by its plain targets.

## Columns

On entries and postings: `type id date year month day flag payee narration
description tags links filename account`.
On postings only: `position number currency cost_number cost_currency
cost_date cost_label price weight balance posting_flag other_accounts`.

`SELECT *` means `date, flag, payee, narration, account, position`.

## Functions

`UNITS COST WEIGHT VALUE` (positions and inventories), `DAY MONTH YEAR`,
`LENGTH`, `PARENT LEAF ROOT(account, n)`, `NUMBER CURRENCY`, `STR`,
`META(key)` (posting), `ENTRY_META(key)`, `ANY_META(key)`,
`HAS_ACCOUNT(regex)`. Aggregates: `COUNT SUM FIRST LAST MIN MAX`.

Operators: `= != < <= > >= AND OR NOT IN ~`. `NULL = NULL` is true.

## Choices where the documentation is silent

- The period operators run first, then the `FROM` filter, so that
  `PRINT FROM flag = 'S' … OPEN ON …` shows the summarization entries.
- Generated entries are dated the day before the boundary and flagged
  `S` (summarization, as documented), `T` (clearing transfer) and
  `C` (conversion at a zero price in `conversion_currency`).
- `OPEN ON` keeps opens, closes, commodities, prices, events, queries and
  custom entries before the date; transactions, balances, pads, notes and
  documents are replaced by the summaries.
- `CLEAR` without `CLOSE` clears on the date of the last entry.
- In `FROM`, `account` of a transaction is the set of its posting accounts;
  `~` on a set matches when any element matches.
- `~` is a case-sensitive search anywhere in the string.
- `VALUE` uses the latest `price` entry, else the price on the posting,
  else the cost. Units not held at cost are their own value.
- `SUM` of amounts or positions is an inventory; of numbers, a number.
- `id` is a 128-bit FNV-1a hash of the printed entry (32 hex digits).
- A list on the right of `IN` is compared by text.
- No arithmetic operators; `FLATTEN`, `PIVOT BY` and sub-selects are not
  implemented (they are listed as future features in the documentation).
