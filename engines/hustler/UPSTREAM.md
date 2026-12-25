# Where this comes from

This folder is a copy of Hustler by CoinTosser, `https://git.gtahub.st/skodar/CoinTosser`, commit `9defafe`, licensed GPL-3.0-or-later (`LICENSE`). Credits are in `CREDITS.md`.

It has its own Cargo workspace and lock file. The crates named `larp-*` here are Hustler's versions and differ from the ones in the root `crates/` folder. Do not mix them.

## Left out

- `vendor/`: the same versions come from crates.io, pinned by `Cargo.lock`.
- `bin/`: prebuilt programs. Build them from this source.
- `PLAY.cmd`: the launcher does its work.

## Changed

| File | Change |
|---|---|
| `.cargo/config.toml` | No vendored sources |
| `apps/shadermaker/src/main.rs` | Prints `PROGRESS <done>/<total>` lines when its output is not a console, so the launcher can show progress |
| `crates/hustler-pc/src/panels/page.rs` | Panel colours: navy with DodgerBlue (`#1e90ff`) as the accent |

## Build

```
cargo build --release --locked -p hustler-game -p hustler-shadermaker
```
