# Releasing Frostbite

Releases are built by GitHub Actions in `Cr1TiKa7/frostbite` and published there.

**Frostbite does not look for updates.** `UPDATES` in `launcher/src-tauri/src/platform/mod.rs` is `false`, because the updater still reads the releases of Vodka Continued, which would replace Frostbite. Point it to this repository before you turn it on.

1. Raise the version (three numbers) in `apps/larp/Cargo.toml`, `launcher/src-tauri/Cargo.toml`, `launcher/src-tauri/tauri.conf.json`, `launcher/package.json` and both `Cargo.lock` files.
2. Add a section for it at the top of CHANGELOG.md. It becomes the release notes. With `(preview)` in its heading, the release is marked as a pre-release.
3. Commit to `main` and push a tag `v<version>`. The workflow `Release` runs the checks, builds both packages and publishes them only if everything passed. For a branch `release/<version>`, or started by hand, it checks and builds without publishing. Do that first.

## Shader files

Another version of the shader compiler makes other bytes, which packaging refuses. The workflow takes the files from the package of Vodka Continued 1.0.2, by checksum. When `shaders/` changes, build the pack locally, publish it with a release, and change the address and checksum in the workflow.

## Local build

Put the `shader-replace` files of the last published package into `target/shader-replace`, then run `scripts/build-release.ps1 -SkipInstaller -WithHustler`. It refuses a package that names folders of the PC that built it. The compiler of a library in Hustler stops at long paths, so build from a short folder such as `D:\fb`, not deep inside a user folder. A junction to the source does not help.
