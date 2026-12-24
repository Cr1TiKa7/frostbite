# Releasing this fork

The launcher looks for updates in this fork's releases on GTA Hub and nowhere else. A release that differs from the rules below is not offered.

1. Raise `FIX_VERSION` (three numbers, no line break) and update the version in README.md. Commit to `main`.
2. Put the `shader-replace` files of the matching official VODKA release into `target/shader-replace`. Another version of the shader compiler makes other bytes, which packaging refuses.
3. Run `scripts/build-release.ps1 -SkipInstaller` on that commit. It refuses a package that names folders of the PC that built it.
4. Tag the same commit `v<VODKA version>-vram.<FIX_VERSION>`, for example `v0.9.2-vram.1.2.1`, and push the tag.
5. On GTA Hub, create a release for the tag. It must not be a draft or a prerelease.
6. Attach `vodka-continued-win64.zip` and `SHA256SUMS.txt` from `dist`, with exactly these names. Attach both before you publish: a release without them is an error for every launcher that looks.

The launcher checks the checksum and that the package carries the version of its tag. It has no signature, so the GTA Hub account protects the updates. Use two-factor sign-in.

Do not publish a VODKA beta or release candidate as a normal release. The launcher does not accept such a tag, and finds no other update while it is the latest.
