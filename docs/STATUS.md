# flipjump — статус разработки (обновлять по ходу)

## Что работает
- Rust монорепа: `rust/core` (15/15 host-тестов) + `rust/fap` (flipperzero 0.16, API 87.1, Momentum mntm-012)
- Игра запускается, играется, рендер вертикальный, рекорд на SD, скорость после замедления лучше
- CI/README обновлены, все закоммичено

## РЕШЕНО: зависание устройства (2026-12-06)
Корень: `flipperzero::furi::thread::sleep()` = `furi_delay_us` = ЧИСТЫЙ BUSY-WAIT.
Игровой цикл крутил CPU на 100%, морил голодом input-сервис (кнопки и ребут умирали)
и CLI, при живом GUI-потоке (мигал пульс). Фикс: `sys::furi_delay_ms(16)`.
Подробная история поиска и все инварианты — в AGENTS.md (обязателен к прочтению).

## ГЕЙМПЛЕЙ-ПРАВКИ (приоритет после фикса фриза)
1. Ломающиеся платформы: должны ОТСКОЧИТЬ один раз и ломаться ПОСЛЕ отскока (сейчас ломаются без отскока).
   Реализация: при контакте — обычный bounce + kind=Breakable{broken:true}; платформа помечается,
   визуально трескается/падает, повторных коллизий не дает.
2. Полноценный порт doodle jump: докрутить физику по ощущениям (текущие: GRAVITY 520, JUMP -250, HSPEED 55),
   вероятно добавить: черную дыру/монстров не требовалось — scope: классика+движ+ломкие+пружины.
3. Проверить маппинг стрелок в вертикали (пользователь не подтвердил) — при инверсии поменять Left/Right в input_callback или учесть ViewPortOrientationVerticalFlip.

## Workflow итераций
cd rust && cargo test -p flipjump-core && cargo build --target thumbv7em-none-eabihf -p flipjump-fap --release
fuser -k /dev/ttyACM0; sleep 1; timeout 25 /tmp/flipjump-ufbt-venv/bin/python3 -u /home/kolo/.ufbt/current/scripts/runfap.py -p /dev/ttyACM0 -s target/thumbv7em-none-eabihf/release/flipjump -t /ext/apps/Games/flipjump.fap
Права на порт слетают при переподключении: sudo chmod a+rw /dev/ttyACM0
