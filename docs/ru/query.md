# Язык запросов (BQL)

`beanrs::query(&ledger, text)` выполняет один запрос и возвращает таблицу,
список записей (`PRINT`) или разобранный запрос (`EXPLAIN`).
`to_text` и `to_csv` печатают таблицу.

```text
SELECT [DISTINCT] цели | *
  [FROM [фильтр] [OPEN ON дата] [CLOSE [ON дата]] [CLEAR]]
  [WHERE фильтр] [GROUP BY ключи] [ORDER BY ключи [ASC|DESC]] [LIMIT n]
JOURNAL ['regex'] [AT функция] [FROM …]
BALANCES [AT функция] [FROM …]
PRINT [FROM …]
EXPLAIN запрос
```

`FROM` отбирает записи целиком, `WHERE` — проводки. Ключ `GROUP BY` и
`ORDER BY` — номер цели (`1`), её имя (`AS`) или выражение. Без `GROUP BY`
запрос с агрегатами группирует по простым целям.

## Колонки

У записей и проводок: `type id date year month day flag payee narration
description tags links filename account`.
Только у проводок: `position number currency cost_number cost_currency
cost_date cost_label price weight balance posting_flag other_accounts`.

`SELECT *` — это `date, flag, payee, narration, account, position`.

## Функции

`UNITS COST WEIGHT VALUE` (позиции и инвентари), `DAY MONTH YEAR`,
`LENGTH`, `PARENT LEAF ROOT(account, n)`, `NUMBER CURRENCY`, `STR`,
`META(key)` (проводка), `ENTRY_META(key)`, `ANY_META(key)`,
`HAS_ACCOUNT(regex)`. Агрегаты: `COUNT SUM FIRST LAST MIN MAX`.

Операторы: `= != < <= > >= AND OR NOT IN ~`. `NULL = NULL` — истина.

## Решения там, где документация молчит

- Сначала работают операторы периода, потом фильтр `FROM`, поэтому
  `PRINT FROM flag = 'S' … OPEN ON …` показывает записи-сводки.
- Созданные записи датированы днём до границы и помечены флагом
  `S` (сводка, как в документации), `T` (перенос при очистке) и
  `C` (конвертация по нулевой цене в `conversion_currency`).
- `OPEN ON` оставляет до даты open, close, commodity, price, event, query и
  custom; транзакции, balance, pad, note и document заменяются сводками.
- `CLEAR` без `CLOSE` очищает на дату последней записи.
- В `FROM` колонка `account` у транзакции — множество счетов её проводок;
  `~` на множестве истинно, если совпал любой элемент.
- `~` ищет с учётом регистра в любом месте строки.
- `VALUE` берёт последнюю запись `price`, иначе цену из проводки, иначе
  себестоимость. Единицы без себестоимости стоят сами себя.
- `SUM` сумм и позиций — инвентарь, чисел — число.
- `id` — 128-битный хеш FNV-1a напечатанной записи (32 шестнадцатеричные цифры).
- Список справа от `IN` сравнивается по тексту.
- Арифметики нет; `FLATTEN`, `PIVOT BY` и подзапросы не сделаны (в
  документации они в списке будущих возможностей).
