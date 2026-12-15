# Fixing the RX 7000 (RDNA 3) GPU crash in larp with `LARP_LEAVE_OUT`

How we stopped this crash on an RX 7900 XT. On our card, one session afterwards ran 10.5 hours with about 4.3 hours of play and no crash.

## 1. Is this your crash?

All of these should match:

- **The game closes on its own while you play.** The launcher window says `exit -2005270523`. In hexadecimal that is `0x887A0006` (`DXGI_ERROR_DEVICE_HUNG`); some logs say "device removed".
- **The screen freezes for about 2 seconds first,** then Windows resets the graphics driver.
- **It keeps happening in the same place or scene,** after anything from 2 minutes to 2 hours.
- **The card is an AMD RX 7000 (RDNA 3).** At least eight RX 7900 XT/XTX owners report it, on every larp-based build (larp-amd, LarpCity, Sousa, jaxe, SAS and others). RX 6000 and 9000 cards get similar hangs.

**What happens inside:** we captured the hang with AMD's Radeon GPU Detective. The card stops in a **mesh shader**: hundreds of copies of one mesh shader all wait at its last step (handing over finished triangles) and never move on. It is not a loop in the translated shader and not a memory fault. It looks like a driver or hardware problem with that kind of draw on RDNA 3. Nobody has a real fix yet.

**The workaround:** tell larp not to draw the mesh shader the card gets stuck in. That place then stops crashing. The cost is that whatever the shader draws is missing (for example overhead wires).

## 2. Turn on crash data

Crash data lets larp's log name the exact shader the card stopped in. Add this to your launcher (examples in section 6):

```
LARP_D3D12_DRED=1
```

Crash data costs a few percent of fps: about 4 fps (8–9%) in our test. Turn it off again once you are past the crash (step 5).

## 3. Make it crash once and find the shader

1. Start the game with crash data on, go back to where it crashed, and let it crash.
2. Open the crash report. It is `crashes.log` in larp's data folder, for example `data\7952987A\crashes.log` next to your launcher (or `%LOCALAPPDATA%\larp\...` in packaged builds). The same text is also at the end of the session log (`play.log` or similar).
3. Find the **newest** report (the one at the bottom), and in it search for:
   ```
   the first not finished
   ```
4. That line names the draw the card got stuck on, for example:
   ```
   command 82 (op 5 ExecuteIndirect, the first not finished): indirect [mesh 4e12d1e7c112dfc2, pixel a5650efaef2741c6]
   ```
5. Take the **mesh** hash, the 16 characters after `mesh` (here `4e12d1e7c112dfc2`). Don't use the pixel hash: in our crashes the problem is always the mesh shader, and the pixel shader is shared with many other draws.

If there is no `the first not finished` line, look for `a list stopped at command N of M`: the command with number N in that list is the one to use.

## 4. Leave it out

Add the hash to `LARP_LEAVE_OUT`. With more than one, separate them with commas and no spaces:

```
LARP_LEAVE_OUT=38d7a05a71b688dd,ba8d52f4ea1a1bac,04b9be3756e8f41c,38ad582f523fd7cf,b09233175cb86373,4e12d1e7c112dfc2
```

Restart the game. In the new session log you should see lines like:

```
pipeline: left out pipeline=... reason="named in LARP_LEAVE_OUT"
```

That confirms larp read your list. Go back to the place that crashed: it should get through now.

If it crashes again **somewhere else**, repeat steps 3–4 with the new hash. Each new place needed one more hash for us.

## 5. When it's stable, turn crash data off

Remove `LARP_D3D12_DRED=1`, or put a `#` in front of it, to get the fps back. Keep `LARP_LEAVE_OUT`. Turn crash data on again only if a new crash shows up.

## 6. Where to put the lines

**PowerShell launcher (`launch.ps1` or similar):**

```powershell
$env:LARP_LEAVE_OUT = '38d7a05a71b688dd,ba8d52f4ea1a1bac,04b9be3756e8f41c,38ad582f523fd7cf,b09233175cb86373,4e12d1e7c112dfc2'
$env:LARP_D3D12_DRED = '1'   # only while hunting a crash
```

**Batch launcher (`.cmd`):**

```bat
set LARP_LEAVE_OUT=38d7a05a71b688dd,ba8d52f4ea1a1bac,04b9be3756e8f41c,38ad582f523fd7cf,b09233175cb86373,4e12d1e7c112dfc2
set LARP_D3D12_DRED=1
```

**Launchers with an "extra switches" box** (larpslop, Op-Lite's `bin\extra-env.txt` and others): add one `NAME=value` per line.

The lines must come before larp starts, in the same script that starts it.

## 7. Known hashes

| Mesh shader | What we know | Seen on |
|---|---|---|
| `38d7a05a71b688dd` | Hang in a group of mesh draws (larp-amd issue 153's fix) | RX 7900 XTX, RX 7900 XT (ours) |
| `ba8d52f4ea1a1bac` | Same group of draws | RX 7900 XT (ours) |
| `04b9be3756e8f41c` | Same group of draws | RX 7900 XT (ours) |
| `38ad582f523fd7cf` | The game's cable shader (`MSNC_VS_Cable`). **Overhead wires and power lines disappear.** Also on jaxe issue 3's list (7 of 11 hangs there) | RX 7900 XT (ours and others) |
| `b09233175cb86373` | A general geometry mesh shader (`MS_VS_Transform`). Nothing obvious was missing for us | RX 7900 XT (ours, jaxe issue 3) |
| `4e12d1e7c112dfc2` | Crashed 3 times out of 3 in one zone; this is the one we captured with Radeon GPU Detective | RX 7900 XT (ours) |
| `4cc64e0e379e2541` | jaxe leaves it out on every AMD card: the hospital cutscene crash (Jason's rescue). Not tested by us | RX 7900 XT (others) |
| `06a8af4c912176a2` | larpslop and LarpCity skip it automatically on RX 9000 and RX 7000 | RX 9000 / 7000 |
| `d36148c34da53e8c` | jaxe leaves it out on AMD: a draw in a diving mission. Not tested by us | AMD (jaxe) |

You can start with the first six. Add the others only if you crash in those places. Every hash you add hides what that shader draws, so add only the ones you need.

## 8. If leaving out shaders doesn't hold

Some RX 7900 owners found the hang just moved to a new shader each time (LarpCity issue 4879). Two settings made it much rarer for them, at a small fps cost:

- `LARP_GPU_TIMING=1`: larp waits for each batch of work before preparing the next, so the card never has a deep pile queued. 6 h 44 min without a crash on an RX 7900 XTX, where before it crashed after 80 min, 2 h 28 min and 1 h 20 min.
- A cap of 128 queued lists instead of 256: this needs a code change in larp (`LATE_MOST` in `crates/larp-gpu/src/host.rs`) and a rebuild. 6 h 53 min without a crash on an RX 7900 XT.

## 9. Going deeper (optional)

To see exactly where the card is stuck, AMD's **Radeon GPU Detective** works on RDNA cards:

1. Get the Radeon Developer Tool Suite from gpuopen.com.
2. Open the **Radeon Developer Panel**, connect it to `localhost`, and turn on **Crash Analysis** (with hardware crash analysis).
3. Play to the crash. A `.rgd` dump is written to `Documents\rgd_dumps`.
4. Run `rgd.exe --parse <dump>.rgd --all-disassembly -o report.txt`. It lists the waves in flight and the instruction each is stuck on.

Turn Crash Analysis off afterwards: it slows the game while it's on.
