# Handover: Frostbite benchmark route (state of 15 December 2026)

For an agent taking over. Read this first, then `docs/benchmark.md` (how the benchmark works), the design
`docs/superpowers/specs/2026-12-15-benchmark-route-design.md` and the plan
`docs/superpowers/plans/2026-12-15-benchmark-route.md`. The owner writes German; answer in German, keep it short.

## What this project is

VODKA/Frostbite is a Windows x64 compatibility layer (HLE) for an Xbox title. This checkout is the fork
`Cr1TiKa7/frostbite` (git remote `frostbite`, public). Upstream is `skuza-oss/vodka` (remote `origin`):
never push there, never merge into local `main` (it tracks upstream). Crates: `larp-gpu`, `larp-hle`,
`larp-shader`, `larp-game`, ...; launcher in `launcher/` (Tauri, Rust in `launcher/src-tauri`, TypeScript in
`launcher/src`).

## Where things stand

- Branch `benchmark-route` (19 commits on top of the old `frostbite/main` = `762298bf`). It was merged into
  `frostbite/main` as a fast-forward and the annotated tag `v0.1.4` was pushed on the same commit, with the
  owner's yes ("ja sollst du", 15 December). The release workflow builds it (about 20 min): check the run on
  GitHub (Actions, workflow "release") and the release page https://github.com/Cr1TiKa7/frostbite/releases/tag/v0.1.4
  for `vodka-win64.zip` and `SHA256SUMS.txt`. If the run failed, read its log first; do not retag without asking.
- Released before: v0.1.3 (tag on `762298bf`, run 49509058948).
- The release went out **before** the owner had tested a replay in the real game (see open work item 1).
- A local build of 0.1.4 sits in `dist/vodka-win64.zip` (build ID `7cc5af24069a-20261215120202`, SHA-256
  `bf9839c9...2d4d2731e19`); the workflow build has its own ID and checksum.

## The feature

A recorded route plays by itself and is measured, so two builds can be compared.

- Record: start the launcher from a shell with `LARP_BENCH_RECORD=<path to capital.route>`, press Play, load
  the game, stand at the start point, **F11** starts and stops. A red `REC m:ss` banner shows at the top.
- Play: launcher, System page, "Benchmark" card, "Start benchmark" (shown only if `benchmark/capital.route`
  exists next to `vodka.exe`). The user picks Continue in the game's menu, stands still, presses F11. The layer
  compares the scene for 3 s with the route's fingerprint (draws per second, within 20 percent), refuses a wrong
  start, then replays the inputs, writes `benchmark-results/bench-<unix>.json` and `.csv` and closes the game
  (`LARP_BENCH_EXIT=1`).
- Compare: `python -B scripts/bench_compare.py <runs-a> <runs-b>` (median, spread, bootstrap interval; leaves
  out incomplete runs, runs with pipelines compiling and scene outliers; refuses runs with different settings).
- Every benchmark start unpacks `benchmark/save.zip` into `<data folder>-benchmark` (next to the real data
  folder, `settings.ini` copied) and runs the game with that folder. The owner's real saves are only read for
  `settings.ini`, never changed. The same swap happens for Play while `LARP_BENCH_RECORD` is set in the
  launcher's environment.
- The shipped route is `benchmark/capital.route` (name fixed by launcher and layer). It is the owner's recording
  **from the motel to the quarry**, 41 s long, not through the busy capital. `# bench start:` in its header holds
  the start text shown on the card.

Code map: `crates/larp-gpu/src/benchrun.rs` (statistics, engine, result files, banner statuses),
`crates/larp-hle/src/modules/gameinput/route.rs` (route format, recorder, player, scene gate, banner calls),
`.../gameinput/script.rs` (input script engine, `arm` and `disarm`), hook in `crates/larp-gpu/src/host.rs`
(`Meter::frame`), launcher `launcher/src-tauri/src/benchrun.rs` and `launcher/src/pages/benchmark.ts`,
packaging in `scripts/build-release.ps1` (+ test `scripts/tests/build-release.ps1`), updater allowlist
`launcher/src-tauri/src/updater.rs` (`allowed_release_entry`).

## Open work (in this order)

1. **Replay test in the real game.** The owner has not yet reported the result of a replay. Needs: launcher
   started without `LARP_BENCH_RECORD`, Start benchmark, F11 at the motel. Unknown until then: does the 3 s
   scene gate separate the start point from other places; does the replayed pad input move the character like
   the original; does the route finish and write a result; does the banner show the phases.
2. Replay five times, then run `bench_compare.py` on the results to measure the spread of one build against
   itself. Write the spread into `docs/benchmark.md`. A difference smaller than that spread is noise.
3. Make `capital.route` and `save.zip` required in the packager (today `build-release.ps1` copies them only
   if they exist in the checkout; the packaging test fixture lists both).
4. The route is short (about 36 s measured after the 5 s warm-up). The owner may want 2 to 3 minutes, and a
   second route through the busy capital (would need launcher support for a second route name).
