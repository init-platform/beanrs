<p align="center"><img src="https://raw.githubusercontent.com/init-platform/beanrs/main/assets/icon-512.png" width="128" alt="логотип beanrs"></p>

# beanrs

[English version](https://github.com/init-platform/beanrs/blob/main/README.md)

Реализация формата учёта [Beancount](https://beancount.github.io/) (двойная
запись в текстовых файлах) на Rust, написанная «чистой комнатой», под лицензией MIT.

> Версия 0.x: публичный API может меняться до версии 1.0.

## Цели

- Весь формат: все директивы, метаданные, теги и ссылки, `pushtag`/`poptag`,
  `include`, опции, арифметика в суммах.
- Полная семантика: дополнение пустых сумм, лоты и методы списания
  (`STRICT`, `FIFO`, `LIFO`, `AVERAGE`, `NONE`), допуски, `balance`
  и `pad`, проверки счетов и валют.
- Форматтер без потерь: разобрали → напечатали → разобрали, журнал тот же.
- Плагины на Rust: трейт `Plugin`, реестр по имени и встроенные плагины
  Beancount, переписанные на Rust. Плагины на Python не поддерживаются.
- Язык запросов Beancount (BQL), см. [docs/ru/query.md](https://github.com/init-platform/beanrs/blob/main/docs/ru/query.md).
- Ошибки — значения с точными позициями; разбор продолжается после ошибки.
- Ввод-вывод только в одном месте: журнал читается через `Source`, который
  можно заменить (диск, память, своё хранилище).

## Крейты

| Крейт | Что это |
| --- | --- |
| `beanrs` | библиотека |
| `beanrs-cli` | команда `beanrs`: `check`, `format`, `query` |

## Как пользоваться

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

Поведение там, где документация формата молчит:
[синтаксис и загрузка](https://github.com/init-platform/beanrs/blob/main/docs/ru/syntax.md), [запросы](https://github.com/init-platform/beanrs/blob/main/docs/ru/query.md).

## Стиль кода

Код написан по [эргономичному подходу](https://github.com/ergonomic-code/ergo-wiki):
чистые трансформации, а единственный эффект (чтение файлов журнала) живёт в
загрузчике. Это проверяет тест по [docs/architecture/effects.toml](https://github.com/init-platform/beanrs/blob/main/docs/architecture/effects.toml).

## Чистая комната

beanrs написан только по опубликованной документации формата, без чтения
других реализаций. Подробности — в [CLEAN-ROOM.ru.md](https://github.com/init-platform/beanrs/blob/main/CLEAN-ROOM.ru.md).

## Лицензия

MIT, см. [LICENSE](https://github.com/init-platform/beanrs/blob/main/LICENSE).
