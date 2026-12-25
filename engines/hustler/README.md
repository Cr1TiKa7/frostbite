# Hustler

Makes a Windows program of your own copy of the game (Xbox Series build 1.0.2.1) and draws it with ordinary Direct3D 12.

**Nothing of the game comes with this.** No game files, no shaders, nothing made from them. You need your own, legally obtained copy.

## Start

1. Unpack the whole folder somewhere with about 25 GB free (most of that is for what the game keeps later).
2. Start `MAKE.cmd` and give it the folder of your game. It asks two questions, then works on its own. Closed half way, it goes on from there next time.
3. Start `START.cmd`. `F10` in the game has the settings: DLSS on or off and its mode, frame generation, Reflex, frame rate and the picture. They count at once.

What `MAKE.cmd` does, all of it on your PC:

| | From | Takes |
|---|---|---|
| Direct3D 12 runtime | Microsoft (nuget.org), 34 MB, checked against a fixed SHA-256 | a moment |
| DLSS, frame generation, Reflex: only if you say yes | NVIDIA (their page on GitHub), 263 MB, checked the same way | a few minutes |
| the game's PC program, `bin\larp.exe` | your copy | a moment |
| all graphics programs, `bin\render.pack` (about 1.1 GB) | your copy, made for your card | about 11 minutes on half of an 8-core processor |

Nothing is translated while the game runs. The first session stutters while the port learns what the game draws with and prepares it for your card; the next
ones have it from the start.

## What it needs

* Windows 11 24H2 or later, Resizable BAR on.
* A card with mesh shaders, ray tracing (DXR 1.1) and shader model 6.6, with a new driver: GeForce RTX 30 or later, Radeon RX 7000 or later.
  **Only GeForce cards have been tried.** On Radeon and Intel cards it may not work.
* Microsoft's Visual C++ runtime. `MAKE.cmd` says so if it is missing.

The picture takes the size of your main screen; another one is set in `START.cmd` (`LARP_RESOLUTION`).

If the game does not start, `logs\play.log` says why.

## Licence and source

GPL-3.0-or-later, see `LICENSE`. The whole source, with the libraries it is built with, is in `source`; `source\BUILDING.md` says how to build it. You may
pass this on under the same licence, with the source. It comes without any warranty.

Hustler is made by **CoinTosser**. It stands on **VODKA** (skuza and its contributors) and **larp**. The rules for ray tracing are those of **larp more-better**.
`CREDITS.md` has the rest, `THIRD-PARTY-LICENSES.txt` the licences of the libraries in the programs.

The files `MAKE.cmd` fetches are Microsoft's and NVIDIA's, under their own licences, and no part of this. Do not pass on a folder in which `MAKE.cmd` has run:
it then has files made from your game, and files of theirs.

This project has nothing to do with, and is not approved by, the makers of the game, Microsoft or NVIDIA. All names belong to their owners.
