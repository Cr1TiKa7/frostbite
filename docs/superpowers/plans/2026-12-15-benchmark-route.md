# Benchmark route Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Record a route through the capital once, ship it with the release, and let anyone replay it so two builds can be compared with trustworthy numbers.

**Architecture:** The layer gets (a) a recorder that writes the pad state the title reads as a route file, (b) a player that replays a route through the existing input script engine, started by a hotkey after a scene check, and (c) a collector fed from the per-present hook that writes `bench-*.csv/json`. A Python tool compares result folders. The launcher gets a Benchmark button; the release ZIP gets `benchmark/`.

**Tech Stack:** Rust (`larp-gpu`, `larp-hle`, launcher `src-tauri`), TypeScript launcher UI, Python 3 standard library, PowerShell packaging.

**Spec:** `docs/superpowers/specs/2026-12-15-benchmark-route-design.md`

## Global Constraints

- Commits use env `GIT_AUTHOR_NAME=vodka-local-build GIT_AUTHOR_EMAIL=local@localhost GIT_COMMITTER_NAME=vodka-local-build GIT_COMMITTER_EMAIL=local@localhost`; messages end with `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.
- Never push, tag or release without Pascal's yes. Never touch `G:\VODKA` (installed copy) without asking.
- No save game, no game data in the repo or the ZIP. A route file holds only button, stick and trigger lines, a header and a fingerprint.
- Route times are `<seconds>s` since the start key, never frame numbers.
- Replay logs at most once per second and writes files only at the end; the recorder writes only when the state changes.
- Frame cap, resolution, upscaler, frame generation and RT are part of every result; the compare tool refuses to compare runs that differ in them.
- A run with pipelines being compiled (`crate::pipeline::making() > 0`) in any measured frame is flagged `making_frames > 0`.
- Locale `.ts` files are written with LF. Keep `Cargo.lock` files consistent (`--locked` must pass).
- Hitch threshold for counting is 36 ms (`HITCH_US = 36_000`), the value `ab.ps1` uses.

## Review Focus

- Start key pressed at the wrong place: the run is refused with a message, nothing is written, no numbers.
- Game closed or window loses focus during replay: partial results are written with `complete: false` and the compare tool excludes them.
- Route file with a bad line, a missing header or a fingerprint that is empty: refused with the line number, the game starts normally.
- Replay started twice (key pressed again mid-route): ignored, the first run continues.
- Output folder not writable or disk full: logged as a warning, the game keeps running.

---

### Task 1: Statistics core (`larp-gpu`)

**Files:**
- Create: `crates/larp-gpu/src/benchrun.rs`
- Modify: `crates/larp-gpu/src/lib.rs` (add `pub mod benchrun;`)
- Test: unit tests inside `benchrun.rs`

**Interfaces:**
- Produces:
  - `pub const HITCH_US: u32 = 36_000;`, `pub const WARMUP_SECONDS: u32 = 5;`, `pub const GATE_SECONDS: u32 = 3;`, `pub const GATE_TOLERANCE: f64 = 0.20;`
  - `pub struct Sample { pub dt_us: u32, pub draws: u32, pub prep_us: u32, pub making: bool }`
  - `pub struct Row { pub second: u32, pub frames: u32, pub avg_ms: f64, pub worst_ms: f64, pub prep_ms: f64, pub draws: u32, pub hitches: u32 }` (`prep_ms` and `draws` are medians of the second)
  - `pub struct Summary { pub frames: u32, pub seconds: f64, pub avg_fps: f64, pub low1_fps: f64, pub low01_fps: f64, pub prep_ms: f64, pub hitches: u32, pub making_frames: u32 }`
  - `#[derive(Default)] pub struct Collector`; `fn push(&mut self, s: Sample)`; `fn rows(&self) -> Vec<Row>`; `fn summary(&self, skip_seconds: u32) -> Summary`; `fn fingerprint(&self, seconds: u32) -> Vec<u32>` (draws per second of the first `seconds` rows)
  - `pub fn scene_matches(reference: &[u32], live_draws_median: u32) -> bool`

