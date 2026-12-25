# Hustler Engine and Frostbite Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Hustler is selectable as a second engine, and the launcher is called Frostbite with DodgerBlue accents.

**Architecture:** Hustler lives in its own Cargo workspace. The launcher gets one module, `hustler.rs`, with state, setup steps and start command. The existing runner executes them. VODKA's command building is not touched.

**Tech Stack:** Rust, Tauri 2, TypeScript, PowerShell, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-25-hustler-engine-design.md`

## Global Constraints

- VODKA stays the default. With `engine = vodka` every command and environment is the same as before.
- Saves are never deleted. Hustler does not start when the first backup of existing saves fails.
- No file made from the game, and no file of Microsoft or NVIDIA, goes into a package.
- Accent `#1e90ff`. Text on it is dark. Text contrast is at least 4.5:1.
- Every new interface string is in all 14 locales.
- File names, Tauri identifier and settings folder stay.

## Review Focus

- Hustler replaces its own process at the first start: the launcher must not report the game as ended.
- The game opens a browser: the session must still end with the game, and Stop must not close the browser.
- An inherited `LARP_*` variable of the user must not reach Hustler.
- The game or the engine is updated after setup: the state must go back to "needs setup".
- The engine folder is a link to somewhere else: removal must refuse.

### Task 1: Engine source

- [x] Import CoinTosser `9defafe` to `engines/hustler`, `UPSTREAM.md`, progress lines, panel colours.
- [x] Release build passes, and so do the tests except two that fail in the unmodified source too (named in `scripts/check.ps1`). No imported file is ignored by git.

### Task 2: Backend

**Files:** create `launcher/src-tauri/src/hustler.rs`, `platform/windows/job.rs`; modify `config.rs`, `process.rs`, `process/runner.rs`, `platform/*/launch.rs`, `save_import.rs`, `save_import/backup.rs`, `main.rs`.

**Interfaces:**
- `Config.engine: String` (`vodka` | `hustler`), `Config::hustler(&self) -> bool`
- `Kind::Engine`
- `hustler::state(&Config) -> Status { state, detail, folder }`, `hustler::steps(&Config, root) -> Result<Vec<Step>>`, `hustler::play(&Config, root, nvidia) -> Result<Command>`, `hustler::remove(&Config, root) -> Result<()>`
- `RunningChild::spawn(cmd, installation, family: bool)`

- [x] Tests first: unknown engine becomes `vodka`; engine is not part of a shared profile; states; steps skipped when done; environment; removal keeps saves and refuses links; process family ends on Stop and outlives its first process.
- [x] Implement, then `cargo test --locked`.

### Task 3: Frontend

- [x] Engine switch and setup card on Play, note on settings without effect, removal under Runtimes, benchmark note, VRAM hidden. Not on Linux.
- [x] Node tests for the switch, the card states and what Play starts.

### Task 4: Frostbite and DodgerBlue

- [x] Name in source, locales, Rust messages and tests. Theme tokens, splash, frame, icons, overlay. Manual update mode.

### Task 5: Packaging and CI

- [x] `build-release.ps1 -WithHustler`, content rules with tests, CI scope `Hustler`.

### Task 6: Checks

- [ ] All suites, screenshot of the real launcher, vault notes.
