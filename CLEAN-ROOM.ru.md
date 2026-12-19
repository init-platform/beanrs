# Журнал «чистой комнаты»

[English version](CLEAN-ROOM.md)

beanrs — независимая реализация формата Beancount по опубликованному описанию
формата. В ней нет кода, грамматик, тестовых файлов и примеров из других
реализаций Beancount.

## Использованные источники

Только текстовая документация формата, прочитанная ради фактов (синтаксис,
смысл, имена опций). Текст из неё не копировался.

| Источник | Для чего |
| --- | --- |
| https://beancount.github.io/docs/beancount_language_syntax/ | синтаксис и директивы |
| https://beancount.github.io/docs/beancount_options_reference/ | имена и смысл опций |
| https://beancount.github.io/docs/how_inventories_work/ | инвентари, лоты, методы списания |
| https://beancount.github.io/docs/precision_tolerances/ | правила допусков |
| https://beancount.github.io/docs/rounding_precision_in_beancount/ | округление |
| https://beancount.github.io/docs/balance_assertions_in_beancount/ | смысл balance и pad |
| https://beancount.github.io/docs/beancount_scripting_plugins/ | модель плагинов |
| https://beancount.github.io/docs/beancount_query_language/ | BQL |
| https://beancount.github.io/docs/the_double_entry_counting_method/ | OPEN, CLOSE и CLEAR периода |
| https://beancount.github.io/docs/beancount_design_doc/ | общая схема обработки |
| https://beancount.github.io/docs/beancount_cheat_sheet/ | краткая справка |
| https://beancount.github.io/docs/beancount_v3/ | имена встроенных плагинов |

Страницы `api_reference` этого сайта показывают исходный код и не использовались.

## Сознательно не открывалось

- Исходный код, грамматики и тесты Beancount (Python/C) и любых
  других реализаций Beancount.
- Журналы-примеры из этих репозиториев.

## Тесты

Все тестовые журналы в репозитории написаны вручную для beanrs.
Их также прогнали через Beancount 3.2 из PyPI как через чёрный ящик
(сравнивался только результат; исходный код не открывался).
