# Releasing this fork

**Frostbite does not look for updates.** `UPDATES` in `launcher/src-tauri/src/platform/mod.rs` is `false`, because the only releases are those of Vodka Continued, which would replace Frostbite. Before you turn it on, point the updater to a release page of Frostbite's own. The rules below then apply: a release that differs from them is not offered.

1. Raise the version (three numbers) in `apps/larp/Cargo.toml`, `launcher/src-tauri/Cargo.toml`, `launcher/src-tauri/tauri.conf.json`, `launcher/package.json` and both `Cargo.lock` files. Update README.md and CHANGELOG.md, where the heading `Unreleased` becomes the new version. Commit to `main`.
2. Put the `shader-replace` files of the last published package into `target/shader-replace`. Another version of the shader compiler makes other bytes, which packaging refuses.
3. Run `scripts/build-release.ps1 -SkipInstaller` on that commit. It refuses a package that names folders of the PC that built it.
   Add `-WithHustler` to build `vodka-continued-hustler-win64.zip` too. Attach it to the release beside the main package. The compiler of a library in Hustler stops at long paths, so build from a short folder such as `D:\fb`, not deep inside a user folder. A junction to the source does not help.
4. Tag the same commit `vodka-continued-<version>`, for example `vodka-continued-1.0.0`, and push the tag.
5. On GTA Hub, create a release for the tag. It must not be a draft or a prerelease.
6. Attach `vodka-continued-win64.zip` and `SHA256SUMS.txt` from `dist`, with exactly these names. Attach both before you publish: a release without them is an error for every launcher that looks.

The launcher checks the checksum and that the package carries the version of its tag. It has no signature, so the GTA Hub account protects the updates. Use two-factor sign-in.

Do not publish a beta or release candidate as a normal release. The launcher does not accept such a tag, and finds no other update while it is the latest.
