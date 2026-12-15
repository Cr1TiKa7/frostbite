# Camera path benchmark Implementation Plan

> For agentic workers: executed inline (superpowers:executing-plans). Spec: `docs/superpowers/specs/2026-12-15-camera-path-design.md`.

**Goal:** points set in the running game, an autopilot that steers the character along them with the sticks, measured like a route run.

**Tech Stack:** Rust (`larp-hle` gameinput, `larp-gpu` benchrun and overlay banner), no launcher change.

## Global Constraints
- Nothing is written into the title's memory. The path keys act only when `LARP_BENCH_PATH` is set and neither `LARP_BENCH_RECORD` nor `LARP_BENCH_RUN` is.
- Commit identity `vodka-local-build`; CRLF-safe edits; no push without the owner's yes.
- Deviation from the spec (ruling): a point stores position and the camera's forward vector (6 floats), not yaw/pitch, so no axis convention is baked into the file.

## Review Focus
- F11 pressed far from the first point: refused with a banner, nothing measured.
- A path file with 0 or 1 points, a bad line, NaN: refused, line number named.
- Character stuck (door, crowd): run ends cut short, not counted.
- Focus lost or game exits during a run: partial result, `complete:false`, sticks let go.
- Camera not readable (no viewport source in this build): banner says so, keys do nothing else.

### Task 1: path.rs pure logic
Files: Create `crates/larp-hle/src/modules/gameinput/path.rs` (+ `mod path;` in gameinput.rs).
Produces: `Pose::from_matrix(&[[f32;4];4])->Option<Pose>`, `Point{pos,forward}`, `Path{name,start_point,points}`, `format_path`, `parse_path(&str)->Result<Path,(usize,String)>`, `world_up(&Pose)->[f32;3]`, `steer(&Pose, up, &Point, last:bool, gains)->Steer{left:(f32,f32),right:(f32,f32),distance:f32}`, `Autopilot::{new,tick(now,&Pose)->Drive}` with `Drive::{Steer(Steer,at,of,meters_left), Done, Blocked}`.
Tests: file round trip and bad lines; steering straight ahead / behind / left / right, yaw error sign, pitch sign, last-point taper, works with Z-up and Y-up worlds; reach advances; blocked after 8 s without 1 m progress; start check.

### Task 2: plumbing
`script::drive(Option<[(f32,f32);2]>)` (sticks override from the autopilot, cleared by `disarm`), `larp_gpu::dlssfg::camera_now()`, banner statuses (`Points`, `Walking`, `FarFromStart`, `Blocked`, `NoCamera`), `wrap` builds the engine for `LARP_BENCH_PATH`. Tests: drive overrides and clears; banner texts.

### Task 3: session
`path.rs` session: keys (F12 add, Shift+F12 remove, F11 play/stop), file write after each edit, play = reload, start check within 15 m, `benchrun::begin("path")`, per-poll tick, finish via the shared result writer, hooks in `route::bench_key` and `play_tick`. Tests: pure parts only (key edge, start check).

### Task 4: docs, build
`docs/benchmark.md` section, CHANGELOG entry, release build for the owner, tuning notes (gain env `LARP_BENCH_PATH_YAW`, `LARP_BENCH_PATH_PITCH`).