- [ ] **Step 1: Write failing tests** in `benchrun.rs`:
  - `rows_group_frames_by_elapsed_second`: 60 samples of `dt_us: 16_667` give 1 row with `frames == 60`, `avg_ms` within 0.01 of 16.667.
  - `lows_use_the_99th_and_99_9th_percentile_frame_time`: 1000 samples, 990 at 10 ms and 10 at 50 ms; assert `low1_fps == 100.0` (99th percentile of 1000 sorted samples is index 989, 10 ms) and `low01_fps == 20.0` (index 998, 50 ms).
  - `summary_skips_the_warmup_seconds`: first 5 s at 100 ms frames, then 5 s at 10 ms; `summary(5).avg_fps` is 100.0.
  - `hitches_count_frames_at_or_over_36_ms` (36_000 counts, 35_999 does not).
  - `making_frames_counts_frames_with_pipelines_compiling`.
  - `fingerprint_is_draws_per_second_of_the_first_seconds`.
  - `scene_matches_within_twenty_percent_of_the_reference_median`: reference `[4800, 4900, 5000]`, live 4000 matches (≥ 0.8 × 4900 = 3920), live 3900 does not, live 5880 matches, 5900 does not; empty reference never matches.
- [ ] **Step 2: Run** `cargo test --locked -p larp-gpu --lib benchrun::` — Expected: FAIL (module missing).
- [ ] **Step 3: Implement** the types above. Percentile index is `((n - 1) as f64 * share).round()` over ascending sorted `dt_us` (same rule as `intervals_line` in `host.rs`); `low1_fps = 1e6 / p99_us`, `low01_fps = 1e6 / p99.9_us`. Seconds are cumulative `dt_us / 1_000_000`.
- [ ] **Step 4: Run** the same command — Expected: PASS.
- [ ] **Step 5: Commit** `git add crates/larp-gpu/src/benchrun.rs crates/larp-gpu/src/lib.rs` — "bench: statistics core for the benchmark route".

### Task 2: Measuring state, hook and result files (`larp-gpu`)

**Files:**
- Modify: `crates/larp-gpu/src/benchrun.rs`, `crates/larp-gpu/src/host.rs` (`Meter::frame`, where `dt_us`, `frame_draws`, `h_us[HITCH_PREP]` exist; also needs `crate::pipeline::making()`)
- Test: unit tests in `benchrun.rs`

**Interfaces:**
- Consumes: Task 1 types.
- Produces:
  - `pub fn start_gate(reference: Vec<u32>)` – begins collecting live draws for `GATE_SECONDS`.
  - `pub fn gate_result() -> Option<bool>` – `None` while collecting, then `Some(scene_matches(..))` once (takes `median draws` of the gate window).
  - `pub fn begin(label: &str)` – starts the measured run; ignored if one is active.
  - `pub fn feed(dt_us: u32, draws: u32, prep_us: u32, making: bool)` – cheap no-op while idle (one relaxed atomic load).
  - `pub fn active() -> bool`
  - `pub fn finish(complete: bool, settings: &[(String, String)], dir: &std::path::Path) -> std::io::Result<std::path::PathBuf>` – writes `bench-<unix seconds>.csv` (header `second,frames,avg_ms,worst_ms,prep_ms,draws,hitches`) and `bench-<unix seconds>.json`, returns the json path. JSON keys: `label`, `complete`, `frames`, `seconds`, `avg_fps`, `low1_fps`, `low01_fps`, `prep_ms`, `hitches`, `making_frames`, `warmup_seconds`, `settings` (object of the pairs); written by hand, strings escaped for `"` and `\`. The summary in both files skips the first `WARMUP_SECONDS` seconds (`summary(WARMUP_SECONDS)`); the CSV keeps every second.

- [ ] **Step 1: Write failing tests:** `json_has_the_summary_and_the_settings` (writes to a temp dir, reads back, checks `"complete": true` and a setting pair), `csv_has_one_row_per_second_and_the_header`, `feed_is_ignored_while_idle`, `begin_twice_keeps_the_first_run`, `gate_waits_three_seconds_then_decides`, `incomplete_run_is_marked_complete_false`.
- [ ] **Step 2: Run** `cargo test --locked -p larp-gpu --lib benchrun::` — Expected: FAIL.
- [ ] **Step 3: Implement** with one `static STATE: Mutex<Option<Active>>` plus `static ACTIVE: AtomicBool`. In `Meter::frame` call `crate::benchrun::feed(dt_us, frame_draws.min(u32::MAX as _) as u32, h_us[HITCH_PREP].min(u32::MAX as _) as u32, crate::pipeline::making() > 0)` inside the `if let Some(before) = self.presented.replace(now)` block, after `dt_us` is computed. Gate samples use the same `feed` while the gate is open.
- [ ] **Step 4: Run** the tests, then `cargo build -p larp` — Expected: PASS and builds.
- [ ] **Step 5: Commit** — "bench: collect frames per present and write result files".

### Task 3: Route file format (`larp-hle`)

**Files:**
- Create: `crates/larp-hle/src/modules/gameinput/route.rs`
- Modify: `crates/larp-hle/src/modules/gameinput.rs` (add `mod route;`), `crates/larp-hle/src/modules/gameinput/script.rs` (`Step`, `What`, `When`, `parse` become `pub(super)`)
- Test: unit tests in `route.rs`

**Interfaces:**
- Produces:
  - `pub(super) struct Route { pub name: String, pub start_point: String, pub fingerprint: Vec<u32>, pub steps: Vec<script::Step> }`
  - `pub(super) fn parse_route(text: &str) -> Result<Route, (usize, String)>`
  - `pub(super) fn format_route(route: &Route, build: &str) -> String`
  - Format: header comment lines `# bench name: <text>`, `# bench start: <text>`, `# bench build: <text>`, `# bench fingerprint: 4800 4750 ...`, then the step lines of `script.rs` (`<seconds>s <what>`). Header lines are plain comments to the old parser, so a route is also a valid `LARP_INPUT_SCRIPT`.

