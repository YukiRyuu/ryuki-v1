# Credits and contributors

Ryuki V1 is built on the work of everyone below. Their commit history is kept in the upstream projects; this file keeps their names here.

## Tools and research Ryuki V1 was tuned with

- **cuddlyblanket**: larp-frontier (route benchmark, shader research notes) and larp-universalbenchmark. All of Ryuki V1's benchmark numbers come from that route.
- **letilav0**: VISE (VI Script Extender, MIT), which runs the benchmark route.
- **AMD**: Radeon GPU Detective, Radeon GPU Analyzer and Radeon GPU Profiler, used to find the RDNA 3 hang and tune shaders.

## Upstream projects and contributors (from larp's own credits)


### Upstream Foundations
- **CNF (`larp` commit `1c2a608`, `GPL-3.0-or-later`)** — original `larp` base preserved untouched on the [`stock-original`](https://github.com/gamingwithhomie/larp/tree/stock-original) branch.
- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and contributors (`GPL-3.0-or-later`).
- **[Darner](https://github.com/tyr0nsur/Darner)** and contributors (`GPL-3.0-or-later`) for DualSense HID, button prompts, `nv-profile`, HDR10, exposure, AMD `amdxc64` fixes, phone audio, direct mouse camera, and Z-ROX controller hold.
- **[XCL](https://github.com/ivall/xcl)** by ivall and contributors (`GPL-2.0-only`) as behavioral reference.
- **Sousa's larp** (v1.3.0 RC 5) and **Thanos Larp** (v5.5.1, `GPL-3.0`) for the XeSS frame generation integration `crates/larp-gpu/src/xefg.rs` is adapted from.
- **[larp-more-better](https://git.gtahub.st/larp-more-better/larp-more-better)** (`GPL-3.0-or-later`) for the hair-shadow patch (`apps/larp/src/hair.rs`), the eased texture bias and the PS5 Pro settings list in the launcher's picture extras; comparing pictures with it showed the second texture bias larp left out.
- **Intel XeSS SDK** (3.0.2): `libxess_fg.dll` and `libxell.dll` are Intel's, redistributed unmodified under Intel's licence (shipped beside them as `xess\LICENSE-Intel-XeSS.txt`); not under this project's licence.

### Community Contributors & Maintainers
Huge thanks to everyone whose PRs, debugging, DRED/RGD captures, and hardware testing made this fork possible:
- **Core Reviewers, GPU, Shaders, Memory & Stability:** `@vanya890`, `@ZerefDragnee1l`, `@Kal0s-design`, `@weidana678-star`, `@snakeed`, `@erdtreefaithful`, `@yyc160`, `@kadiratesdev`, `@ambrosia-works`, `@Lakanya`, `@smacket-dev`, `@prikhi`, `@SteamEngineAmur`, `@ExzoTikStyle`, `@unluckiestly`, `@mikakod`, `@az1111mb`, `@HolyRoses`, `@DriifterSelf`, `@Logan1h`, `@iws322112`, `@rtho782`, `@kirksw`, `@talfour`, `@Sans0001010`, `@owsware`, `@Bud-Open`, **Mitto** (`drawn-pipelines.txt` hot-PSO residency design).
- **AMD RDNA Debugging, Live-Quads Breakthrough & Community Forks:** `@Dyll-Dot`, `@Skilletz-ttv`, `@Spo7ty`, `@iceboerg00` (`larp-amd`), `@Bov3rs` (`larp-amd`), `@Zelbrad` (`VIda-LARP`), `@StormicK` (`larp-amd-linux`), `@MrStuffnStuff` ([`MrStuffnStuff/larp-amd-linux`](https://github.com/MrStuffnStuff/larp-amd-linux)).
- **Linux / SteamOS / Proton:** `@cadae`, `@r32601366`.
- **Controls, Input, Ultrawide, UI & Localisation:** `@greedtv92`, `@IndianStalker`, `@Kassadd`, `@860776819`, `@Logard0`, `@Lynat1k`, `@Wraithstalker90`, `@H-Bole`, `@Magn-coder`, `@SheppardX`, `@Omnicrash`, `@compl3xity1337`.
- **Fluxer Community Moderators:** **Xinsys** (`Xinsys#6772`) and **NotPecunia** (`9soqko#7988`).

Licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE).


## Commit authors in the history this build comes from

- ABDULKADİR ATEŞ
- ambrosia-works
- aptenstudio
- Arno
- az1111mb
- biega-dev
- BrandonCasa
- Bruno Magalhães
- Bud-Open
- c4k3ss
- Callimann8
- Christopher Helmbold
- compl3xity1337
- dana
- Dr.Jumbled
- DriifterSelf
- ExzoTikStyle
- eyyun
- feng
- gabrielcorreabsb
- gamingwithhomie
- greedtv92
- gunvalk
- H-Bole
- hederbrian
- Helkio
- HolyRoses
- IndianStalker
- Iván
- iws322112
- Kadir Ates
- Kal0s-design
- Kassadd
- Kirk Sweeney
- ktaylor9200
- Logan
- Logard0
- Lynat1k
- Magn-coder
- Maia
- MariaHomeless
- Mathi5
- Mert Bak
- mikakod
- Molier
- morphberry
- nathan
- niiniiniintje
- notaxeltv
- nvdw1
- Oliwier Kulczycki
- owsware
- P2xe1
- Pavan Rikhi
- Pooldead
- PrincessStellar
- r32601366
- RedactedMule
- Reece
- Renega91
- Robbie Groenewoudt
- rtho782
- Sanjeev Kumar
- Sans0001010
- sh3nw4ld
- skid
- smacket
- smacket-dev
- SnakeD
- SophieTheDoe
- Ssionn
- SteamEngineAmur
- sulcov
- susu
- talfour
- unluckiestly
- vanya890
- viceframe
- XueRuoMi
- Yve
- yyc160
- Zeref
- ZerefDragnee1l
- ZOT
