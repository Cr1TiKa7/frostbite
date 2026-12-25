# Hustler as a second engine

Status: approved on 2026-12-25, together with two additions: the launcher is called Frostbite and uses DodgerBlue accents.

## Intent

Players choose in the launcher whether the game runs with VODKA or with Hustler (CoinTosser). VODKA stays the default and does not change. Both use the same game folder and the same saves, so a player can compare them.

Reason (assumed, not stated by the requester): Hustler draws through ordinary Direct3D 12 calls prepared in advance and may run better on some PCs. This is not measured.

## Goals

- One switch on the Play page: **Engine: VODKA / Hustler**.
- One click sets Hustler up. The batch files are not needed.
- Hustler can be removed again without a trace in VODKA.
- A player who never touches the switch notices nothing: same package size, same start.

## Non-goals

- Merging the two renderers, or moving code between them.
- Adding FSR, XeSS, ray reconstruction, HDR or Neural Rendering to Hustler.
- Hustler on Linux, in the benchmark, or with native mods, in the first version.
- Any promise about speed.

## Failure even if it works

- Saves are damaged by switching engines.
- VODKA behaves differently because Hustler is installed.
- A package contains anything made from the game.

## Approaches

| | Trade-off |
|---|---|
| **Second engine beside VODKA (chosen)** | Two code bases to maintain, but neither can break the other |
| Port single improvements into VODKA | Small, but only one clean candidate was found and its benefit there is unknown |
| Replace VODKA's runtime with Hustler | Loses AMD and Intel upscalers, HDR, Linux and more |

For delivery, an **optional download** was chosen over putting Hustler in the main package. The updater in 1.0.2 silently skips files it does not know (`updater/install.rs`, `unpack`), so players who update would get a launcher without the engine. An optional download avoids this.

## What the player sees

```text
Play
  Engine      [ VODKA ]  [ Hustler  experimental ]

  Hustler is not set up yet.
  Needs: Windows 11 24H2, Resizable BAR, RTX 30 / RX 7000 or newer
  Tested on GeForce only. Setup takes about 11 minutes and 1.1 GB.
                                              [ Set up Hustler ]
```

1. **Set up Hustler** asks once, names the downloads and their licences, then shows progress. It can be stopped and goes on from there next time.
2. When it is done, **Play** starts Hustler. At the first start the game opens once, closes when the world begins to load, prepares itself and opens again. The launcher says so beforehand.
3. While Hustler is selected, a note names the settings that have no effect: FSR, XeSS, ray reconstruction, HDR, Neural Rendering, Frame Warp, sharpening. Their values are kept for VODKA.
4. **System → Runtimes** has **Remove Hustler**. It deletes the program, its shader pack and its cache, never saves.

## Rules

- **Saves.** Both engines use the same data folder. Before the first Hustler start the launcher backs up the saves with its existing backup function. If that fails, Hustler does not start.
- **settings.ini.** Shared. Hustler changes single lines and leaves keys it does not know.
- **Cache.** Hustler gets its own folder, `<cache>/hustler`. It never writes into VODKA's cache.
- **One game at a time.** The launcher's locks cover both engines.
- **The engine choice belongs to this PC.** It is not part of shared settings profiles.
- **Wrong game build.** Setup stops with a clear message. Hustler checks the hash itself.
- **Native mods.** Off with Hustler (`LARP_NO_MODS=1`), as in its own start script.

## Parts

### 1. Source: `engines/hustler/`

- A copy of CoinTosser at commit `9defafe`, with its own Cargo workspace and `Cargo.lock`. Both repositories have crates with the same names and different code, so it cannot join the root workspace. The root only includes `crates/*` and `apps/*`, so it stays apart.
- Left out: `vendor/` (too long for Windows paths, and crates.io has the same versions pinned by the lock file), `bin/`, `PLAY.cmd`.
- Kept: `LICENSE`, `CREDITS.md`, `THIRD-PARTY-LICENSES.txt`, docs, `.larp-root`. A new `UPSTREAM.md` names the source commit and lists every change of ours.
- One change to `shadermaker`: when its output is not a console, it prints `PROGRESS <done>/<total>` as whole lines. Today it redraws one line with `\r`, which the launcher would only see at the end. The launcher already understands `PROGRESS`.

### 2. Files on the player's PC

| Folder | Content |
|---|---|
| `<launcher>/hustler/` | `hustler.exe`, `hustler_game.dll`, `shadermaker.exe`, licences, `D3D12/`, and `larp.exe`, the program made from the player's own game |
| `<cache>/hustler/` | `render.pack`, pipelines, unpacked textures |

`larp.exe` has to lie beside `hustler_game.dll` and `D3D12/`. The name is Hustler's own.

### 3. Launcher backend