- [ ] **Step 1: Write failing tests:** `a_route_round_trips` (format then parse equals), `header_is_comment_lines_the_script_parser_accepts` (`script::parse(&format_route(..))` is Ok), `missing_fingerprint_is_refused_with_line_one`, `bad_step_names_its_line`, `frame_times_are_refused` (`f120 press A` in a route → error, routes use seconds).
- [ ] **Step 2: Run** `cargo test --locked -p larp-hle --lib gameinput::route::` — Expected: FAIL.
- [ ] **Step 3: Implement.** `What` already has `Display` (`stick l 0.5 1`); format a step as `{seconds:.3}s {what}`. `Press` is written as `down`/`up` pairs by the recorder, so only those, `stick` and `trigger` are written.
- [ ] **Step 4: Run** the tests — Expected: PASS.
- [ ] **Step 5: Commit** — "bench: route file format on top of the input script".

### Task 4: Recorder and start key (`larp-hle`)

**Files:**
- Modify: `crates/larp-hle/src/modules/gameinput/route.rs`, `crates/larp-hle/src/modules/gameinput.rs` (`Hub::poll` after `let (pad, keys) = menu_input(...)`; key handling next to `perf_key`)
- Test: unit tests in `route.rs`

**Interfaces:**
- Consumes: Task 3, `larp_gpu::benchrun`.
- Produces:
  - `pub(super) fn observe(pad: &PadState, now: Instant)` – cheap no-op unless recording.
  - `pub(super) fn bench_key(keys: Vec<KeyState>) -> Vec<KeyState>` – consumes the start/stop key (`const BENCH_KEY: u8 = 0x7A` F11; before using it, `grep -rn "0x7A\|0x7a" crates apps` and pick another free F-key if taken) and removes it from the keys the title sees, like `perf_key`.
  - Env `LARP_BENCH_RECORD=<file>` arms recording; refused (warning) when `LARP_INPUT_SCRIPT` is also set.
  - Pure part: `struct Recorder { fn new(start: Instant) -> Self; fn observe(&mut self, pad: &PadState, now: Instant); fn finish(self, name: &str, start_point: &str, build: &str, fingerprint: Vec<u32>) -> String }`.

- [ ] **Step 1: Write failing tests:** `unchanged_state_writes_nothing`, `a_button_change_writes_down_and_up_lines_with_seconds`, `a_stick_moves_below_0_02_are_not_written` (changes under 0.02 on both axes are skipped, the first change after a skip is written), `stick_back_to_zero_is_written_as_0_0`, `trigger_changes_follow_the_same_step_rule`.
- [ ] **Step 2: Run** `cargo test --locked -p larp-hle --lib gameinput::route::` — Expected: FAIL.
- [ ] **Step 3: Implement** the pure `Recorder`, then the wiring. First key press while `LARP_BENCH_RECORD` is set starts recording and `larp_gpu::benchrun::begin("record")`; the second stops, takes `fingerprint(GATE_SECONDS.max(10))` from the collector (add `pub fn take_fingerprint(seconds: u32) -> Vec<u32>` to `benchrun.rs` for this), writes the file named by the env var, logs the path.
- [ ] **Step 4: Run** the tests, `cargo build -p larp` — Expected: PASS.
- [ ] **Step 5: Manual check with Pascal (keyboard and mouse).** Record 20 s once with the keyboard and mouse only, once with a pad. Open both files. Expected: the pad file has stick lines; if the keyboard/mouse file is empty or lacks camera movement, record that fact in the spec's "Recording" section ("pad only") and in the launcher help text of Task 8; do not build a keyboard recorder.
- [ ] **Step 6: Commit** — "bench: record the pad state the title reads".

