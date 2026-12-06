# AGENTS.md — flipjump

Проект: Doodle Jump для Flipper Zero на Rust, вертикальная ориентация.
Монорепа: `rust/core` (игровая логика, host-тесты), `rust/fap` (платформенный слой),
`c/` (legacy C-версия, reference).

## Сборка и деплой

```sh
cd rust
cargo test -p flipjump-core                                    # тесты ядра на хосте
cargo build --target thumbv7em-none-eabihf -p flipjump-fap --release
# .fap: rust/target/thumbv7em-none-eabihf/release/flipjump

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

## Физика (выстрадано тестами на железе)

GRAVITY=400, JUMP_VELOCITY=-195, HSPEED=55, зазоры платформ 22–38px.
Прыжок ~47px. Правило: максимум зазора всегда заметно меньше высоты прыжка,
иначе появляются непроходимые пропасти (проверено автопилотом в тестах).

## Диагностика фризов (если вернутся)

- Пульс-точка в углу (мигает = главный поток жив) + `i:N` внизу (события ввода).
  i замерла при живом пульсе = умер input-сервис → искать busy-wait/блокировки.
- CLI жив, а приложение виснет = проблема в приложении; CLI мёртв = что-то убило систему.
- Лог устройства: `log` через serial (скрипт-слушатель в /tmp/listen_flipper.py).
- Ребут: LEFT+BACK на 5 сек.