- `Config`: `engine` with `vodka` (default) or `hustler`. An unknown value reads as `vodka`.
- A new module `hustler.rs` with the state (`missing`, `needs setup`, `ready`), setup, removal and the start command. VODKA's command building stays as it is.
- **Setup steps**, each skipped when already done:
  1. Check that the engine's files are there (see 7 for how they get there).
  2. Direct3D 1.620.2: use the launcher's own verified copy. `shadermaker has <folder> direct3d` confirms it.
  3. `hustler.exe pc-program <game exe> <larp.exe>`.
  4. `shadermaker make <game> <render.pack> --cache <cache>`.
- A marker file records the engine version and the game's hash. Setup runs again when either changes.
- **Start command:** `larp.exe`, plus `-skipToIIS` when intro movies are skipped. All inherited `LARP_*` variables are cleared first, then set: `LARP_GAME_DIR`, `LARP_DATA_DIR`, `LARP_CACHE_DIR`, `LARP_PC_RENDER_PACK`, `LARP_CONSOLE`, `LARP_RESOLUTION`, `LARP_GAME_LANGUAGE`, `LARP_OWNED`, `LARP_MNK_BINDINGS`, `LARP_DSTORAGE_CACHE_GB` (15 unless set), the DualSense options and `LARP_NO_MODS`.
- **DLSS and frame generation** reuse the launcher's DLSS and Streamline 2.14.16 files through `LARP_DLSS_PATH` and `LARP_PC_STREAMLINE_PATH`. `LARP_PC_DLSS=1` and `LARP_PC_STREAMLINE=1` are set only when the files are there.
- **Processes.** Hustler starts itself again at the first start and when the game restarts, and `shadermaker` starts workers. The launcher watches a single process on Windows today. Hustler therefore runs in a Windows job object: the session ends when the last process ends, and **Stop** ends all of them.
- **Not run for Hustler:** shader folder checks, VODKA's NVIDIA profile step, VODKA's shader preparation, MFG Unlocker.
- **Crashes.** The crash card's causes are based on VODKA. For Hustler it shows the exit code and the log, without guessing.

### 4. Launcher frontend

- Engine switch and setup card on Play, note about settings without effect, removal under Runtimes.
- With Hustler selected, the shader status and **Prepare Shaders** refer to Hustler's setup. The video memory estimate is hidden, because its model is VODKA's.
- **System → Benchmark** says that it runs VODKA.
- All new text goes through the translation files. English falls back where a translation is missing.
- On Linux the switch is not shown.

### 5. Build and release

- `build-release.ps1 -WithHustler` builds `engines/hustler` and writes `vodka-continued-hustler-win64.zip`, listed in `SHA256SUMS.txt`. The main package keeps its name and content.
- It contains programs built from source and licences. The script refuses `larp.exe`, `render.pack` and files of Microsoft or NVIDIA in it, and checks for user paths as it does today.
- CI gets a third scope, `Hustler`, that builds and tests the engine workspace.

### 6. Frostbite and DodgerBlue

- The launcher shows the name **Frostbite** wherever it names itself: window title, header, shortcuts, notices, reports. The engine keeps the name VODKA and Hustler keeps its own.
- Technical names stay: file names, the Tauri identifier, the settings folder, asset names. Existing settings, saves and shortcuts keep working. Credits to the upstream projects stay.
- The default theme keeps its id `ember` so saved settings stay valid. Its look becomes a dark navy with accent `#1e90ff` and dark text on it, because white on DodgerBlue has too little contrast. Splash, window frame, icons and the in game overlay follow.
- The other selectable themes keep their own colours.

### 7. Updates

The updater of 1.0.2 would replace Frostbite with an upstream release. This build therefore uses the launcher's existing manual update mode. Automatic updates and the engine download need a release location of our own, which has not been chosen. Until then the engine comes as a second archive that is unpacked over the launcher folder.

## Changes made while building

- Setup is a process kind of its own, `engine`, so progress, Stop and Logs work as they do for shader preparation.
- The setup stamp uses sizes and times of the input files instead of hashing the game at every start. Hustler still checks the game's hash itself.
- Setup does not download the engine (see 7).

## Checks

- Automated: config default and unknown value, state detection, resuming setup, start command and environment, clearing of inherited variables, process tree ends on Stop, removal leaves saves alone, package content rules. All existing tests stay green.
- In the game, on the maintainer's PC, with a save backup:
  1. Setup from nothing, and again after Stop.
  2. First start with its restart, then a normal start.
  3. Save in VODKA, load in Hustler, save there, load in VODKA.
  4. DLSS and frame generation on and off.
  5. Remove Hustler, then play with VODKA.

No release before step 3 has passed.

## Order of work

1. Engine source, builds and tests in this repository.
2. Backend: setup and start, usable with a local build.
3. Frontend.
4. Packaging and CI.

Each step leaves VODKA working. After step 2 the game can be tried.

## Known limits

- Hustler has not been run with the game yet.
- Save compatibility comes from Hustler's documentation and a matching file layout. It is not tested.
- Hustler is an outside project. Updates are taken over by hand.
- The download needs a release with the extra file on the project's GTA Hub page, so its owner has to publish it. Local builds work without that.

## Left to the builder

Exact wording, layout within the existing style, module boundaries, and the format of the marker file.