### Task 5: Player, scene check and end of run (`larp-hle`)

**Files:**
- Modify: `crates/larp-hle/src/modules/gameinput/script.rs`, `crates/larp-hle/src/modules/gameinput/route.rs`, `crates/larp-hle/src/modules/gameinput.rs`
- Test: unit tests in `route.rs` and `script.rs`

**Interfaces:**
- Consumes: Tasks 2 and 3.
- Produces:
  - `script::arm(steps: Vec<Step>)` – a process-wide pending slot; `Scripted::advance` takes it, sets `started = Instant::now()` and `pending = steps`. `script::wrap` creates a `Scripted` (empty script) when `LARP_BENCH_RUN` is set, so slot 0 is connected for replay.
  - `route::play_tick(now: Instant)` – called every poll; drives the states `Idle → Gating → Playing → Done`.
  - Env `LARP_BENCH_RUN=<route file>`; `LARP_BENCH_EXIT=1` closes the game after the files are written (use the same exit path `lifecycle::end()` uses for a normal quit; find it with `grep -n "fn end" crates/larp-hle/src/modules/lifecycle.rs`).
  - Results go to `<exe dir>/benchmark-results/`.

- [ ] **Step 1: Write failing tests:** `armed_steps_count_from_the_arm_moment_not_process_start` (script.rs), `a_second_start_key_while_gating_or_playing_is_ignored`, `scene_mismatch_ends_in_idle_without_files`, `route_end_is_last_step_time_plus_two_seconds`, `focus_loss_or_exit_ends_the_run_incomplete` (state machine tests with an injected clock and injected `gate_result`).
- [ ] **Step 2: Run** `cargo test --locked -p larp-hle --lib gameinput::` — Expected: FAIL.
- [ ] **Step 3: Implement.** On the start key in `Idle`: `benchrun::start_gate(route.fingerprint.clone())`, state `Gating`. When `gate_result()` is `Some(false)`: warn "benchmark: not at the start point (...)", back to `Idle`. When `Some(true)`: `benchrun::begin(&route.name)`, `script::arm(route.steps.clone())`, state `Playing`. At route end: `benchrun::finish(true, &settings(), dir)`; set diagnostics env (`LARP_SUBMIT_STAGES=1`, `LARP_CARD_TIMES=1`, `LARP_HITCH_MS=36`) before the game starts, in the launcher (Task 8), not here. `settings()` returns pairs `frame_rate_cap`, `output_resolution`, `upscaler`, `frame_generation`, `ray_tracing`, `build` – find each accessor with `grep -rn "configure_fps\|output_size\|upscaler" crates/larp-gpu/src | head`; an unavailable value is the string `unknown`.
- [ ] **Step 4: Run** the tests, then `cargo build -p larp` — Expected: PASS.
- [ ] **Step 5: Commit** — "bench: replay a route after a scene check".

### Task 6: Compare tool (Python)

**Files:**
- Create: `scripts/bench_compare.py`, `scripts/tests/test_bench_compare.py`

**Interfaces:**
- Produces: `load_run(json_path: str) -> dict` (adds `rows` from the sibling `.csv`), `settings_differ(a: dict, b: dict) -> list[str]` (keys whose values differ), `fingerprint_distance(a_rows: list[dict], b_rows: list[dict]) -> float` (median of `abs(a.draws - b.draws) / max(a.draws, b.draws)` over common seconds), `compare(a_runs, b_runs, max_distance=0.25) -> dict` with `excluded` (list of `{path, reason}`), `a`/`b` (`median_avg_fps`, `spread_fps` = max − min of run medians), `difference_fps`, `interval` (bootstrap, 2000 draws, seed 1, 95 %), and `refused` (settings that differ). CLI: `python -B scripts/bench_compare.py A_DIR B_DIR [--out report.json]`.

- [ ] **Step 1: Write failing tests** (`unittest`): `settings_that_differ_refuse_the_comparison`, `incomplete_runs_are_excluded`, `runs_with_compiling_pipelines_are_excluded`, `a_run_far_from_the_others_in_draws_is_excluded`, `two_runs_of_the_same_numbers_give_zero_difference`, `difference_and_interval_for_a_known_shift` (all runs of B 5 fps above A: difference 5.0, interval contains 5.0).
- [ ] **Step 2: Run** `python -B -m unittest discover -s scripts/tests -p test_bench_compare.py` — Expected: FAIL.
- [ ] **Step 3: Implement** with the standard library only (`json`, `csv`, `statistics`, `random`, `argparse`). Fingerprint exclusion compares each run against the median run (the run with the smallest summed distance to all others).
- [ ] **Step 4: Run** the same command — Expected: PASS.
- [ ] **Step 5: Commit** — "bench: compare tool for result folders".

