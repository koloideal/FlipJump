![banner](assets/banner.png)

**FlipJump** is a Doodle Jump adaptation for Flipper Zero in vertical orientation (device rotated clockwise). One game, two implementations — **Rust** and **C** — with behaviorally identical gameplay, verified by simulation.

[![Build](https://github.com/koloideal/FlipJump/actions/workflows/build.yml/badge.svg)](https://github.com/koloideal/FlipJump/actions/workflows/build.yml)

---

## 📱 Screenshots

<table>
  <tr>
    <td><img src="assets/menu.png" width="180"></td>
    <td><img src="assets/game.png" width="180"></td>
  </tr>
  <tr>
    <td><img src="assets/skins.png" width="180"></td>
    <td><img src="assets/settings.png" width="180"></td>
  </tr>
</table>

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

Download the `.fap` from the [latest release](../../releases) or build it yourself, then copy it to `apps/Games/` on your Flipper's SD card. Built for the latest official firmware (API 88.x). On other firmware versions the loader may show a one-tap "Continue" warning — the Flipper loader requires the app's API major to match the firmware's exactly, so no single `.fap` can cover every firmware family. The Apps Catalog builds per-firmware and never shows warnings.

## 🔨 Building

Rust:

```console
cd rust
cargo build --target thumbv7em-none-eabihf -p flipjump-fap --release
```

C (requires [ufbt](https://github.com/flipperdevices/flipperzero-ufbt)):

```console
ufbt update --channel release
cd c && ufbt
```

Run the core tests on the host:

```console
cd rust && cargo test -p flipjump-core --target x86_64-unknown-linux-gnu
cd c/hosttest && gcc -O2 -o test_core test_core.c ../core/game.c -lm && ./test_core
```

---

<p align="center"><i>powered by kolo 🦀</i></p>
