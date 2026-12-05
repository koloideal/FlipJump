# Можно ли написать порт Doodle Jump на Flipper Zero на Rust

Дата исследования: 2026-12-05. Все утверждения проверены по первоисточникам (ссылки ниже).

## Короткий ответ

Да, технически это возможно и уже доказано экосистемой: существует зрелый
community-проект `flipperzero-rs`, который собирает `.fap` на Rust без
зависимости от C-тулчейна. Но есть существенные ограничения: нет официальной
поддержки, нет публикации в каталоге приложений, высокоуровневые GUI-биндинги
неполные (для ввода и ViewPort нужен `unsafe`), только `no_std`.

## Факты

### 1. Rust-биндинги существуют и поддерживаются

- Проект: https://github.com/flipperzero-rs/flipperzero-rs (699 звёзд, MIT,
  создан 2022-09, активно обновляется — crates.io обновлён 2025-12-22).
- Структура: `flipperzero` (safe high-level), `flipperzero-sys` (unsafe
  bindgen-биндинги ко всему C API прошивки), `flipperzero-rt` (entry point,
  panic handler, манифест), `flipperzero-alloc` (аллокатор для `alloc`).
- Актуальная версия 0.17.x поддерживает SDK 88.2 = прошивка 1.5.1 — это текущий
  release-канал и ровно тот же API, под который собирается данный C-проект.
  Источник: README flipperzero-rs, таблица соответствия версий.
- Только `no_std`: доступны `core` и `alloc`, `std` нет и не планируется
  (таргет `thumbv7em-none-eabihf`). Для игры это не проблема.
- Шаблон проекта: https://github.com/flipperzero-rs/flipperzero-template —
  `cargo generate` + `cargo build` сразу даёт `.fap`. Используется nightly-фича
  cargo `different-binary-name`; есть рабочий обход на stable через переименование
  (пример: https://github.com/wiktor-k/flipper-app с CI-пайплайном).
- Сборка полностью автономна: линкер-скрипт `flipperzero-rt.ld`, relocatable
  binary, `opt-level=z`, LTO, `panic=abort` — зависимости от uFBT/fbt нет.

### 2. Что доступно для игры

- Отрисовка: safe-API `Gui::direct_draw_acquire()` → `Canvas` с поддержкой
  `embedded-graphics` (с версии 0.15, PR #214) — готовые примитивы, шрифты,
  sprites. Пример: `crates/flipperzero/examples/embedded-graphics.rs` в репо
  flipperzero-rs.
- ViewPort/ViewDispatcher: высокоуровневых safe-обёрток нет; пример `gui.rs`
  прямо говорит "Currently uses unsafe sys bindings as there is no high level
  GUI API yet". Вся C API доступна через `flipperzero-sys` (unsafe), включая
  `view_port_input_callback_set`, `InputEvent`, `InputType*` — биндинги
  сгенерированы из заголовков SDK.
- Потоки, очереди сообщений, мьютексы, таймеры: есть в `flipperzero::furi`
  (thread, message_queue, sync, time), см. docs.rs/flipperzero.
- Потенциальный большой плюс: игровое ядро на Rust можно тестировать на хосте
  (`cargo test` на x86), а рендер через `embedded-graphics` мокается
  `embedded-graphics-mock` — то, чего у C-проекта нет из коробки.

### 3. Ограничения

- **Нет официальной поддержки.** skotopes (Flipper Devices): "At this point we
  don't plan to support rust", но принимают PR в elf-loader; рантайм Rust
  статически линкуется в сам `.fap`, поэтому внешние приложения работают.
  Источник: https://github.com/flipperdevices/flipperzero-firmware/issues/1783
- **Каталог приложений недоступен.** Официальный каталог требует сборку через
  uFBT; Rust-приложения не принимаются — открытый issue
  https://github.com/flipperdevices/flipper-application-catalog/issues/799
  (июль 2025, всё ещё открыт в 2026, люди просят). Распространение — вручную:
  копирование на SD (`storage send .../app.fap /ext/apps/Games/`) или GitHub
  Releases.
- **Привязка к версии API прошивки** — как и у C-приложений, но крейт
  обновляется с запозданием относительно dev-канала (сейчас dev на API 88.5,
  крейт на 88.2). На release-прошивке 1.5.1 — совпадает точно.
- Меньше документации и примеров, чем для C; отладка слабее (нет интеграции
  с uFBT; есть `flipperzero-tools` с `run-fap`/`storage`).
- unsafe-код для ввода/ViewPort: проблема гонок с GUI-потоком (актуальная для
  текущего C-проекта) в Rust никуда не исчезнет — её всё равно придётся решать
  архитектурно (очередь событий + мьютекс), просто в unsafe-блоках.

### 4. Существующие аналоги

- Готового Doodle Jump для Flipper Zero не найдено ни на каком языке:
  поиск GitHub `flipper zero doodle jump` — 0 репозиториев. Ближайшие игры в
  каталоге/паках: Jetpack Joyride, Flappy Bird, T-Rex Runner, Mystic Balloon,
  Geometry Flip. Ниша свободна.
- Rust-игр для Flipper почти нет: найден один недоделанный
  `willuhmjs/flipper-number-guesser` (только README). Рабочие Rust-приложения:
  `wiktor-k/flipper-app` (sample с CI). Порт Doodle Jump был бы одной из первых
  полноценных Rust-игр на платформе.
- Исторический контекст хакинга Rust на Flipper:
  https://jakob.space/blog/rust-on-flipper-zero.html

## Вывод и рекомендация

Порт реален: все нужные примитивы (канvas, ввод, потоки, embedded-graphics)
доступны, `.fap` собирается чистым cargo, текущая release-прошивка точно
покрыта крейтом 0.17. Основная цена — unsafe для ввода, отсутствие каталога и
более слабый tooling.

Разумная стратегия, если делать:

1. Игровое ядро (физика, платформы, скроллинг) писать как чистый `no_std`-
   совместимый crate с тестами на хосте через `cargo test` — это сразу снимет
   главную боль текущего C-проекта (нет тестов).
2. Рендер через `embedded-graphics` (проверяется `embedded-graphics-mock`).
3. Платформенный слой тонкий: unsafe sys-биндинги для ViewPort/ввода,
   события через `furi::message_queue` + мьютекс — правильная архитектура
   в любом случае.
4. Распространение через GitHub Releases, а не каталог.