5. NPC collisions: the owner asked whether the route can ignore collisions with pedestrians. Nothing in the
   code does that. `LARP_CROWD_DENSITY` and `LARP_TRAFFIC_DENSITY` (0 to 150 percent, `crates/larp-hle/src/population.rs`)
   only change the amount of people. A real collision switch would be a patch of the game binary (see
   `crates/larp-ultrawide/src/patches.rs` for how patches by address work) and needs reverse engineering first.
   Wait for the replay spread (item 2) before deciding. The owner has not yet answered whether to pursue it.
6. Releases need the owner's yes each time. How 0.1.4 was done: push `benchmark-route:main` to `frostbite` (fast-forward), tag `vX.Y.Z` annotated on that commit, push the tag. The workflow
   `.github/workflows/release.yml` (about 20 min) needs the version in `apps/larp/Cargo.toml`,
   `launcher/src-tauri/Cargo.toml`, `launcher/package.json`, `tauri.conf.json`, both `Cargo.lock` larp packages
   and the top `## 0.1.4` heading of `CHANGELOG.md` to agree (they do).
7. Deferred minors from the whole-branch review (ledger in `.superpowers/sdd/2026-12-15-benchmark-route/progress.md`,
   git-ignored, may be gone): gate has no focus check or timeout; a BOM at the start of a route file refuses it;
   `finish` writes files under the engine lock and the csv before the json (a full disk can leave a truncated
   json that makes `bench_compare` abort); cosmetic `LARP_*` variables are compared; `escape()` in the json
   writer does not escape control characters; "1 % low" is the 99th percentile frame time; the spec promised
   frame-time comparison in bins of equal draw count.
8. Not yet done after the 0.1.3 rebase: PGO on the new base (needs `llvm-tools` download, the owner must allow
   it, and three drives); two older own perf commits (`e08b2953`, `82bcfe62`) were not applied for conflicts.

## Pitfalls that cost time

- **Two installs share one launcher config.** `%APPDATA%\app.skuza.vodka\launcher-config.json` has
  `larpExe: G:\VODKA\vodka.exe`, so a launcher from `G:\VODKA-bench` started the old game exe (F11 did nothing).
  `G:\VODKA-bench\launcher-config.json` is a copy with `larpExe` pointing at `G:\VODKA-bench\vodka.exe`; a
  `launcher-config.json` next to the launcher makes it portable. If you build a new test folder, do the same.
- `G:\VODKA` is the owner's installed copy: do not touch it. `G:\VODKA-bench` is the test copy (installed files
  copied, `Uninstall.exe` and logs left out); refresh it with
  `robocopy G:\vodkarepo\dist\vodka-win64 G:\VODKA-bench /E`. Robocopy exit code 3 means "copied", not failure.
- F11 is only taken while `LARP_BENCH_RECORD` or `LARP_BENCH_RUN` is set. Record wins if both are set.
- Commit identity for every commit (the global git email is private and must not land on commits):
  `GIT_AUTHOR_NAME=vodka-local-build GIT_AUTHOR_EMAIL=local@localhost GIT_COMMITTER_NAME=vodka-local-build GIT_COMMITTER_EMAIL=local@localhost`.
  Commit messages end with the co-author line the session asks for. Never commit secrets.
- Many files are CRLF on disk (the Bash tool hides the carriage return). Edit scripts must read with universal
  newlines and write back with `\r\n` when the file had them, or multi-line replaces silently find nothing.
  Locale files in `launcher/src/locales/*.ts` must keep LF, and a new UI string needs a translation in all 13
  locales (insert right after `export default {`), else the localization test fails.
- `cargo test -p a -p b` stops at the first failing package; use `--no-fail-fast`.
- `build-release.ps1` refuses a dirty checkout and compiles the launcher at the end from the files then on disk:
  do not edit sources while it runs.
- `gh` is not on the Bash PATH. Release progress can be read through the GitHub API.
- Tests that fail and are not ours: `texevents::registry_tests::texture_reader_sizing_and_routing` (stale
  upstream test), `framewarp::tests::telemetry_never_claims_calibration_when_blocked_or_failed` (needs
  `nvngx_latewarp.dll`), `emit::rect::tests::rectangle_geometry_declares_four_vertices_and_validates`.

## How to verify

```powershell
cargo test --locked --no-fail-fast -p larp-hle -p larp-gpu --lib
cd launcher\src-tauri; cargo test --locked
cd ..; corepack pnpm test; corepack pnpm build
pwsh -NoProfile -File scripts/tests/build-release.ps1
python -B -m unittest discover -s scripts/tests -p test_bench_compare.py
```

## Owner's standing rules

- Commit, push, tag and publish only when asked. Push only to `frostbite`. Ask before anything outward-facing.
- No agents or subagents unless the owner asks (one reviewer agent was used for the final branch review).
- Never handle passwords or tokens. Stop only processes you started (a game and launcher of the owner may be
  running). Downloads need explicit permission.
- The saved game in `benchmark/save.zip` is the owner's own, shipped on purpose (the README's "no saves"
  promise was amended for exactly this file). Do not ship any other game data.
- Project state and decisions also go into the owner's Obsidian vault
  (`04 Resources/VODKA/VODKA Benchmark Route 2026-12-15.md`, daily note) if you have access.
