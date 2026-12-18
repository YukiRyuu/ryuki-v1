# Changelog

## Ryuki V1.3.2 (18 December 2026)

Changes since Ryuki V1.3.1 (earlier the same day). The program is the same; the launcher changed.

### New

- **A check for files Ryuki doesn't ship.** Windows loads a `dxgi.dll`, `d3d12.dll`, `version.dll` and the like from beside `larp.exe` into the game, and larp loads every `.dll` and `.asi` in `Larp\mods`, `bin\mods` and `%LOCALAPPDATA%\larp\mods`. OptiScaler as `bin\dxgi.dll` loaded its own FidelityFX files in place of Ryuki's, overrode FSR 4's check of what the card supports and hooked the graphics device; an RX 6700 XT stopped responding 51 seconds into the world. The launcher now names such files (OptiScaler, ReShade, MFG Unlocker, Special K or unknown) and asks: **Yes** moves them to `Larp\mods-off` (files in `%LOCALAPPDATA%\larp\mods`, shared with other larp builds, stay there and are not loaded), **No** keeps them, **Cancel** quits. The answer is remembered for the same set of files (`mods-choice.txt`).
- **OptiScaler mode.** With OptiScaler kept: crash data is on (`LARP_D3D12_DRED`, about 4 fps), and Ryuki's own frame generation is left off when OptiScaler makes frames (its `FGOutput`). A hang with OptiScaler kept asks again at the next start.
- **Crash data after a hang.** When a session ends with the graphics card stuck (device removed, hung or reset, or a host GPU failure in `crashes.log`), the next session turns crash data on by itself and says so; it switches off after a session without a hang (`crash-data-next.txt`).

### Changed

- **Mip drop hold only on cards with 16 GB or more** (was 12 GB or more). It keeps sharper texture levels a little longer; a 12 GB RX 6700 XT at Series S 1080p native render filled its usable video memory (10.8 GB) within 15 minutes.

## Ryuki V1.3.1 (18 December 2026)

Changes since Ryuki V1.3 (earlier the same day). The program is the same; the zip and the launcher changed.

### Fixed

- **NVIDIA RTX cards upscale with DLSS.** The V1.3 zip had no NVIDIA DLSS upscaler, so RTX cards fell back to AMD FSR (an RTX 5080 at 4K output and half render size showed pixelated nitro flames and noisy shadows). The zip now carries NVIDIA's DLSS upscaler in `bin\dlss` (version 310.9.16), and the build uses it first on RTX cards. AMD and Intel cards are unchanged.
- **Launcher text and contrast**: light text everywhere and a darker see-through background, so the window reads well over bright pictures.

## Ryuki V1.3 (18 December 2026)

Changes since Ryuki V1.1 (17 December 2026). Measured on an RX 7900 XT unless said otherwise. (There is no V1.2: tester builds between the two were named V1.1-lab.)

### New

- **Smoother 1% lows: mip drop hold** (`LARP_DROP_HOLD_MS`). After the game raises a texture to finer levels, its drops wait 2 seconds, so the streaming no longer flips levels back and forth every frame. Bench on the island road and the house: 1% lows up about 7 fps (house 34.5 -> 38-41), same average fps, same picture. On by default for cards with 12 GB or more; cards with less keep the old behaviour until it is tested there.
- **F9 performance panel**, redrawn as a full panel of its own in the build's colour.
- **New launcher window**: see-through and frosted on Windows 11 (a dark rounded panel on older Windows), in the F9 panel's colours. Picture and render size are tiles, frame generation and the fps panel are switches, the rest is folded under "More options", and every choice has a plain-words tip (hover it). It passes the game exactly the same settings as before.
- **Fewer first-session stutters**: a new install keeps our play's pipelines loaded from its first session (the launcher ships the list of pipelines our play draws with).

### Fixed

- **NVIDIA cards**: shaders keep 32-bit maths for 16-bit values. With native 16-bit maths the driver refused 40 shaders on an RTX 3060 (dark streaks on characters).
- **NVIDIA frame generation**: Auto uses DLSS frame generation only on RTX 40 and 50 cards; older NVIDIA cards get AMD FSR's.

## Ryuki V1.1 (17 December 2026)

Changes since Ryuki V1 (16 December 2026). Measured on an RX 7900 XT unless said otherwise.

### New

- **Frame generation method** in the options window: Auto, Intel XeSS, AMD FSR or NVIDIA DLSS. Auto picks by card: Intel XeSS on RX 6000 and RX 7000 (AMD FSR's broke up around the character on fast mouse turns, XeSS's does not), AMD FSR on RX 9000, NVIDIA DLSS on NVIDIA cards.
- **Intel XeSS frame generation** (Intel's XeSS-FG SDK in `bin\xess`, `LARP_FRAME_GENERATOR=xess`). It costs about 5 real fps next to FSR's (route: 67.3 against 72.7).
- **NVIDIA DLSS frame generation through NVIDIA Streamline** (`bin\streamline`): larp's own DLSS frame generation was refused by the driver on an RTX 5090.
- **Picture extras** (ideas from the larp-more-better build):
  - **Texture sharpness: Console** (the default): the game's second texture bias, which V1 left out, so roads, walls and ground are as sharp as on the console (road detail +31% in our test, no fps or video memory cost). Softer and Off are there too.
  - **Game settings: PS5 Pro**: 14 of the game's own quality settings raised (reflections, lighting, global illumination, shadows). About 2 fps less; made for 16 GB cards.
  - **16x texture filtering** (off by default).
  - **Hair in the sun's shadows** (off by default; backlit hair no longer glows; game version 1.0.2.1 only).
- **Render size "Native: 100%"**: the picture is drawn at full size and FSR only smooths edges.
- **Picture "Series X, 1080p"**. Auto now gives up picture quality only for video memory (the 8 GB setting under 10 GB, Series S under 15 GB, else Series X); a slower card gets a smaller output and render size instead.
- **In-game photos**: the phone camera and Photo Studio save full-size PNG files in `Pictures\GTA VI Photos`.

### Fixed

- **RX 6000 cards**: the shaders that hang RX 7000 cards are left out on RX 6000 too (an RX 6800 XT hung at the first world load).
- **Cards under 10 GB**: road textures and markings no longer go missing (the game's streaming pool keeps its own budget; only its categories are lowered).
- **Faster start**: the launcher no longer checks every file of the cache at each start (over half a million after some play).

### Other

- Warnings before the options window on cards under 6 GB of video memory (the game needs more), and when PS5 Pro is picked on a card under 15 GB.
- The launcher's start line names the frame generation method in use.
- A hand-rewritten light shader tried in the V1.1 test builds was taken out again: it made a flickering dark patch on lit ground at night.
