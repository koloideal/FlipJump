![banner](assets/banner.png)

**FlipJump** is a Doodle Jump adaptation for Flipper Zero in vertical orientation (device rotated clockwise). One game, two implementations — **Rust** and **C** — with behaviorally identical gameplay, verified by simulation.

[![Build](https://github.com/koloideal/FlipJump/actions/workflows/build.yml/badge.svg)](https://github.com/koloideal/FlipJump/actions/workflows/build.yml)

---

## ✨ Features

- **Endless vertically-scrolling jumper**: static, moving and breakable platforms, springs, coins
- **Infinite linear difficulty**: gravity, jump physics, gaps and enemy count scale with score — the game is provably always beatable, verified by an autopilot simulation up to 50,000 points
- **Combat**: shoot enemies mid-flight; armored enemies take two hits at high scores
- **10 unlockable skins** in the coin shop — from ghost and robot to skull and UFO
- **Persistent saves** on SD card: high score, coins, skins, sound/vibro settings
- **Reachability by construction**: the platform generator chains spawns within physically coverable horizontal distance — no impossible jumps, ever

## 🦀➕ C — Dual Implementation

The game exists twice: as a `no_std` Rust crate and as a pure C application, sharing the architecture (`core` platform-independent logic + `fap` platform layer). Same physics constants, same xorshift RNG, same rendering — an autopilot playing both cores scores identically on the same seed. Saves are interchangeable.

## 📥 Installing

Download the `.fap` (Rust or C build — your choice, they're identical) from [Actions](../../actions) artifacts or build it yourself, then copy it to `apps/Games/` on your Flipper's SD card. Built for **Momentum firmware** (API 87.1).

## 🔨 Building

Rust:

```console
cd rust
cargo build --target thumbv7em-none-eabihf -p flipjump-fap --release
```

C (requires [ufbt](https://github.com/flipperdevices/flipperzero-ufbt)):

```console
ufbt update --index-url=https://up.momentum-fw.dev/firmware/directory.json
cd c && ufbt
```

Run the core tests on the host:

```console
cd rust && cargo test -p flipjump-core --target x86_64-unknown-linux-gnu
cd c/hosttest && gcc -O2 -o test_core test_core.c ../core/game.c -lm && ./test_core
```

## 🎮 Controls

- **D-pad** (rotated): move, navigate menus
- **OK**: start, shoot, select
- **Back**: pause, back, exit

---

*powered by kolo*
