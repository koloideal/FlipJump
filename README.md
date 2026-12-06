# FlipJump

Doodle Jump для Flipper Zero в вертикальной ориентации (корпус повернут по часовой).
Две идентичные реализации — на Rust и на C, поведение 1 в 1.

Монорепа:

- `rust/` — версия на Rust:
  - `core/` — игровая логика без привязки к платформе, host-тесты (`cargo test -p flipjump-core --target x86_64-unknown-linux-gnu`)
  - `fap/` — платформенный слой для Flipper (no_std, crate `flipperzero`, API прошивки)
- `c/` — версия на C, зеркальная архитектура:
  - `core/` — то же игровое ядро на чистом C
  - `fap/` — платформенный слой (gui/canvas, input pubsub, storage, speaker)
  - `hosttest/` — host-тесты ядра: `gcc -O2 -o test_core test_core.c ../core/game.c -lm && ./test_core`
- `assets/` — общие ассеты

## Сборка

Rust:

```sh
cd rust
rustup target add thumbv7em-none-eabihf
cargo test -p flipjump-core --target x86_64-unknown-linux-gnu
cargo build --target thumbv7em-none-eabihf -p flipjump-fap --release
```

C:

```sh
cd c
ufbt   # dist/flipjump_c.fap
```

Заливка: `scripts/runfap.py` из ufbt или вручную в `/ext/apps/Games/`.
Сохранения у обеих версий общие (`/ext/apps_data/FlipJump/save.txt`).

## Геймплей

Прыгай по платформам вверх. Статические, движущиеся и ломающиеся платформы,
пружины, монетки, враги (в т.ч. бронированные), стрельба. Магазин из 10 скинов,
рекорд и настройки сохраняются на SD. Стрелки — движение и навигация,
OK — старт/выстрел/выбор, Back — пауза/назад.
