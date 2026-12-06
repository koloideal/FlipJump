use flipjump_core::game::MAX_PLATFORMS;
use flipjump_core::{Game, Input, PlatformKind};
use flipjump_core::SCREEN_W;
use flipjump_core::game::PLATFORM_W;

fn main() {
    let dt = 1.0f32 / 60.0;
    let mut g = Game::new(123);
    let mut max_score = 0u32;
    let mut target: Option<usize> = None;
    let mut prev_vy = 0.0f32;
    let mut steps_taken = 0;
    for _ in 0..30_000 {
        steps_taken += 1;
        if prev_vy > 0.0 && g.player.vy < 0.0 {
            target = None;
        }
        prev_vy = g.player.vy;
        if let Some(ti) = target {
            let tp = g.platforms[ti];
            if !tp.active
                || matches!(tp.kind, PlatformKind::Breakable { .. })
                || g.player.y - tp.y > 15.0
            {
                target = None;
            }
        }
        if target.is_none() {
            let mut best_dy = f32::MAX;
            for (i, pl) in g.platforms.iter().enumerate() {
                if !pl.active || matches!(pl.kind, PlatformKind::Breakable { .. }) {
                    continue;
                }
                let dy = pl.y - g.player.y;
                let reach = g.jump_velocity().abs() * 0.85;
                if dy < -2.0 && dy > -reach && dy.abs() < best_dy {
                    best_dy = dy.abs();
                    target = Some(i);
                }
            }
            if target.is_none() {
                let mut bd = f32::MAX;
                for (i, pl) in g.platforms.iter().enumerate() {
                    if !pl.active || matches!(pl.kind, PlatformKind::Breakable { .. }) {
                        continue;
                    }
                    let dy = pl.y - g.player.y;
                    if dy > 0.0 && dy < bd {
                        bd = dy;
                        target = Some(i);
                    }
                }
            }
        }
        let input = if let Some(i) = target {
            let pl = g.platforms[i];
            let t = pl.x + PLATFORM_W / 2.0;
            let mut dx = t - g.player.x;
            if dx > SCREEN_W / 2.0 {
                dx -= SCREEN_W;
            } else if dx < -SCREEN_W / 2.0 {
                dx += SCREEN_W;
            }
            Input { left: dx < -1.0, right: dx > 1.0 }
        } else {
            Input::default()
        };
        g.step(input, dt);
        max_score = max_score.max(g.score);
        if g.is_dead() {
            break;
        }
        let _ = MAX_PLATFORMS;
    }
    println!("rust autopilot max_score: {} steps: {}", max_score, steps_taken);
}
