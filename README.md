# Ryuki V1.3.2

A build of **larp**, a compatibility layer that runs an Xbox Series title on Windows from files you supply, tuned and tested on an **AMD RX 7900 XT (RDNA 3)**. It's the build we play: sessions of 10+ hours without a crash.

**This repository contains no game files, code or assets.** You need your own copy of the game (the folder with `game_scarlett_master.exe`). It is not affiliated with or endorsed by the game's developer or publisher.

Ryuki V1 stands on the work of the larp community and many upstream projects: see [Credits](#credits) and [CREDITS.md](CREDITS.md).

**New in V1.3.2:** the launcher asks before starting with OptiScaler, ReShade or other files Ryuki doesn't ship (OptiScaler made an RX 6700 XT stop responding): move them aside, or keep them with crash data on. After a graphics card hang, the next session records crash data by itself. The texture streaming fix (mip drop hold) is now only on cards with 16 GB or more.

**New in V1.3.1:** NVIDIA RTX cards upscale with DLSS (the V1.3 zip lacked NVIDIA's upscaler and fell back to FSR), and the launcher's text is easier to read.

**New in V1.3:** smoother 1% lows (a texture streaming fix, on for cards with 16 GB or more), a new F9 performance panel, NVIDIA fixes (no dark streaks on characters, DLSS frame generation only on RTX 40 and 50) and fewer first-session stutters. Everything that changed is in [CHANGELOG.md](CHANGELOG.md).

---

## Just want to play? (no building)

1. Go to **[Releases](../../releases)** and download the zip of the latest release (`Ryuki-V1.3.2-....zip`).
2. Right-click it, **Extract All…**, and pick a normal folder, for example `D:\Games\Ryuki`. Don't use Program Files, and don't start it from inside the zip.
3. Double-click **`PLAY.cmd`**. If Windows says "Windows protected your PC", click **More info**, then **Run anyway**.
4. The Ryuki window opens and shows your PC. **Auto** has already picked settings for your card, so you can just click **Play**. Hover any choice to see what it does.
5. The first time, pick your game: the file `game_scarlett_master.exe` in your game folder.
6. **The first start takes about 15–25 minutes**, and the game looks stuck or very slow while it prepares the graphics. Don't close it. Later starts are quick.
7. Keep the black window open while you play. In game, **F9** shows or hides the fps panel and **F10** opens the settings.

You need Windows 10 or 11 and a graphics card with 8 GB of video memory or more (AMD or NVIDIA). If a message says something from Microsoft is missing (the Visual C++ runtime), click **Yes**, install it, and start `PLAY.cmd` again.

Your saves are in the `Larp\data` folder. Keep that folder when you update to a newer version.

If it crashes, a `Ryuki-logs-....zip` appears on your Desktop. Send it to us with your card's name.

### The window

![The Ryuki V1.3 launcher: picture and speed choices as tiles and switches, Play button](docs/images/ryuki-v13-launcher.png)

**Picture** and **Speed** are shown first; everything else is under **More options**. On Windows 11 the window is see-through and frosted; older Windows shows it as a dark panel.

| Option | What it does |
|---|---|
| Picture: Series X, 1440p | Best picture. Needs 16 GB of video memory or more |
| Picture: Series X, 1080p | Best picture, faster. For 16 GB cards that aren't among the fastest |
| Picture: Series S, 1440p | Lighter textures and effects, for 10–12 GB cards |
| Picture: Series S, 1080p | Faster, for weaker cards |
| Picture: 8 GB card | Experimental: some textures are missing or wrong, and it may stutter |
| Render size | How big the picture is drawn before FSR enlarges it. Smaller is faster and softer |
| Frame generation | Shows about twice as many pictures. Keep it on unless it bothers you |
| FPS panel | Shows frames per second and CPU / GPU use; **F9** shows and hides it in game |
| Frame generation method | Auto picks by card; or choose Intel XeSS, AMD FSR, or NVIDIA DLSS (NVIDIA cards only). FSR gives a few more real frames but can break up around the character on fast mouse turns on RX 6000 / 7000 |
| Play in a window | Instead of full screen; useful for recording or a second screen |
| Unlock fps above 60 | Experimental. The game itself runs faster than on a console |
| 4K output | 3840 x 2160 output for 4K screens, about a quarter fewer frames than 1440p. Needs 12 GB+ |
| HDR | For HDR screens. Turn on **Use HDR** in Windows display settings first |
| Render size: Native 100% | Drawn at full size; FSR only smooths edges. Sharpest and heaviest |
| Game settings: PS5 Pro | 14 of the game's own quality settings raised (reflections, lighting, global illumination, shadows). About 2 fps less; made for 16 GB cards. Console puts them back |
| Texture sharpness | **Console** (default): textures as sharp as on the console; larp left out one of the game's texture settings before. **Softer**: halfway. **Off**: as before |
| 16x texture filtering | Off by default; no visible change in our test |
| Hair in the sun's shadows | Off by default; backlit hair no longer glows. Game version 1.0.2.1 only |

Your choices are remembered in `Larp\options.txt`.

In-game photos (the phone camera, Photo Studio) are saved as PNG files in `Pictures\GTA VI Photos`.

---

## Performance on our PC

RX 7900 XT 20 GB, Ryzen 7 7800X3D, 32 GB RAM, 2560x1440 monitor. Real frames; frame generation doubles what you see.

| Setup | Real fps | Shown fps | Draws/frame | Video memory |
|---|---|---|---|---|
| Series X, 1440p, render 67%, normal play (60 cap) | 52 (slowest 1%: ~41) | 104 | ~5,500 | 13.4 GB |
| Series X, 1440p, benchmark route (uncapped) | 62 | 124 | ~5,000 | 13.4 GB |
| Series X, 4K output (render 2560x1440) | 40 | 78 | ~5,200 | 14.8 GB |
| Series S, 1440p (uncapped) | 65 | 130 | ~3,500 | 8.8 GB |
| Series S, 1080p (uncapped) | 78 | 155 | ~4,300 | 9.3 GB |

The graphics card is the limit (98–100% busy).

**New in V1.3:** the mip drop hold raised the benchmark's 1% lows by about 7 fps (in the house: 34.5 → about 41; on the island road: about 40 → 43), with the same average fps and the same picture.

![Ryuki V1 benchmark at 1440p: 62 real fps, 124 shown, by zone](docs/images/ryuki-v1-1440p.png)

![Ryuki V1 at 4K output: 40 real fps, 78 shown](docs/images/ryuki-v1-4k.png)

![Progress from LarpCity 1.3.1 (35.6 fps) to Ryuki V1 (56.1 fps) in a busy city scene](docs/images/ryuki-v1-progress.png)

---

## What the launcher does for other cards

`launcher/play-ryuki-v1.ps1` reads your card's name and video memory, your screen size and CPU threads, then:

- **Picture "Auto"**: video memory alone decides what the picture gives up: Series X from 15 GB, Series S for 10–15 GB, the 8 GB mode below 10 GB. The card's speed decides only the output (1080p on weaker cards) and the render size.
- **Render size "Auto"**: 67% on high-end cards (and mid-range cards at 1080p), 58% on mid-range, 50% on others.
- **Left-out shaders** (`LARP_LEAVE_OUT`): only on RX 7000 (RDNA 3) and RX 6000 (RDNA 2) cards, where those shaders hang the driver. See [docs/rdna3-crash-leave-out-guide.md](docs/rdna3-crash-leave-out-guide.md).
- **Wave-size tuning** (`LARP_MESH_WAVE32`, `LARP_WAVE64_*`): AMD only.
- **Mip drop hold** (`LARP_DROP_HOLD_MS=2000`): on cards with 16 GB or more (12 GB cards had it in V1.3 and V1.3.1). A texture's finer levels are kept 2 s after the game raised them, so streaming stops flipping them back and forth (smoother 1% lows).
- **NVIDIA**: shaders keep 32-bit maths for 16-bit values (`LARP_NATIVE_F16=0`; with native 16-bit maths the driver refused 40 shaders on an RTX 3060).
- **First session**: the pipelines our own play draws with are kept loaded from a new install's first start (`launcher/pipeline-seed`), so fewer stutters the first time through.
- Upscaling: NVIDIA DLSS on RTX cards (`bin\dlss`, V1.3.1), AMD FSR on every other card. Frame generation (Auto; the options window can pick another): Intel XeSS's on RX 6000 / RX 7000 (`bin\xess`; FSR's broke up around the character on fast mouse turns), AMD FSR's on RX 9000, DLSS's through NVIDIA Streamline on RTX 40 / 50 (`bin\streamline`), AMD FSR's on older NVIDIA cards.

`play-ryuki-v1.ps1 -DryRun` prints the settings it would use without starting the game.

---

## Build it yourself

You need, on Windows 10/11 x64:

1. **Rust** via [rustup](https://rustup.rs). The version is pinned in `rust-toolchain.toml`; rustup fetches it.
2. **Visual Studio 2022 Build Tools** with "Desktop development with C++".
3. **Windows 10/11 SDK**, which brings `dxc.exe` for the replacement shaders. Or set the `DXC` environment variable to a `dxc.exe`.

```powershell
git clone <this repository>
cd ryuki-v1
cargo build --release -p larp
```

The first build takes about 5–10 minutes. To play your own build, take a release zip and replace:

- `Larp\bin\larp.exe` with `target\release\larp.exe`
- `Larp\bin\shader-replace\` with `target\shader-replace\`

The `bin\fsr` (AMD FidelityFX), `bin\dlss` (NVIDIA DLSS 310.9.16), `bin\streamline` (NVIDIA Streamline 2.14.16) and `bin\D3D12` (Microsoft D3D12 Agility SDK) files aren't built from source; keep the ones in the release zip.

### Repository layout

| Path | What's there |
|---|---|
| `apps/larp` | The program itself |
| `crates/` | larp's parts: loader, system emulation, graphics, shader translator, file formats |
| `shaders/replace` | Hand-written replacement shaders, compiled at build time |
| `launcher/` | The launcher, `PLAY.cmd` and the player guide that go in the release zip |
| `docs/` | Settings reference (`environment-variables.md`), controls, troubleshooting, RDNA 3 crash guide |
| `locales/` | Translations of larp's messages |

---

## Credits

Ryuki V1 is mostly other people's work, put together, tuned and tested on RDNA 3. All of it is GPL-3.0-or-later (see [LICENSE](LICENSE)). The full list of upstream projects and every contributor is in **[CREDITS.md](CREDITS.md)**.

- **larp** (CNF, gamingwithhomie's community fork) and all its contributors, for the emulator itself, built on **VIctory** by Marvisak, **Darner** and **XCL**.
- **LarpCity**, for the base (`amd-test` branch at `0b5e87d`) and #5515 (exact normalized-code conversion).
- **golden-hour by SenorFinn**, for denormal floats flushed to zero as on the console.
- **V6.5 by a fellow tester**, for the long-session crash fixes (geometry-copy race, descriptor-slot race), leaner mesh output, the exact shader setting 13439, and the sky, water and cloud fixes.
- **jaxe** (JaxeMaster/Jaxe, MrEikka/jaxe), for loop folding in heavy shaders, the streaming-read fix, the RDNA 3 repeated-test fold and the title-barrier fix.
- **Sousa** (SousaTrashBin/larp), for mesh shaders in waves of 32.
- **iceboerg00/larp-amd** and its users, for the first RDNA 3 hang reports and leave-out fixes.
- The **RX 7900 owners** who mapped the same GPU hang in LarpCity issue 4879 and jaxe issue 3.
- **[larp-more-better](https://git.gtahub.st/larp-more-better/larp-more-better)**, for the hair-shadow patch, the eased texture bias and the PS5 Pro settings in the picture extras; comparing pictures with it showed the texture bias larp left out.
- **cuddlyblanket** ([larp-frontier](https://git.gtahub.st/cuddlyblanket/larp-frontier), [larp-universalbenchmark](https://git.gtahub.st/cuddlyblanket/larp-universalbenchmark)), for the route benchmark every number above was measured with, and the shader research notes we used to pick shader settings.
- **letilav0** ([VISE](https://github.com/letilav0/VISE), VI Script Extender), which runs that benchmark route in the game.
- **AMD FidelityFX SDK** (FSR upscaling and frame generation), **NVIDIA DLSS** (upscaling on RTX cards), **NVIDIA Streamline** (DLSS frame generation on NVIDIA cards) and the **Microsoft D3D12 Agility SDK**.

**Our own part:** choosing and porting these changes; frame generation beside the next frame (`LARP_FG_ASYNC`); HDR with frame generation (the HUD layer kept out of generated frames); heaps made one at a time against long freezes; audio decoding on its own thread; the hitch recorder; shader settings chosen with AMD's shader analyzer (plain multiply, loop folding for 23 heavy shaders); the per-card launcher; the mip drop hold against streaming hitches (V1.3); the see-through launcher window (V1.3); and the RDNA 3 GPU-hang hunt that found the left-out mesh shaders. Every setting was tested with A/B runs on our card.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE). AMD FidelityFX, NVIDIA DLSS, NVIDIA Streamline and Microsoft D3D12 Agility SDK files in the release zip come with their own licenses beside them.
