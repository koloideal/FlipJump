# flipjump

Doodle Jump для Flipper Zero в вертикальной ориентации (корпус повернут по часовой).

Монорепа:

- `rust/` — актуальная версия на Rust:
  - `core/` — игровая логика без привязки к платформе, host-тесты (`cargo test -p flipjump-core`)
  - `fap/` — платформенный слой для Flipper (no_std, crate `flipperzero` 0.16, API 87.1)
- `c/` — оригинальная C-версия (reference, собирается через ufbt)
- `docs/` — ресерч и заметки
- `assets/` — общие ассеты

## Сборка Rust-версии

```sh
cd rust
rustup target add thumbv7em-none-eabihf
cargo test -p flipjump-core                                    # тесты ядра на хосте
cargo build --target thumbv7em-none-eabihf -p flipjump-fap --release
```

Готовый `.fap`: `rust/target/thumbv7em-none-eabihf/release/flipjump`.
Заливка на устройство: `ufbt` scripts/runfap.py или вручную в `/ext/apps/Games/flipjump.fap`.

## Геймплей

Прыгай по платформам вверх. Статические, движущиеся и ломающиеся платформы,
пружины на части платформ, рекорд сохраняется на SD (`/ext/apps_data/flipjump/highscore`).
Стрелки — движение, OK — старт/рестарт, Back — выход.
