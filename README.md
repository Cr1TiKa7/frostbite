# Frostbite

Frostbite is a launcher for two engines: **VODKA**, in the version of Vodka Continued, and **Hustler**, an experimental second engine from the project [CoinTosser](https://git.gtahub.st/skodar/CoinTosser). You choose the engine on the **Play** page. VODKA is the default. The rest of this page is about the VODKA side. There, this copy changes only the look of the panels in the game.

> [!NOTE]
> Version 0.2.0 is a preview. Download both packages from the [releases page](https://github.com/Cr1TiKa7/frostbite/releases). If you come from Frostbite 0.1.x, read the [changelog](https://github.com/Cr1TiKa7/frostbite/blob/main/CHANGELOG.md) first: some of its features are not in this version, and it has to be installed by hand.

## Hustler, the second engine

Hustler uses the same game folder and the same saves as VODKA, and draws through shaders that it prepares once in advance.

- It is a separate, optional download, `vodka-continued-hustler-win64.zip`. Extract it over the launcher's folder, so that it holds a folder named `hustler`.
- Choose **Hustler** on the **Play** page and then **Set up Hustler**. This takes about 11 minutes and 1.1 GB. You can stop and go on later.
- It needs Windows 11 24H2, Resizable BAR and an RTX 30 or RX 7000 card or newer. CoinTosser was tested on GeForce only. There is no Linux version.
- FSR, XeSS, Ray Reconstruction, HDR, Neural Rendering, Frame Warp, sharpening and mods have no effect in Hustler. The benchmark measures VODKA only.
- Your saves are backed up before Hustler starts. If the backup fails, Hustler does not start.
- **System → Runtimes** removes the prepared files again. Your saves stay.

**Nobody has played the game with Hustler through this launcher yet.** Only the build, automated tests and the look of the pages were checked.

## Vodka Continued

The original VODKA project has shut down. Vodka Continued goes on from its last version. Frostbite 0.2.0 contains **1.0.2**. It is aimed mainly at graphics cards with 12 GB of video memory: lower and honest memory use, fewer freezes and a correct picture. It also takes in all or part of 73 open pull requests for the original.

> [!IMPORTANT]
> **Tested on one PC only**, with an RTX 4070 SUPER. Other graphics cards, Linux and most settings were checked by automated tests and by reading the code only. Back up your saves before you try it, and see [Good to know](#good-to-know).

**[Download](https://github.com/Cr1TiKa7/frostbite/releases)** · **[Report a problem](https://github.com/Cr1TiKa7/frostbite/issues)** · **[Guide to settings, HDR, mods and Linux](https://github.com/Cr1TiKa7/frostbite/blob/main/docs/vodka-guide.md)**

## Benchmark

Measured with [VIrage](https://github.com/VIrage-bench/VIrage) 0.7.3, which flies the same fixed routes on every PC. You can run it too: **System → Benchmark** in the launcher, with **VIrage Reference**, three repeats, a warm-up run and the uncapped frame rate.

RTX 4070 SUPER (12 GB, driver 621.47), Ryzen 9 7900X3D, 32 GB RAM, Windows 11. Vodka Continued 1.0.0 at 2560×1440, Series X, DLSS Quality, **Neural Rendering on**, Reflex and Frame Warp on. Frame generation and the frame rate limit are off, so these are rendered frames only.

| Route | Average FPS | 1% low |
| --- | ---: | ---: |
| Abismo Key Road | 47.2 | 37.9 |
| Vice City Downtown | 43.6 | 33.6 |
| Atlantic Coast | 40.6 | 31.6 |
| Port Gellhorn Road | 43.9 | 36.9 |
| Jason's House | 43.6 | 32.0 |
| Fast Drive (220 km/h) | 39.6 | 27.9 |
| **Whole track** | **42.2** | **29.8** |

Each figure is the median of three runs after a warm-up. The three averages for the whole track were 42.3, 42.2 and 42.0 FPS. The 1% low is 1000 divided by the mean of the slowest 1% of frame times in milliseconds. In 22 minutes of measured flight, 26 frames took longer than 50 ms and 2 longer than 100 ms, most of them in Fast Drive. This is one PC. It is not a comparison with the original.

## What is different from the original

Each line says where the change comes from. **This fork** marks our own work. A number names the pull request for the original VODKA, followed by its author. The original's pages are gone, so those links no longer open. "Adapted" means that we took only a part of it or changed it to fit.

### The launcher

- New look. The launcher opens on a **Play** page with an evening bay, the current graphics setup, display, shader state and expected video memory. The other pages share its colours and rounded controls, and short lists of choices show every option at once. (this fork)
- All pages are one long page. You scroll from **Play** through **Settings**, **Saves** and **Mods** to **System** without a stop, and the menu shows where you are. **Settings → Launcher → One long page** switches back to separate pages. (this fork)
- All six themes have their own version of the sky. **Frostbite**, night blue with DodgerBlue accents, is the default. (this fork)
- New name and icon. `vodka.exe` is now `vodka-continued.exe` and `vodka-launcher.exe` is `vodka-continued-launcher.exe`. The launcher is called **Frostbite** and has its own icon. (this fork)
- Links to the original's website, chat and donation page are gone. A button at the top right opens the project page. (this fork)
- The panels in the game match the launcher: the performance panel (**F9**), the settings (**F10**) and the messages at the top of the picture. (this fork)
- **Settings → Game → Quit Game in the pause menu** adds that entry to the game's own menu. It is off by default. When you turn it on, the launcher asks and then downloads two add-ons by other authors from their own pages: [NativeQuit](https://github.com/0xAuro/NativeQuit) 0.4.4 by 0xAuro and the mod loader [VISE](https://github.com/letilav0/VISE) 0.9.10 by letilav0. They are not part of this package. VISE is set up so that frame generation keeps working. Windows only. (this fork)
- **System → Benchmark** works again. It uses the official release of [VIrage](https://github.com/VIrage-bench/VIrage), because the copy that the original offered is gone. (this fork)

### Video memory and PC memory

- 12 GB cards now let render targets share video memory, which the original does only on smaller cards. (this fork)
- Cards under 14 GB reserve general and geometry memory in smaller blocks, and 12 GB cards do the same for textures, so less of it sits unused. (this fork)
- With shared memory, a texture or buffer that the game has let go now stays until the graphics card is done with it. This is a safeguard found while reading [issue 287](https://git.gtahub.st/skuza/vodka/issues/287). It is not proven to fix any reported crash. (this fork)
- Textures kept for later are trimmed down to the real limit. The old count stopped too early and kept too much video memory. ([#38](https://git.gtahub.st/skuza/vodka/pulls/38), `@Ibn_batutta`)
- A card close to its memory limit no longer retries the same few textures when it tidies up, so the others get their turn. ([#34](https://git.gtahub.st/skuza/vodka/pulls/34), `@Ibn_batutta`)
- Memory held for copies back to the PC is freed when the copy is done, not when its command list happens to be used again. ([#165](https://git.gtahub.st/skuza/vodka/pulls/165), `@corych`)
- Resting command lists no longer hold on to upload buffers. ([#63](https://git.gtahub.st/skuza/vodka/pulls/63), `@Ibn_batutta`)
- Upload memory that nobody uses is given back even while the game is busy, and sooner when the PC is short of memory. ([#48](https://git.gtahub.st/skuza/vodka/pulls/48), `@Ibn_batutta`)
- When the PC is short of memory, streaming blocks that a late read was still using are freed too. ([#41](https://git.gtahub.st/skuza/vodka/pulls/41), `@Ibn_batutta`)
- With less than 6 GB of RAM free, empty parts of the game's memory leave RAM first. That was about 180 MB in one session, and more with a mod that reads all of the game's memory. Nothing is thrown away, and with enough free RAM nothing changes. (this fork)
- Two memory blocks for copies between the PC and the card start at 32 MB instead of 128 MB each. (this fork)
- Looking for changed data in a memory page needs less temporary memory. ([#47](https://git.gtahub.st/skuza/vodka/pulls/47), `@Ibn_batutta`)
- Ray tracing work memory that was just freed under pressure no longer fills up again with old buffers. ([#44](https://git.gtahub.st/skuza/vodka/pulls/44), `@Ibn_batutta`)

### Freezes and loading

- All shaders that one frame needs now share a single second of waiting. Before, a frame could wait for several slow ones in turn. A few essential shaders keep their own limits. (this fork)
- The game no longer slows down for as long as one very slow shader takes to build. It stops waiting for it after a second and leaves it to the background. (this fork)
- **Prepare Shaders** reads only the game files that hold shaders. It went through about 44 GB of other files before. (this fork)
- The first start after an update is as fast as any other, if the update does not touch the code that prepares shaders. Every update made the game go through all its shaders again. Each start checks a few hundred of them. (this fork)
- A finished shader reaches the picture at once and is saved to disk afterwards. It could wait up to five seconds for a busy disk queue. ([#53](https://git.gtahub.st/skuza/vodka/pulls/53), `@Ibn_batutta`)
- When a frame needs several textures, those that can be finished right away come first, and only then does it wait for the rest. ([#220](https://git.gtahub.st/skuza/vodka/pulls/220), `@Ibn_batutta`)
- Tidying up texture memory blocks the loading threads for a shorter time. ([#39](https://git.gtahub.st/skuza/vodka/pulls/39), `@Ibn_batutta`)
- The queue that prepares textures drops finished entries, so it no longer refuses new work while it is full of old ones. ([#52](https://git.gtahub.st/skuza/vodka/pulls/52), `@Ibn_batutta`)
- Texture reads that are finished or cancelled no longer count as loading work. ([#245](https://git.gtahub.st/skuza/vodka/pulls/245), `@Ibn_batutta`)
- A thread that waits for upload memory wakes as soon as enough is free, and not up to two seconds later. ([#37](https://git.gtahub.st/skuza/vodka/pulls/37), `@Ibn_batutta`)
- Small reads that slip past a large one no longer push other loading queues back. ([#55](https://git.gtahub.st/skuza/vodka/pulls/55), `@Ibn_batutta`, adapted)
- Loading threads reuse their work buffers instead of making new ones of several megabytes. ([#72](https://git.gtahub.st/skuza/vodka/pulls/72), `@Ibn_batutta`)
- Changing an audio, vibration or controller variable no longer throws away the list that makes the next start fast. ([#204](https://git.gtahub.st/skuza/vodka/pulls/204), `@rodziggy`)

### Picture

- Headlights should leave fewer bright speckles on roads. The original corrected one road shader. This fork corrects 41 more with the same fault. A few road shaders are built differently and are not covered. (this fork)
- Busy scenes have more room for the views each draw needs. When that room ran out, objects were missing until older work finished. (this fork)
- Some shader data is now read from the copy made for its own frame. It could already belong to the next one. ([#262](https://git.gtahub.st/skuza/vodka/pulls/262), `@groster17800`)
- Some geometry data near the start of a memory block was read as zeros and is now read correctly. ([#259](https://git.gtahub.st/skuza/vodka/pulls/259), `@groster17800`)
- After a list of draw commands is split, buffers are refreshed before they are used again, so no old data shows. ([#90](https://git.gtahub.st/skuza/vodka/pulls/90), `@lixonik`, adapted, only the case after a split)
- The step that picks the lit windows of distant buildings is no longer skipped when its shader is late. This is related to the reports about window lights, but not proven to fix them. ([#189](https://git.gtahub.st/skuza/vodka/pulls/189), `@Ibn_batutta`)
- With raw reflections, two threads can no longer set up the same reflection shader at the same moment. No picture fault is known to come from this. ([#234](https://git.gtahub.st/skuza/vodka/pulls/234), `@Ibn_batutta`)

### Crashes and stability

- On some PCs the game ended on its title screen because of one missing check. That exact case is now answered and the game goes on. ([#206](https://git.gtahub.st/skuza/vodka/pulls/206), `@hombagay`)
- When Windows has no memory left for another thread, sound keeps working and the game still writes its queued saves as it closes. This covers some refused threads, not all of them. ([#127](https://git.gtahub.st/skuza/vodka/pulls/127), `@rodziggy`)
- Large game files with a damaged copy in the Windows file cache are read again from the drive, up to 16 MB instead of 4 MB. ([#138](https://git.gtahub.st/skuza/vodka/pulls/138), `@hombagay`)
- A background task that is queued just as its queue closes still runs. ([#125](https://git.gtahub.st/skuza/vodka/pulls/125), `@rodziggy`)
- An internal error in the input code no longer leaves the game's controls locked. ([#190](https://git.gtahub.st/skuza/vodka/pulls/190), `@Ibn_batutta`)

### DLSS, frame generation and Neural Rendering

- After a pause for memory, Neural Rendering returns only when its model fits too. It used to come back too early, pause again within a second, and repeat that with a hitch each time. (this fork)
- Neural Rendering accepts its file on FAT32 and exFAT drives and through short folder names. If the check fails, the log says at which step. ([#253](https://git.gtahub.st/skuza/vodka/pulls/253), `@hombagay`)
- DLSS frame generation pauses while the game is minimized and comes back reliably. Going on while minimized is the likely, but unproven, cause of [a reported crash](https://git.gtahub.st/skuza/vodka/issues/168). ([#179](https://git.gtahub.st/skuza/vodka/pulls/179), `@Ibn_batutta`)
- Frame generation frees extra copies of its input that no frame has used for a while. ([#21](https://git.gtahub.st/skuza/vodka/pulls/21), `@HabibX34`, submitted by `@adwen-007`)
- Frame generation now waits for async compute work that may still be drawing the picture. ([#280](https://git.gtahub.st/skuza/vodka/pulls/280), `@xicvz`, adapted, only this ordering)

### Controls

- Nitro can have a second key on keyboard, besides holding the horn key: **F10 → Key bindings → Nitro**, or the launcher. No key is set at first. (this fork)
- With **Keyboard and mouse** off, the button choices for cars, boats, aircraft and drones now apply on a controller. The game did not know which seat you were in. (this fork)
- With **Keyboard and mouse** off, `VehicleAutoCenter = off` is respected too. ([#223](https://git.gtahub.st/skuza/vodka/pulls/223), `@hombagay`)
- The right stick works again after the mouse was moved on the weapon wheel and similar screens. ([#188](https://git.gtahub.st/skuza/vodka/pulls/188), `@Ibn_batutta`, adapted)
- The mouse steers the weapon and radio wheel also with `NativeAim = 0`. ([#185](https://git.gtahub.st/skuza/vodka/pulls/185), `@Nikita-P`)
- On the pause map, **Space** and **Shift** act where the mouse points and no longer jump to the middle. ([#251](https://git.gtahub.st/skuza/vodka/pulls/251), `@zDiazG`)
- Switching weapons with the mouse wheel is set up only once the game's controls are ready. If that happened too early, the wheel could stay wrong for the whole session. ([#248](https://git.gtahub.st/skuza/vodka/pulls/248), `@hombagay`)
- Chinese, Japanese and Korean input methods no longer open over the game. ([#112](https://git.gtahub.st/skuza/vodka/pulls/112), `@rodziggy`)
- One unreadable line in `bindings.ini` no longer blocks every change made in F10. The line becomes a comment. ([#201](https://git.gtahub.st/skuza/vodka/pulls/201), `@rodziggy`)

### Launcher and overlay

- The launcher does not update itself. New versions are on the [releases page](https://github.com/Cr1TiKa7/frostbite/releases). **GitHub** at the top right and the report button lead to Frostbite. (Frostbite)
- The estimate of video memory learns from your last run, if that run used more than expected. It never goes down because of it. (this fork)
- If your last run with the same settings ran short of memory, the launcher shows a tight fit. (this fork)
- With **Ultrawide** on and **Resolution** on **Auto**, the estimate uses the size set in `uw-options.ini` and not the whole display. (this fork)
- Words such as `yes`, `no`, `true` and `false` now mean the same in all the shared on/off environment variables. (this fork)
- The launcher and the performance overlay show the fork's version. (this fork)
- The performance panel (**F9**) can also sit at the top center or bottom center. ([#283](https://git.gtahub.st/skuza/vodka/pulls/283), `@xicvz`, adapted)
- Its position and the overlay opacity can be set in the launcher under **Settings → Display → Overlays**. ([#181](https://git.gtahub.st/skuza/vodka/pulls/181), `@Nikita-P`)
- A frame rate limit of 25 FPS is offered in F10 and the launcher. ([#162](https://git.gtahub.st/skuza/vodka/pulls/162), `@hombagay`)
- The first processor figure after you reopen the full panel is correct, and the busiest thread is no longer mixed up with an older one. ([#193](https://git.gtahub.st/skuza/vodka/pulls/193), `@Ibn_batutta`, adapted)
- The launcher and F10 now say that async compute only works with 5 rendering threads. On most PCs more are used, so the switch did nothing. ([#116](https://git.gtahub.st/skuza/vodka/pulls/116), `@rodziggy`, adapted), ([#167](https://git.gtahub.st/skuza/vodka/pulls/167), `@Ibn_batutta`)
- If the launcher's page cannot start, it tries once more with a separate browser profile. ([#241](https://git.gtahub.st/skuza/vodka/pulls/241), `@hombagay`)
- The error box at startup opens in front of other windows. ([#230](https://git.gtahub.st/skuza/vodka/pulls/230), `@hombagay`)
- `vodka-continued.exe` has the VODKA icon. ([#256](https://git.gtahub.st/skuza/vodka/pulls/256), `@hombagay`)
- 28 error messages were translated to Simplified Chinese, and about a dozen others to all launcher languages. ([#257](https://git.gtahub.st/skuza/vodka/pulls/257), `@hombagay`), ([#203](https://git.gtahub.st/skuza/vodka/pulls/203), `@rodziggy`, adapted)
- On Linux laptops, the launcher waits long enough for a sleeping NVIDIA card to answer. ([#237](https://git.gtahub.st/skuza/vodka/pulls/237), `@imbusy`)

### For troubleshooting

These changes explain a problem better. They do not repair it.

- System checks and crash cards mention processor and memory errors that Windows has logged. Only their number is read. ([#240](https://git.gtahub.st/skuza/vodka/pulls/240), `@hombagay`)
- Crash cards now name heap corruption and a full thread stack. ([#202](https://git.gtahub.st/skuza/vodka/pulls/202), `@rodziggy`, adapted)
- Faults inside Windows' own D3D12 file get a card of their own, without advice that does not apply. ([#207](https://git.gtahub.st/skuza/vodka/pulls/207), `@hombagay`, adapted)
- If a native mod was involved in a crash, the card names mods as a possible cause and says how to test without them. ([#211](https://git.gtahub.st/skuza/vodka/pulls/211), `@hombagay`)
- If the game ended because the graphics card did not answer for 20 seconds or more, the card says so. ([#169](https://git.gtahub.st/skuza/vodka/pulls/169), `@Ibn_batutta`)
- Any damaged `.rpf` file is recognised, not only `packs.rpf`. ([#212](https://git.gtahub.st/skuza/vodka/pulls/212), `@hombagay`, adapted)
- If Windows lost the drive while playing, the launcher says that and no longer blames the game files. ([#229](https://git.gtahub.st/skuza/vodka/pulls/229), `@hombagay`)
- `LARP_COMPUTE_RUN` can now be tried on NVIDIA cards under Windows against graphics card hangs. It is off unless you set it, and not proven to help. ([#249](https://git.gtahub.st/skuza/vodka/pulls/249), `@hombagay`)
- The warning about slow shader building names the driver calls that are running. ([#243](https://git.gtahub.st/skuza/vodka/pulls/243), `@hombagay`)
- The log says when `LARP_DEFER_LISTS` has switched deferred lists off. ([#143](https://git.gtahub.st/skuza/vodka/pulls/143), `@hombagay`)
- Graphics card crash reports also name the work before the point where the card stopped. ([#141](https://git.gtahub.st/skuza/vodka/pulls/141), `@hombagay`)
- Reports about waiting for the graphics card leave room for the work that matters. ([#210](https://git.gtahub.st/skuza/vodka/pulls/210), `@Ibn_batutta`)
- The log shows both limits for shader building while you play. ([#213](https://git.gtahub.st/skuza/vodka/pulls/213), `@Ibn_batutta`, adapted)
- `LARP_LOG_HITCH_DETAIL` accepts more ways to say "on", and the log says at the start whether it is on. ([#208](https://git.gtahub.st/skuza/vodka/pulls/208), `@Ibn_batutta`, adapted)
- Detailed hitch reports split the time spent on streamed textures into five steps. ([#221](https://git.gtahub.st/skuza/vodka/pulls/221), `@hombagay`, adapted)
- Hitch reports give three different waits their own names. ([#43](https://git.gtahub.st/skuza/vodka/pulls/43), `@Ibn_batutta`)
- The optional trace of submissions no longer subtracts work that was done earlier on another thread. ([#42](https://git.gtahub.st/skuza/vodka/pulls/42), `@Ibn_batutta`)

### Developers and packaging

- Release programs no longer contain the folder names of the PC that built them, and the release script refuses a package that does. (this fork)
- The package holds the licence texts of libopus and libdeflate. (this fork)
- The project lives on GTA Hub. A workflow for GitHub Actions can build and publish releases by hand. It skips four tests that need a graphics card and leaves the comparison of shader bytes to packaging. (this fork)
- Source files keep fixed line endings, so builds from different PCs can use the same shader cache. (this fork)
- The shader table and its tests match this fork's road fix. (this fork)
- Code, launcher styles and shader sources that nothing used are gone. (this fork)
- The code graph used for development covers fewer folders. (this fork)
- Dead GitHub links in the documents lead to the copies on GTA Hub. ([#216](https://git.gtahub.st/skuza/vodka/pulls/216), `@rodziggy`, adapted)
- The Linux link in the issue form works again. ([#114](https://git.gtahub.st/skuza/vodka/pulls/114), `@rodziggy`, adapted, only this link)
- PS5 Pro can be chosen in bug reports. ([#219](https://git.gtahub.st/skuza/vodka/pulls/219), `@Ibn_batutta`)
- The run record accepts the same upscaler and colour filter values as the game. ([#215](https://git.gtahub.st/skuza/vodka/pulls/215), `@rodziggy`)
- In input scripts, a new press of a button is no longer ended by the release of an earlier one. ([#115](https://git.gtahub.st/skuza/vodka/pulls/115), `@rodziggy`)
- The list of regression tests points to the right file again. ([#117](https://git.gtahub.st/skuza/vodka/pulls/117), `@rodziggy`)

## Good to know

Watch for these while you play:

- **The first start can take longer.** Coming from the original or from an early version of this fork, the list of prepared shaders is made again, and coming from the original the changed road shaders too. Keep your shader cache.
- **Objects may appear a moment late.** That is the price of shorter freezes. An object that stays missing is worth a report.
- **One wait has no limit.** The first time the shader for distant window lights is built, the game waits until it is ready.
- **Flickering, wrong colours or textures that load again** can point to the memory changes. Sharing can be switched off, see below.
- **Neural Rendering may stay paused for longer** when video memory is short.
- **Only DLSS frame generation pauses while minimized.** FSR and XeSS are unchanged.
- **A drifting right stick** that rests past about 25% keeps the mouse off the weapon wheel and similar screens.
- **Playing with a controller only, and Reflex 2 Frame Warp on:** it now uses its gentler profile in vehicles, because the seat is known. Frame Warp is off by default.
- **After saving keys in F10**, look for a new comment in `bindings.ini`. It marks a line that could not be read.
- **The title screen fix leaves no line in the log** when it steps in.

What you can switch off or on:

| Setting | Effect |
| --- | --- |
| `LARP_ALIAS_SHARE=0` | Render targets no longer share video memory. Uses more of it. |
| `LARP_TRIM_EMPTY_PAGES=0` | Empty game memory stays in RAM even when RAM is short. |
| `LARP_KIND_LOOKUP_GUARD=0` | Turns off the title screen fix. |
| `LARP_COMPUTE_RUN=8` | Adds a wait after every 8 compute steps, or any number you choose. NVIDIA under Windows. May cost speed. Remove it to turn it off. |
| `LARP_LOG_HITCH_DETAIL=1` | More detail about long frames in the log. |
| `LARP_LOG_THREAD_CPU=1` | Logs the busiest threads while the full performance panel is open. |
| **Neural Rendering**, **Frame generation**, **Async compute** | Can be turned off in the launcher's settings. |

The names in capitals are environment variables. Close the launcher, set the variable and start the launcher from the same PowerShell window:

```powershell
$env:LARP_ALIAS_SHARE = '0'
.\vodka-continued-launcher.exe
```

The other changes have no switch. To go back, restore the copy of your folder.

This fork's builds do not use the performance profile that the original's builds use, so they may run slightly slower.

## Install

You need a working VODKA folder. If you have none, follow the [quick start in the guide](https://git.gtahub.st/ClemEsBot1/vodka-continued/src/branch/main/docs/vodka-guide.md#quick-start) with the files from this fork.

1. Close the game and the launcher.
2. Copy your VODKA folder, your saves and your launcher settings to a safe place. **Settings → Launcher → Folders** shows where your saves are. The launcher settings are in `launcher-config.json`, in `%APPDATA%\app.skuza.vodka` or beside the launcher.
3. Download `vodka-continued-win64.zip` and `SHA256SUMS.txt` from the [releases page](https://github.com/Cr1TiKa7/frostbite/releases), and `vodka-continued-hustler-win64.zip` if you want Hustler. Compare the checksum with `Get-FileHash -Algorithm SHA256 .\vodka-continued-win64.zip`.
4. Extract the ZIP over your VODKA folder and replace the files. Your runtimes and mods stay in place.
5. Start `vodka-continued-launcher.exe` from that folder. It should show **v0.2.0**.
6. Delete `vodka.exe` and `vodka-launcher.exe` if they are still in the folder. They are the old programs under their old names. Point your own shortcuts, and anything that watches for `vodka.exe`, to the new names. If you raised the driver's shader heap or chose the graphics card for `vodka.exe`, **System → Health** offers it again for the new name.

**Coming from the original, from Vodka Continued or from Frostbite 0.1.x, install this version by hand.** Their launchers do not offer it.

Frostbite does not look for updates. Install a later version by hand, in the same way.

Installing a release of the original by hand replaces this fork's changes.

### Linux (experimental)

Nobody has played this build on Linux yet. The launcher was tested on Ubuntu 22.04 without the game. Reports are welcome.

Download `vodka-continued-linux-x86_64.tar.gz` and `SHA256SUMS.txt` from the [releases page](https://git.gtahub.st/ClemEsBot1/vodka-continued/releases), extract it into a new folder and start `vodka-continued-launcher`. You need Proton with [umu-launcher](https://github.com/Open-Wine-Components/umu-launcher), or Wine with vkd3d-proton. The [Linux guide](linux/README.md) has every step. Updates on Linux are installed by hand.

## Report a problem

Use [Frostbite's issues page](https://github.com/Cr1TiKa7/frostbite/issues), not the original's. Say what you did, which graphics card and driver you have, and add `launcher.log`. Check the log for personal details first.

## Requirements

- Windows 10 or 11 (64-bit) and a processor with AVX2. For Linux, see [above](#linux-experimental).
- An NVIDIA RTX card with 8 GB of video memory or more. AMD Radeon RX 6000 and newer, and Linux, are experimental.
- Your own copy of the Xbox Series title. No game files are included.

Everything else, such as settings, HDR, mods, ultrawide, controls, Linux and troubleshooting, is in the [original VODKA guide](https://git.gtahub.st/ClemEsBot1/vodka-continued/src/branch/main/docs/vodka-guide.md).

## Build from source

You need Rust through rustup, Visual Studio Build Tools with the C++ workload and Windows SDK, the DirectX Shader Compiler, Node.js 24 and pnpm 11. NSIS is needed only for the installer.

```powershell
.\scripts\check.ps1            # Run the checks
.\scripts\build-release.ps1    # Build the package into dist\
.\scripts\build-release.ps1 -WithHustler    # Build the Hustler package too
```

Details are in the [guide](https://git.gtahub.st/ClemEsBot1/vodka-continued/src/branch/main/docs/vodka-guide.md#build-from-source).

## Modified version

This is a modified version of VODKA by skuza, which was at <https://git.gtahub.st/skuza/vodka> until the project shut down. ClemEsBot1 has modified it since 2026-12-22. This version is dated 2026-12-24. Its source and releases are at <https://git.gtahub.st/ClemEsBot1/vodka-continued>. It is not an official VODKA release, and the original project does not support it.

Frostbite is a modified version of Vodka Continued 1.0.2, dated 2026-12-25. It adds Hustler as a second engine and changes the name, icon, colours and update behaviour of the launcher. Its source and releases are at <https://github.com/Cr1TiKa7/frostbite>. Neither Vodka Continued nor CoinTosser supports it.

The licence is **GPL-3.0-or-later**, as for the original. See [LICENSE](https://git.gtahub.st/ClemEsBot1/vodka-continued/src/branch/main/LICENSE). The licence texts of bundled libraries are in the `licenses` folder of the package.

No game files are included. Some shaders in [`shaders/replace`](https://git.gtahub.st/ClemEsBot1/vodka-continued/src/branch/main/shaders/replace) are adapted from translations of the title's own shaders.

## Credits

Hustler is by CoinTosser, also under GPL-3.0-or-later. Its source is in [`engines/hustler`](engines/hustler), with its own [credits](engines/hustler/CREDITS.md) and a [list of our changes](engines/hustler/UPSTREAM.md).

Thanks to skuza and to everyone whose work VODKA is built on. They are named in the [credits of the original](https://git.gtahub.st/ClemEsBot1/vodka-continued/src/branch/main/docs/vodka-guide.md#license-and-credits).

Thanks to the authors of the pull requests used here: `@Ibn_batutta`, `@hombagay`, `@rodziggy`, `@groster17800`, `@Nikita-P`, `@xicvz`, `@adwen-007`, `@corych`, `@HabibX34`, `@imbusy`, `@lixonik`, `@zDiazG`.