### Task 7: Ship the route in the release ZIP

**Files:**
- Modify: `scripts/build-release.ps1` (`$subfolders`, `$copies`), `scripts/tests/build-release.ps1`
- Create: `benchmark/README.txt` (placeholder text until Task 9 adds the route)

**Interfaces:**
- Consumes: nothing from layer tasks. Produces: ZIP content `benchmark/capital.route`, `benchmark/README.txt` (route is added in Task 9; the packager must tolerate its absence only until Task 9, then require it).

- [ ] **Step 1: Write failing check** in `scripts/tests/build-release.ps1`: the produced `vodka-win64.zip` contains `benchmark/README.txt`.
- [ ] **Step 2: Run** `pwsh -NoProfile -File scripts/tests/build-release.ps1` — Expected: FAIL on the new check.
- [ ] **Step 3: Implement:** add `'benchmark' = '^(capital\.route|README\.txt)$'` to `$subfolders` and the two files to `$copies` (`'benchmark/README.txt' = 'benchmark\README.txt'`, and `capital.route` once it exists in Task 9).
- [ ] **Step 4: Run** the same command — Expected: "Release packaging checks passed."
- [ ] **Step 5: Commit** — "release: package the benchmark folder".

### Task 8: Launcher Benchmark button

**Files:**
- Create: `launcher/src-tauri/src/benchrun.rs`
- Modify: `launcher/src-tauri/src/main.rs` (register command), `launcher/src-tauri/src/process.rs` (reuse the game start with extra env; read it first), `launcher/src/pages/` (a Benchmark card on the existing test page; read how `benchtest` is rendered), `launcher/src/locales/*.ts` (new strings, all 14 languages, LF)
- Test: Rust unit test in `benchrun.rs`; `launcher/tests/localization.test.mjs` must stay green

**Interfaces:**
- Produces: `pub(crate) fn env_for(route: &Path) -> Vec<(&'static str, String)>` returning `LARP_BENCH_RUN=<route>`, `LARP_BENCH_EXIT=1`, `LARP_SUBMIT_STAGES=1`, `LARP_CARD_TIMES=1`, `LARP_HITCH_MS=36`; tauri command `benchmark_start` (starts the game with that env) and `benchmark_results` (lists `benchmark-results/*.json` summaries for the UI).

- [ ] **Step 1: Write failing test:** `env_for_sets_the_route_and_the_diagnostics_and_exit`.
- [ ] **Step 2: Run** `cd launcher/src-tauri && cargo test benchrun::` — Expected: FAIL.
- [ ] **Step 3: Implement** the module and the UI card: title "Benchmark", the start-point text from the route header (read `# bench start:`), a Start button, and a results list (avg fps, 1 % low, hitches, a warning for `making_frames > 0` or `complete: false`). Translate every new string; locale files LF.
- [ ] **Step 4: Run** `cargo test` in `launcher/src-tauri`, `corepack pnpm test` and `corepack pnpm build` in `launcher` — Expected: all PASS.
- [ ] **Step 5: Commit** — "launcher: Benchmark card".

### Task 9: Record the real route, measure the spread, document (with Pascal)

**Files:**
- Create: `benchmark/capital.route`, update `benchmark/README.txt`, `docs/benchmark.md`
- Modify: `scripts/build-release.ps1` (`capital.route` becomes required), `CHANGELOG.md` (next section)

- [ ] **Step 1: Pascal records.** Build with `cargo build --release -p larp`, set `LARP_BENCH_RECORD=<repo>\benchmark\capital.route`, load the save, stand at the start point, press F11, walk the route through the capital (3 to 5 minutes), press F11. Write `# bench start:` text and add a screenshot name to the README.
- [ ] **Step 2: Replay five times** on the same build with `LARP_BENCH_RUN`, each from the same start point.
- [ ] **Step 3: Run** `python -B scripts/bench_compare.py runs-a runs-b` with the five runs split 3/2. Expected: difference within the spread; record the spread in `docs/benchmark.md` as the minimum difference worth claiming.
- [ ] **Step 4: Make the route required** in the packager, rerun `pwsh -NoProfile -File scripts/tests/build-release.ps1`.
- [ ] **Step 5: Commit** — "bench: the capital route, measured spread and how to use it". Release only with Pascal's yes.
