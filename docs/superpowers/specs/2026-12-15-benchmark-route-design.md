# Benchmark route: a recorded drive through the capital, replayed for A/B tests

Status: proposed, waiting for approval. Written 2026-12-15 for Frostbite 0.1.x.
Updated the same day: the route ships with the release (see Shipping).

## Intent and why

Comparing two builds (PGO or not, a CPU change, a pull request) by hand is noisy:
nobody plays the same route twice. The goal is a route through the capital, where
draw counts and CPU load are highest, that is recorded once by playing it and then
driven again and again by the layer itself. Runs of two builds are then compared
with numbers that can be trusted.

The title is CPU bound there (preparing frames 8 to 19 ms, about 4900 draws, close
to 0 ms waiting on the GPU). The benchmark must therefore include the title's own
CPU work. A pure GPU or layer replay cannot do that.

## Goals

- Record a route once by playing; replay it with no one touching the controls.
- Per run: frame time statistics (average, 1 % and 0.1 % lows), hitch count,
  `prep_ms`, draw count over time, and the settings that change results.
- A compare tool that lines up two sets of runs and says whether a difference is
  larger than the run to run spread.
- Flag runs that did not see the same scene, so they are not compared by mistake.

## Non-goals

- Making the world deterministic. Traffic and crowds are random; the route is only
  similar between runs. The design measures that instead of denying it.
- Position or camera control by writing to game memory.
- GPU command stream capture and offline replay (existing `replay` stays as it is).
- Fully automatic start from the main menu in the first version (see Open points).

## Anti-goals

- A result that looks precise but compares two different scenes.
- A recorder or logger that slows the run it measures. Replay logs at most once per
  second and writes files only at the end.

## Approaches considered

- **A. Record inputs, replay them with the existing input script.** Smallest, uses
  `LARP_INPUT_SCRIPT` (`crates/larp-hle/src/modules/gameinput/script.rs`).
  Drift of the route is the price. Chosen, together with a scene fingerprint.
- **B. Position or camera path by memory writes.** Exact route, but needs reverse
  engineered game memory. Rejected: fragile.
- **C. Capture and replay the GPU command stream offline.** Perfectly repeatable,
  but leaves out the title's CPU work, which is the bottleneck. Largest effort.
  Rejected.

Chosen: A with a fingerprint. Pascal picked A on 2026-12-15.

## Design

### Recording

- `LARP_BENCH_RECORD=<file>` arms the recorder. A hotkey starts and stops it, so the
  route begins where the player stands, not at process start. Hotkey is the
  builder's call; it must not collide with F9 or F10 bindings.
- Recorded is the pad state the title reads after Frostbite has merged host pad,
  keyboard and mouse (the `Source` layer in `gameinput.rs`), written in the existing
  script format with times as `<seconds>s` since the start key. Lines are written
  only when a button changes or a stick or trigger moves by more than a small step,
  to keep the file short and the replay cheap.
- First step of the build verifies that keyboard and mouse input arrive in that
  merged state. If they do not, recording is documented as pad only and Pascal
  records with a pad.
- The file carries a header comment: build identity, date, settings (resolution,
  upscaler, frame rate cap) and a free note naming the save and start point.

### Replay

- `LARP_BENCH_RUN=<route file>` plays the route. Times are seconds, not frames, so
  a slower build walks the same route in the same time (movement in the title is
  time based, so this is the choice that keeps routes comparable).
- Start is a hotkey press at the saved start point (semi automatic). The same
  hotkey press also starts the measured window; a short warm-up after it is
  excluded from the numbers.
- The launcher sets the diagnostics a run needs (`LARP_SUBMIT_STAGES`,
  `LARP_CARD_TIMES`, hitch threshold) together with `LARP_BENCH_RUN`, because the
  layer reads those variables once at start. Started by hand, a run needs them set.
- At route end the layer writes the files and, if `LARP_BENCH_EXIT=1`, closes the
  game.

### Measurement and fingerprint

- `bench-<timestamp>.csv`: one row per second: frames, average and worst frame ms,
  `prep_ms` median, draws per frame, hitches.
- `bench-<timestamp>.json`: totals, 1 % and 0.1 % lows, build identity, the settings
  of the run (frame cap, resolution, upscaler, frame generation, RT) and the number
  of pipelines compiled during the run. A run with compiling pipelines is flagged,
  because that measures shader building, not play.
- Fingerprint: the draws per frame per second. The compare tool puts both runs on a
  common clock and reports how far the curves differ. Runs beyond a threshold are
  excluded and listed. Frame times of two builds are compared in bins of equal draw
  count.

### Compare tool

`scripts/bench_compare.py` (Python, standard library only): input two folders of
`bench-*.json/csv`, output per build median of run medians, spread between runs,
median difference with a bootstrap interval, excluded runs and why. Refuses to
compare when settings differ, naming the setting.

### Launcher

Second phase, after the layer and tool work: a section on the Test page with
Record and Run N times, and a result view. Not needed to use the benchmark.

## Shipping with the release

Pascal wants the route to come with the release, so end users only press Play.

- The route file (button and stick lines, no game data) lives in the release ZIP
  under `benchmark/`, with a text file next to it that names the start point and
  shows how to reach it (for example a screenshot and the way there).
- The launcher shows a "Benchmark" button that starts the game with
  `LARP_BENCH_RUN` pointing at the shipped route.
- No save game is shipped. The project promises that its release contains no saves,
  and a save is the game's user data. Pascal may hand a save out himself; the release
  does not carry it.
- The title has no way to reach a fixed point in the capital from any save, as far
  as Pascal knows; "teleporting" would mean writing the player position in game
  memory. That is approach B and stays out of the first version. Players walk to the
  described start point once and press the start key.
- The reference fingerprint (draws per frame of the first seconds, recorded with the
  route) ships in the route file. Before the route starts, the layer compares the
  live scene against it. If it does not match, the run is refused with the message
  "not at the start point" and nothing is written. No false numbers.
- Results of different machines are only comparable with equal settings, which the
  result file lists. The benchmark does not change player settings.

Spike afterwards, not part of the first version: find the player position in memory
and teleport to the start point. Only worth it if walking to the start proves too
unreliable for players.

## Constraints

- Must work with the shipped layer binary; no extra files besides route and results.
- Frame rate cap, resolution and upscaler are part of the result. They must be equal
  across compared runs; the tool enforces it.
- Pipelines must be warm: run once before measuring after any update.
- Stop the game and the launcher's updater before runs; do not touch the user's
  installed copy without asking.

## Delivered in this order

1. Recorder plus replay plus the CSV and JSON, tested on one real route.
2. Compare tool with fingerprint and exclusion, tested on a few runs of one build
   (spread) and on 0.1.2 against 0.1.3.
3. Launcher section.

Done for step 2 means: two runs of the same build are reported as not different,
and the spread number is known, before any claim about a change is made.

## Open points (builder's call unless marked)

- Hotkey, file format details, threshold of the fingerprint: builder.
- Where the frame time statistics come from: existing counters in the layer; builder
  finds them.
- Automatic start from the main menu (menu presses recorded from process start plus
  a check that the scene matches): a spike after step 1, not part of the first
  version. Loading times vary, so it may be too fragile.
- Several laps in one session need a route that ends where it began. Drift between
  laps then shows in the fingerprint. First version: one run per game session.
