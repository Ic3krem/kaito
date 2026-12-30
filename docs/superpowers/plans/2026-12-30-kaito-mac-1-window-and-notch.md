# Kaito for Mac, part 1: split, window, notch mode

> **For agentic workers:** built in one session with superpowers:executing-plans, one task at a time. Checkboxes track it.

**Goal:** the current Windows app unchanged, plus a Mac build that shows the notch, detects a camera notch and lays itself out around it, with pictures from GitHub's Macs.

**Architecture:** `host/mod.rs` keeps the app logic; `host/win` and `host/mac` have the same function names and are chosen at compile time. The camera rectangle is one optional input to shape and layout; `None` gives today's numbers.

**Tech Stack:** Rust 2024, skia-safe, Slint (winit), objc2 / objc2-app-kit, GitHub Actions `macos-26` (Apple chip) and `macos-26-intel` (Intel).

**Spec:** docs/superpowers/specs/2026-12-30-kaito-mac-design.md. Part 2 (signals, menu, chat, backend, agents) and part 3 (package) get their own plans after the owner has seen the look.

## Global constraints

- macOS 14 or newer, Apple chip and Intel. Windows behaviour and look unchanged; its tests stay green.
- Data folder on the Mac: `~/Library/Application Support/Kaito` (`APPDATA` wins when set, as in Kaito.Core, so tests stay isolated).
- Nothing drawn behind the camera. Kaito takes clicks only on its own black shape.
- Push only branch `mac`. No merge, release or WSM install without the owner's yes.

## Review focus

- Lid closed with a monitor attached: no camera, own notch on the monitor.
- Broken screen numbers (strips missing, gap under 80 or over 400): own notch.
- Camera wider than usual (200): both tab groups still fit or wrap.
- A window callback arriving while the app is already handling one: replayed, never a crash.
- An approval request while resting in notch mode: shown, under the camera.

## Task 1: split shared and Windows code

Files: `src/paths.rs` (new: `data() -> PathBuf`, `cache() -> PathBuf`), `host/{mod,win/*}.rs`, `signals/*`, `system/*`, `menu/{ui,win}.rs`, `chat/{mod,win}.rs`, `calendar.rs`, `main.rs`, `Cargo.toml`.

Produces, in both `host::win` and `host::mac`: `Surface::{hide, present}`, `display() -> Display`, `reduced_motion() -> bool`, `cursor() -> (i32, i32)`, `clock_now() -> (u16, u16)`, `set_timer(usize, u32)`, `kill_timer(usize)`, `focus()`, `waker() -> impl Fn(Wake)`, `create() -> Result<(Surface, Surface), String>`, `started()`, `single_instance() -> bool`, `clipboard::{get() -> String, set(&str)}`. Input reaches shared `App` methods.

- [x] Baseline: 176 passed
- [x] Move the code; no logic edits
- [x] Same 176 pass
- [x] Mac side compiles: `cargo check --target aarch64-apple-darwin`
- [ ] Commit

## Task 2: Mac window in own-notch mode

Files: `host/mac/*`, `.github/workflows/test.yml`, `tools/mac-shot.sh`.

- [ ] `NSPanel` (borderless, non-activating, clear, above the menu bar, all Spaces), Skia picture as its layer content
- [ ] mouse, wheel, keys and text input to the shared `App` methods; Ctrl+Option+K
- [ ] CI: Rust tests on both Macs, then the real app runs 30 s and the screen is captured
- [ ] Push `mac`; look at the pictures; commit fixes

## Task 3: notch detection and notch mode

Files: `src/camera.rs` (new), `ink/geometry.rs`, `notch.rs`, `ui/island.rs`, `tests/camera_ui.rs` (new).

Produces: `camera::from_screen(w: f32, inset_top: f32, left: Option<(f32, f32)>, right: Option<(f32, f32)>) -> Option<RectF>` (strips as `(x, width)`), `camera::fake(&str, screen_w: f32) -> Option<RectF>`, `Notch::set_camera(Option<RectF>)`, `Island::set_camera(Option<(f32, f32)>)` (width, height).

- [ ] Tests for detection: `(1512, 32, (0, 663.5), (848.5, 663.5))` gives x 663.5, w 185, h 32; inset 0, missing strip, gap 79 and 401 give `None`
- [ ] Baseline pictures of today's header and tabs before layout changes; identical after, with no camera
- [ ] State tests: rest is exactly the camera; hover shows wings; one click opens; idle strip skipped; full screen keeps it
- [ ] For 185x32, 200x38, 160x28 and every state: no painted text, icon or hit area meets the camera
- [ ] Push; pictures of both modes for the owner
