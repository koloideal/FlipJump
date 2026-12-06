# AGENTS.md — flipjump

Проект: Doodle Jump для Flipper Zero, вертикальная ориентация.
Две идентичные (1 в 1) реализации: Rust и C.
Монорепа: `rust/core` + `rust/fap` и зеркально `c/core` + `c/fap` + `c/hosttest`.
В сурсах нет комментариев — и не добавлять.

## Сборка и деплой

```sh
cd rust
cargo test -p flipjump-core --target x86_64-unknown-linux-gnu   # тесты ядра на хосте
cargo build --target thumbv7em-none-eabihf -p flipjump-fap --release
# .fap: rust/target/thumbv7em-none-eabihf/release/flipjump

# C-версия: cd c && ufbt  (готовый dist/flipjump.fap)
# ufbt на официальном release SDK (latest). Лоадер требует ТОЧНОГО совпадения API major
# с прошивкой, иначе bypassable-ворнинг "App Too Old/New, Continue anyways?" —
# единым .fap все прошивки не покрыть, каталог решает это сборкой под каждый API.
# host-тесты C-ядра: cd c/hosttest && gcc -O2 -o test_core test_core.c ../core/game.c -lm && ./test_core
# деплой (нужен venv с pyserial+colorlog, ufbt-скрипты в ~/.ufbt/current/scripts):
fuser -k /dev/ttyACM0 2>/dev/null; sleep 1
timeout 25 /tmp/flipjump-ufbt-venv/bin/python3 -u /home/kolo/.ufbt/current/scripts/runfap.py \
  -p /dev/ttyACM0 -s rust/target/thumbv7em-none-eabihf/release/flipjump \
  -t /ext/apps/Games/FlipJump.fap
```

Прошивка устройства: Momentum mntm-012, API 87.1 → крейты `flipperzero` строго 0.16.x
(таблица совместимости в README flipperzero-rs). Права на порт слетают при переподключении:
`sudo chmod a+rw /dev/ttyACM0`.

## Критические инварианты (нарушение = фриз всего устройства)

1. **НИКОГДА не использовать `flipperzero::furi::thread::sleep()` в циклах.**
   Он мапится на `furi_delay_us` — чистый busy-wait (спин на 100% CPU).
   Приложение морит голодом input-сервис и CLI: кнопки умирают, устройство
   «зависает» намертво, помогает только ребут. Для сна — только
   `sys::furi_delay_ms()` (реальный yielding через FreeRTOS).
   Это был корневой баг, из-за которого игра убивала Flipper.

2. **Ноль аллокаций и блокировок в GUI-колбэках** (`draw_callback`, input).
   `format!`/`CString` в draw-callback переполняли стек GUI-потока.
   Текст форматируется в главном потоке в фиксированные буферы (`fmt_u32`).

3. **Игровое состояние не покидает главный поток.** GUI-колбэки читают только
   POD-снапшот (`Snapshot`), копируемый без мьютекса (tearing — косметика).
   Ввод — прямая подписка pubsub на record `input_events` + атомики.

4. **Вертикальная ориентация — `ViewPortOrientationVertical`, ввод свой ремап:**
   физический Up = вправо, Down = влево (прошивка ремапит только viewport-callback,
   pubsub-события приходят сырыми).

5. **Стек манифеста 4096** (`manifest!(..., stack_size = 4096)`) — дефолтных 2KB
   не хватает на Game + Snapshot + FFI-кадры.

6. **Не флудить `view_port_update`**: геймплей 30fps, статичные сцены 4Hz.

7. **`Shared` намеренно утекает** (Box::leak) — исключает use-after-free при
   поздних колбэках на teardown.

## Физика и генерация (выстрадано тестами на железе)

Сложность линейная бесконечная: d = score/1500, гравитация 260+90d, прыжок
-(160+34d), зазоры (26+2d)..(34+4.5d). Высота прыжка растет быстрее зазоров.
Ключевой инвариант генератора: горизонтальное смещение соседних платформ
ограничено физически достижимой дистанцией с запасом ~45% (цепочка
достижимости) — без этого на высокой сложности платформы на дальней стороне
экрана становятся недостижимыми: время полета падает с ростом гравитации,
а горизонтальная скорость константна.

## Две реализации

Rust и C версии обязаны оставаться идентичными 1 в 1: любое изменение логики
вносится в обе. Сверка: автопилот на сиде 123 набирает ровно 115 в обеих
(rust: cargo run -p flipjump-core --target x86_64-unknown-linux-gnu --example
autopilot_score; c: host-test). В C-версии strtok_r нет в API прошивки —
парсинг вручную; сборка через ufbt из каталога c/, sources в application.fam
перечислены явно (иначе в бинарь попадут hosttest).

## Диагностика фризов (если вернутся)

- Пульс-точка в углу (мигает = главный поток жив) + `i:N` внизу (события ввода).
  i замерла при живом пульсе = умер input-сервис → искать busy-wait/блокировки.
- CLI жив, а приложение виснет = проблема в приложении; CLI мёртв = что-то убило систему.
- Лог устройства: `log` через serial (скрипт-слушатель в /tmp/listen_flipper.py).
- Ребут: LEFT+BACK на 5 сек.

## Отрисовка в вертикальной ориентации

- **НИКОГДА не передавать координаты вне [0..64)x[0..128] в canvas-примитивы.**
  Вертикальная ориентация реализована поворотом u8g2 (U8G2_R3/R1), чья
  трансформация координат работает в unsigned — отрицательные и выходящие
  за границы значения ЗАВОРАЧИВАЮТСЯ обратно в видимую область. Симптом:
  случайные вертикальные полосы в 1px на весь экран. Лечение: клиппинг
  всех примитивов (cbox/cframe/cline/cdot/cdisc в draw.rs), включая текст.
- Ширину текста мерить только через canvas_string_width — хардкод ширины
  шрифта гарантированно дает налезания при изменении контента.
- Синхронные анимации делать чистыми функциями от счетчика кадров (u32!),
  без состояния: циклы подбирать так, чтобы периоды совпадали математически.

## Каталог

Подан в официальный каталог: PR flipperdevices/flipper-application-catalog#1466 (ветка koloideal/flipjump_1.0 в форке koloideal/flipper-application-catalog).
При обновлении версии: бамп fap_version в c/application.fam + changelog.md, новый PR с новым commit_sha.
Скриншоты для каталога — c/screenshots/ (512x256 landscape, ровно 2 цвета qFlipper, контент боком — такова ориентация фреймбуфера). assets/*.png портретные — только для README.
