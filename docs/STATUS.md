# flipjump — статус разработки (обновлять по ходу)

## Что работает
- Rust монорепа: `rust/core` (15/15 host-тестов) + `rust/fap` (flipperzero 0.16, API 87.1, Momentum mntm-012)
- Игра запускается, играется, рендер вертикальный, рекорд на SD, скорость после замедления лучше
- CI/README обновлены, все закоммичено

## КРИТИЧЕСКИЙ БАГ: зависание при retry/exit после смерти
Симптомы: после проигрыша нажатие OK (retry) или Back виснет всё устройство, помогает только LEFT+BACK ребут.
Зависания при спаме кнопок в игре ушли после убирания format!/CString из draw_callback.
Гипотезы (проверять по порядку):
1. Main thread блокируется в save_high_score (storage file I/O) → GUI-поток вечно ждет мьютекс в draw_callback. Проверка: временно выключить save_high_score и потестить exit/retry.
2. Teardown: порядок gui_remove_view_port/view_port_free/закрытие records; callbacks после teardown.
3. furi_hal_random_get() из main thread — заменить на furi_get_tick() как сид, дешево и исключает HAL.
4. Проверить логи устройства: CLI `log` во время воспроизведения (питон-скрипт слушает /dev/ttyACM0, см. ниже).
Диагностика: `/tmp/flipjump-ufbt-venv/bin/python3` + sys.path.insert(0,'/home/kolo/.ufbt/current/scripts'), FlipperStorage('/dev/ttyACM0'), команда `log` — читать поток во время фриза. Перед заливкой убивать процессы, держащие порт (fuser -k /dev/ttyACM0), иначе заливка виснет.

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
