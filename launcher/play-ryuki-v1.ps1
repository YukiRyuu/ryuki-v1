# Ryuki V1.3 launcher (larp-based). Start it with "PLAY.cmd".
# It checks your PC, shows a small options window (your choices are remembered in options.txt),
# asks for the game once, and makes a log zip on your Desktop if something goes wrong.
#
# Testing only: -DryRun shows what it would start without starting it; -NoWindow skips the options window;
# LARP_CARD_TEST='<name>|<GB>|<PCI\VEN_xxxx>|<WxH>|<threads>' pretends to be another PC.
param([switch]$DryRun, [switch]$NoWindow, [string]$Snapshot = '')
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
[System.Windows.Forms.Application]::EnableVisualStyles()
$app = 'Ryuki V1.3'
function Show-Box($text, $buttons = 'OK', $icon = 'Information') {
    # -DryRun: the text goes to the console and a question is answered Yes, so a test opens no window.
    if ($DryRun) { Write-Host "[box] $($text -replace "`n+", ' ')"; return $(if ($buttons -eq 'YesNo') { 'Yes' } else { 'OK' }) }
    [System.Windows.Forms.MessageBox]::Show($text, $app, $buttons, $icon)
}
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$bin = Join-Path $here 'bin'
$exe = Join-Path $bin 'larp.exe'
$logs = Join-Path $here 'logs'
$cache = Join-Path $here 'cache'
$data = Join-Path $here 'data'

# 1. Files from a downloaded zip are marked "from the internet": unmark ours. The program's files only (this folder and
#    bin): the cache holds half a million files after some play (537,984 on 17 Dec), which made every start slow.
Get-ChildItem -LiteralPath $here -File -ErrorAction SilentlyContinue | Unblock-File -ErrorAction SilentlyContinue
if (Test-Path -LiteralPath $bin) { Get-ChildItem -LiteralPath $bin -Recurse -File -ErrorAction SilentlyContinue | Unblock-File -ErrorAction SilentlyContinue }

# 2. The folder must be a normal, writable one (not inside the zip, not Program Files).
try {
    New-Item -ItemType Directory -Force $logs, $cache, $data | Out-Null
    $probe = Join-Path $logs 'write-test.tmp'; Set-Content -LiteralPath $probe -Value 'ok'; Remove-Item -LiteralPath $probe
} catch {
    Show-Box "This folder can't be written to:`n$here`n`nUnzip the whole zip first, into a normal folder such as D:\Games\Ryuki (not Program Files, not the Desktop's zip preview), then start PLAY.cmd from there." 'OK' 'Warning' | Out-Null
    exit 1
}
if (-not (Test-Path -LiteralPath $exe)) {
    Show-Box "bin\larp.exe is missing. Unzip the whole zip again (your antivirus may have removed it: allow it, then unzip again)." 'OK' 'Warning' | Out-Null
    exit 1
}

# 3. Microsoft Visual C++ runtime (larp needs it).
$sys = Join-Path $env:SystemRoot 'System32'
if (-not ((Test-Path (Join-Path $sys 'vcruntime140_1.dll')) -and (Test-Path (Join-Path $sys 'msvcp140.dll')))) {
    $a = Show-Box "One Microsoft component is missing: the Visual C++ Redistributable (x64).`n`nClick Yes to download it from Microsoft. Install it, then start PLAY.cmd again." 'YesNo' 'Warning'
    if ($a -eq 'Yes') { Start-Process 'https://aka.ms/vs/17/release/vc_redist.x64.exe' }
    exit 1
}

# 4. This PC: the graphics card (the one with the most memory; skips built-in graphics and virtual displays),
#    its video memory, the screen and the CPU.
$card = $null
try {
    $class = 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}'
    $card = Get-ChildItem $class -ErrorAction SilentlyContinue | Where-Object { $_.PSChildName -match '^\d{4}$' } | ForEach-Object {
        $p = Get-ItemProperty $_.PSPath -ErrorAction SilentlyContinue
        $m = $p.'HardwareInformation.qwMemorySize'
        if ($m -is [byte[]]) { $m = [BitConverter]::ToUInt64($m, 0) }
        if (-not $m) { $m = $p.'HardwareInformation.MemorySize'; if ($m -is [byte[]]) { $m = [BitConverter]::ToUInt32($m, 0) } }
        [pscustomobject]@{ Name = "$($p.DriverDesc)"; Bytes = [double]$m; Id = "$($p.MatchingDeviceId)" }
    } | Where-Object { $_.Bytes -gt 0 } | Sort-Object Bytes -Descending | Select-Object -First 1
} catch { }
$memKnown = [bool]$card   # Windows' fallback figure below stops at 4 GB, so it is not trusted for the low-memory warning
if (-not $card) {
    $vc0 = Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | Select-Object -First 1
    $card = [pscustomobject]@{ Name = "$($vc0.Name)"; Bytes = [double]$vc0.AdapterRAM; Id = "$($vc0.PNPDeviceID)" }
}
$vcs = @(Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | Where-Object { $_.CurrentHorizontalResolution })
$vc = $vcs | Where-Object { $_.Name -eq $card.Name } | Select-Object -First 1
if (-not $vc) { $vc = $vcs | Select-Object -First 1 }
$sw = 1920; $sh = 1080
if ($vc) { $sw = [int]$vc.CurrentHorizontalResolution; $sh = [int]$vc.CurrentVerticalResolution }
$threads = [Environment]::ProcessorCount
if ($env:LARP_CARD_TEST) {
    $t = $env:LARP_CARD_TEST -split '\|'
    $card = [pscustomobject]@{ Name = $t[0]; Bytes = [double]$t[1] * 1GB; Id = $t[2] }
    $sw, $sh = $t[3] -split 'x' | ForEach-Object { [int]$_ }
    $threads = [int]$t[4]
    $memKnown = $true
}
$gb = [math]::Round($card.Bytes / 1GB, 1)
$name = $card.Name
$maker = 'other'
if ($card.Id -match 'VEN_1002') { $maker = 'AMD' } elseif ($card.Id -match 'VEN_10DE') { $maker = 'NVIDIA' } elseif ($card.Id -match 'VEN_8086') { $maker = 'Intel' }
$family = switch -Regex ($name) {
    'RX 9\d{3}' { 'RDNA 4'; break }
    'RX 7\d{3}' { 'RDNA 3'; break }
    'RX 6\d{3}' { 'RDNA 2'; break }
    default     { '' }
}
# Rough power, for the output and render size only (never the picture): high, mid, low.
# Testers 2026-12-16: RX 9060 XT 38 fps at 1712x960, RX 6750 XT 31 at 1488x832 (mid); RTX 3060 23 at 960x544 (low).
$tier = switch -Regex ($name) {
    '7900|9070 XT|RTX 4080|RTX 4090|RTX 5080|RTX 5090|4070 Ti SUPER'                          { 'high'; break }
    '7800|9070|9060 XT|7700|6950|6900|6800|6750|6700|RTX 4070|RTX 5070|RTX 3080|RTX 3090|RTX 4060 Ti|RTX 5060 Ti|RTX 3070|B580|A770' { 'mid'; break }
    default                                                                                    { 'low' }
}

# 5. What "Auto" picks for this card. Video memory alone decides what the picture gives up (Series S, smaller
#    textures): testers used 10-11 GB with Series X (RX 6750 XT 12 GB went past its budget at peaks), 7.2 GB with
#    Series S, and both 8 GB cards were at their limit even with the 8 GB setting. The card's speed decides only the
#    output size (1080p on slow cards) and the render size.
if ($gb -lt 10) { $autoPicture = 'low8' }
else {
    $autoPicture = $(if ($gb -lt 15) { 's' } else { 'x' }) + $(if ($tier -eq 'low') { '1080' } else { '1440' })
}
$autoRender = @{ high = 'quality'; mid = 'balanced'; low = 'performance' }[$tier]
$pictureNames = [ordered]@{
    'auto'  = 'Auto: picked for my card (recommended)'
    'x1440' = 'Series X, 1440p: best picture (16 GB+ video memory)'
    'x1080' = 'Series X, 1080p: best picture, faster (16 GB+)'
    's1440' = 'Series S, 1440p: lighter textures and effects (10 GB+)'
    's1080' = 'Series S, 1080p: faster (10 GB+)'
    'low8'  = '8 GB card (experimental): Series S, 1080p, smaller render size and textures'
}
$renderNames = [ordered]@{
    'auto'        = 'Auto (by card)'
    'native'      = 'Native: 100% (FSR as anti-aliasing; heaviest)'
    'quality'     = 'Quality: 67%'
    'balanced'    = 'Balanced: 58%'
    'performance' = 'Performance: 50%'
}
# Picture extras (2026-12-17), from larp-more-better (GPL-3.0-or-later) and its picture A/B on an RX 7900 XT
# (lab\ab-looks-still.sh): none changes the frame rate by more than run-to-run noise but the PS5 Pro settings (-2 fps).
$presetNames = [ordered]@{
    'console' = 'Console: as the Picture choice above'
    'pro'     = 'PS5 Pro: higher reflections, lighting and shadows (about 2 fps less; 16 GB+)'
}
$sharpNames = [ordered]@{
    'console' = 'Console: as on Series X (sharpest; recommended)'
    'soft'    = 'Softer: larp-more-better''s eased value (half as sharp)'
    'off'     = 'Off: blurrier, as before 17 December'
}
# The game's own quality settings that larp-more-better's "PS5 Pro" preset raises over Series X: written into
# data\7952987A\settings.ini (they have no switch of their own), and set back to default when Console is chosen again.
$proSettings = [ordered]@{
    lighting_quality = 'high'; particle_quality = 'high'; subsurface_scatter_quality = 'high'; fur_display_quality = 'high'
    pom_quality = 'high'; shadow_alpha_shadow_quality = 'high'; shadow_grass_shadows = 'high'; shadow_long_shadows = 'on'
    volumetrics_raymarch_resolution_unclamped = 'on'; bvh_quality = 'ultra'; rt_lod_light_shadows = 'on'
    global_illumination_quality = 'high'; reflection_quality = 'high'; directional_screen_space_shadow_quality = '2'
}
# Under 6 GB (2026-12-17): a 4 GB RTX 3050 Laptop GPU used 4.3 GB at the lowest settings, 1 GB past what Windows
# lets it use, and ran at about 12 fps. Such a card still gets the 8 GB setting; this says what to expect first.
if ($memKnown -and $gb -lt 6) {
    $a = Show-Box "Your graphics card has $gb GB of video memory. The game needs more than that, even with every setting at its lowest: a 4 GB card used about 1 GB more than it has and ran at about 12 fps, with long stutters.`n`nIf you go on, turn frame generation off in the next window: it needs video memory too.`n`nGo on anyway?" 'YesNo' 'Warning'
    if ($a -ne 'Yes') { exit 0 }
}

# 6. Options: remembered in options.txt, changed in the window.
$optFile = Join-Path $here 'options.txt'
# Frame generation method (2026-12-17). Auto: Intel XeSS on RX 6000 / RX 7000 (FSR's broke up around the character on
# fast mouse turns, XeSS's did not), AMD FSR on RX 9000, NVIDIA DLSS through Streamline on RTX 40 / 50, AMD FSR on
# older NVIDIA cards (DLSS frame generation needs an RTX 40 or newer: an RTX 3060 was refused, 2026-12-18), the game's
# own setting elsewhere. Each needs its files in bin (xess, fsr, streamline).
$streamline = Join-Path $bin 'streamline'
$hasStreamline = Test-Path -LiteralPath (Join-Path $streamline 'sl.interposer.dll')
$hasXess = (Test-Path -LiteralPath (Join-Path $bin 'xess\libxess_fg.dll')) -and (Test-Path -LiteralPath (Join-Path $bin 'xess\libxell.dll'))
$dlssFgCard = $maker -eq 'NVIDIA' -and $name -match 'RTX (40|50)\d\d|RTX PRO|Ada Generation|Blackwell'
$autoFg = ''
if ($dlssFgCard -and $hasStreamline) { $autoFg = 'dlss' }
elseif ($maker -eq 'NVIDIA') { $autoFg = 'fsr' }
elseif (($family -eq 'RDNA 2' -or $family -eq 'RDNA 3') -and $hasXess) { $autoFg = 'xess' }
elseif ($family -eq 'RDNA 4') { $autoFg = 'fsr' }
$fgShort = @{ '' = 'the game''s own setting'; xess = 'Intel XeSS'; fsr = 'AMD FSR'; dlss = 'NVIDIA DLSS' }
$fgNames = [ordered]@{
    'auto' = "Auto: $($fgShort[$autoFg]) on this card"
    'xess' = 'Intel XeSS: no break-up around the character on fast mouse turns (any card)'
    'fsr'  = 'AMD FSR: can break up around the character on fast mouse turns on RX 6000 / 7000 (any card)'
    'dlss' = 'NVIDIA DLSS (RTX 40 / 50 cards only, through NVIDIA Streamline)'
}
$opt = [ordered]@{ picture = 'auto'; render = 'auto'; framegen = 'on'; fgmethod = 'auto'; unlock = 'off'; panel = 'off'; windowed = 'off'; uhd = 'off'; hdr = 'off'
    preset = 'console'; sharp = 'console'; aniso = 'off'; hair = 'off' }
if (Test-Path -LiteralPath $optFile) {
    foreach ($line in Get-Content -LiteralPath $optFile) {
        if ($line -match '^\s*([a-z]+)\s*=\s*(\S+)\s*$' -and $opt.Contains($Matches[1])) { $opt[$Matches[1]] = $Matches[2] }
    }
}
if (-not $pictureNames.Contains($opt.picture)) { $opt.picture = 'auto' }
if (-not $renderNames.Contains($opt.render)) { $opt.render = 'auto' }
if (-not $presetNames.Contains($opt.preset)) { $opt.preset = 'console' }
if (-not $sharpNames.Contains($opt.sharp)) { $opt.sharp = 'console' }
if (-not $fgNames.Contains($opt.fgmethod)) { $opt.fgmethod = 'auto' }
$presetBefore = $opt.preset   # the PS5 Pro settings are taken out of settings.ini only when they were put in

if (-not $NoWindow) {
    # The window in the F9 panel's colours: dark cards, accent #24c99d. The everyday choices first; the rest under
    # "More options". Every choice has a plain-words tip (hover it).
    $cBack = [System.Drawing.Color]::FromArgb(18, 20, 23); $cCard = [System.Drawing.Color]::FromArgb(30, 34, 38)
    $cText = [System.Drawing.Color]::FromArgb(232, 234, 237); $cMuted = [System.Drawing.Color]::FromArgb(154, 160, 166)
    $cAccent = [System.Drawing.Color]::FromArgb(36, 201, 157); $cEdge = [System.Drawing.Color]::FromArgb(48, 54, 60)
    $fBody = New-Object System.Drawing.Font('Segoe UI', 10); $fSmall = New-Object System.Drawing.Font('Segoe UI', 9)
    $fHead = New-Object System.Drawing.Font('Segoe UI Semibold', 11); $fTitle = New-Object System.Drawing.Font('Segoe UI Semibold', 18)
    $tips = New-Object System.Windows.Forms.ToolTip
    $tips.AutoPopDelay = 20000; $tips.InitialDelay = 300
    $form = New-Object System.Windows.Forms.Form
    $form.Text = $app
    $form.AutoSize = $true
    $form.AutoSizeMode = 'GrowAndShrink'
    $form.FormBorderStyle = 'FixedSingle'
    $form.MaximizeBox = $false
    $form.StartPosition = 'CenterScreen'
    $form.BackColor = $cBack; $form.ForeColor = $cText; $form.Font = $fBody
    $form.Padding = New-Object System.Windows.Forms.Padding(18)
    $form.TopMost = $true
    # A dark title bar to match (Windows 10 2004 and later; older Windows keeps its own).
    try {
        Add-Type -Namespace Ryuki -Name Dwm -MemberDefinition '[DllImport("dwmapi.dll")] public static extern int DwmSetWindowAttribute(IntPtr h, int a, ref int v, int s);' -ErrorAction Stop
        $form.Add_HandleCreated({ $v = 1; [void][Ryuki.Dwm]::DwmSetWindowAttribute($form.Handle, 20, [ref]$v, 4) })
    } catch { }
    $flow = New-Object System.Windows.Forms.FlowLayoutPanel
    $flow.FlowDirection = 'TopDown'; $flow.AutoSize = $true; $flow.AutoSizeMode = 'GrowAndShrink'; $flow.WrapContents = $false
    $form.Controls.Add($flow)
    function New-Label($text, $font = $fBody, $color = $cText, [int]$left = 0) {
        $l = New-Object System.Windows.Forms.Label
        $l.Text = $text; $l.AutoSize = $true; $l.Font = $font; $l.ForeColor = $color
        $l.MaximumSize = New-Object System.Drawing.Size(600, 0)
        $l.Margin = New-Object System.Windows.Forms.Padding($left, 2, 3, 2)
        $l
    }
    # Header: the name in the accent colour, and what this PC is.
    $flow.Controls.Add((New-Label $app $fTitle $cAccent))
    $flow.Controls.Add((New-Label "$name  |  $gb GB video memory  |  screen ${sw} x ${sh}  |  $threads CPU threads" $fSmall $cMuted))
    $note = New-Label "Already set up for this PC: just press Play. Hover any choice to see what it does." $fBody $cText
    $note.Margin = New-Object System.Windows.Forms.Padding(0, 8, 3, 4)
    $flow.Controls.Add($note)
    function New-Group($title, $hint) {
        $card = New-Object System.Windows.Forms.Panel
        $card.BackColor = $cCard; $card.AutoSize = $true; $card.AutoSizeMode = 'GrowAndShrink'
        $card.Padding = New-Object System.Windows.Forms.Padding(14, 10, 14, 12)
        $card.Margin = New-Object System.Windows.Forms.Padding(0, 10, 0, 0)
        $card.MinimumSize = New-Object System.Drawing.Size(620, 0)
        $inner = New-Object System.Windows.Forms.FlowLayoutPanel
        $inner.FlowDirection = 'TopDown'; $inner.AutoSize = $true; $inner.AutoSizeMode = 'GrowAndShrink'; $inner.WrapContents = $false
        $inner.Controls.Add((New-Label $title $fHead $cAccent))
        if ($hint) { $inner.Controls.Add((New-Label $hint $fSmall $cMuted)) }
        $card.Controls.Add($inner)
        $flow.Controls.Add($card)
        $inner
    }
    function Set-Dark($c) { $c.ForeColor = $cText; $c.BackColor = $cCard; $c.FlatStyle = 'Flat' }
    function New-Combo($names, $value, $parent, $tip) {
        $c = New-Object System.Windows.Forms.ComboBox
        $c.DropDownStyle = 'DropDownList'; $c.Width = 588; $c.FlatStyle = 'Flat'
        $c.BackColor = $cEdge; $c.ForeColor = $cText
        # Drawn here: Windows paints a drop-down list white whatever its colour is set to.
        $c.DrawMode = 'OwnerDrawFixed'; $c.ItemHeight = 24
        $c.Add_DrawItem({
            param($s, $e)
            if ($e.Index -lt 0) { return }
            $st = [int]$e.State
            $hot = ($st -band 1) -and -not ($st -band 4096)   # selected in the open list, not the closed box
            $bg = if ($hot) { $cAccent } else { $cEdge }
            $fg = if ($hot) { [System.Drawing.Color]::FromArgb(10, 20, 16) } elseif ($s.Enabled) { $cText } else { $cMuted }
            $b = New-Object System.Drawing.SolidBrush($bg); $e.Graphics.FillRectangle($b, $e.Bounds); $b.Dispose()
            $r = New-Object System.Drawing.Rectangle(($e.Bounds.X + 6), $e.Bounds.Y, ($e.Bounds.Width - 6), $e.Bounds.Height)
            [System.Windows.Forms.TextRenderer]::DrawText($e.Graphics, [string]$s.Items[$e.Index], $fBody, $r, $fg, [System.Windows.Forms.TextFormatFlags]'Left, VerticalCenter, EndEllipsis')
        })
        $c.Margin = New-Object System.Windows.Forms.Padding(3, 4, 3, 6)
        foreach ($k in $names.Keys) { [void]$c.Items.Add($names[$k]) }
        $c.SelectedIndex = [array]::IndexOf(@($names.Keys), $value)
        if ($tip) { $tips.SetToolTip($c, $tip) }
        $parent.Controls.Add($c); $c
    }
    function New-Check($text, $on, $parent, $tip) {
        $c = New-Object System.Windows.Forms.CheckBox
        $c.Text = $text; $c.AutoSize = $true; $c.Checked = ($on -eq 'on'); Set-Dark $c
        $c.FlatAppearance.CheckedBackColor = $cAccent; $c.FlatAppearance.BorderColor = $cMuted
        $c.Margin = New-Object System.Windows.Forms.Padding(3, 4, 3, 2)
        if ($tip) { $tips.SetToolTip($c, $tip) }
        $parent.Controls.Add($c); $c
    }

    # 1. Picture: what the game draws. Auto follows the card's video memory.
    $picBox = New-Group 'Picture' "Auto picks for this PC: $($pictureNames[$autoPicture])"
    $radios = @{}
    foreach ($k in $pictureNames.Keys) {
        $r = New-Object System.Windows.Forms.RadioButton
        $r.Text = $pictureNames[$k]; $r.AutoSize = $true; $r.Tag = $k; Set-Dark $r
        $r.FlatAppearance.CheckedBackColor = $cAccent
        $r.Checked = ($k -eq $opt.picture)
        $tips.SetToolTip($r, 'How much detail the game draws. Auto picks what your video memory can hold; lower it if the game stutters or textures go missing.')
        $picBox.Controls.Add($r); $radios[$k] = $r
    }
    # 2. Speed: render size and frame generation.
    $speed = New-Group 'Speed' "Auto picks: render size $($renderNames[$autoRender]), frame generation $($fgShort[$autoFg])"
    $speed.Controls.Add((New-Label 'Render size (smaller = faster, FSR sharpens it back up)' $fBody $cText))
    $combo = New-Combo $renderNames $opt.render $speed 'The game is drawn at this size and FSR scales it to your screen. Smaller is faster but softer. Native: 100% is the sharpest.'
    $cFg = New-Check 'Frame generation: about twice as many pictures on screen' $opt.framegen $speed 'Adds an in-between picture after each real one. Feels smoother on a high refresh screen; adds a little input delay.'
    $cFgm = New-Combo $fgNames $opt.fgmethod $speed 'Which maker''s frame generation to use. Auto picks the one that looked cleanest on your kind of card.'
    $cFgm.Margin = New-Object System.Windows.Forms.Padding(22, 2, 3, 6); $cFgm.Width = 566
    $cFgm.Enabled = $cFg.Checked
    $cFg.Add_CheckedChanged({ $cFgm.Enabled = $cFg.Checked })
    $cPanel = New-Check 'Show the fps panel (F9 shows and hides it in game)' $opt.panel $speed 'A small panel with frames per second, CPU and GPU use. F9 turns it on and off while you play.'

    # 3. More options, folded away until asked for.
    $toggle = New-Object System.Windows.Forms.Button
    $toggle.Text = 'More options  ▾'; $toggle.AutoSize = $true; Set-Dark $toggle
    $toggle.BackColor = $cBack; $toggle.ForeColor = $cAccent; $toggle.FlatAppearance.BorderSize = 0
    $toggle.Margin = New-Object System.Windows.Forms.Padding(0, 8, 0, 0)
    $flow.Controls.Add($toggle)
    $more = New-Group 'More options' 'For when you know what you want. The defaults are fine for most people.'
    $moreCard = $more.Parent
    $cWin = New-Check 'Play in a window instead of full screen' $opt.windowed $more 'Useful for recording or a second screen.'
    $cUhd = New-Check '4K output (3840 x 2160; about a quarter fewer frames than 1440p)' $opt.uhd $more 'For 4K screens. Heavier on the graphics card.'
    $cHdr = New-Check 'HDR (turn on "Use HDR" in Windows display settings first)' $opt.hdr $more 'Brighter highlights on an HDR screen. Windows HDR must be on.'
    $cUnlock = New-Check 'Unlock fps above 60 (experimental: the game runs faster than on a console)' $opt.unlock $more 'The game was made for 60. Above that some things may run too fast.'
    $more.Controls.Add((New-Label 'Game settings' $fBody $cText 3))
    $cPreset = New-Combo $presetNames $opt.preset $more 'The game''s own quality settings. PS5 Pro raises 14 of them (reflections, lighting, shadows): about 2 fps less, made for 16 GB cards.'
    $more.Controls.Add((New-Label 'Texture sharpness' $fBody $cText 3))
    $cSharp = New-Combo $sharpNames $opt.sharp $more 'Console: textures as sharp as on the console (recommended). Softer and Off blur them a little.'
    $cAniso = New-Check '16x texture filtering (no visible change in our test)' $opt.aniso $more 'Sharper ground at a distance. We saw no difference; it does no harm.'
    $cHair = New-Check 'Hair in the sun''s shadows (backlit hair no longer glows; game 1.0.2.1)' $opt.hair $more 'Fixes glowing hair against the sun. Only for game version 1.0.2.1.'
    $moreCard.Visible = $false
    $toggle.Add_Click({
        $moreCard.Visible = -not $moreCard.Visible
        $toggle.Text = if ($moreCard.Visible) { 'Fewer options  ▴' } else { 'More options  ▾' }
    })

    # 4. Play.
    $buttons = New-Object System.Windows.Forms.FlowLayoutPanel
    $buttons.AutoSize = $true; $buttons.Margin = New-Object System.Windows.Forms.Padding(0, 14, 0, 0)
    $play = New-Object System.Windows.Forms.Button
    $play.Text = 'Play'; $play.Width = 200; $play.Height = 44; $play.DialogResult = 'OK'; $play.Margin = New-Object System.Windows.Forms.Padding(0)
    $play.FlatStyle = 'Flat'; $play.FlatAppearance.BorderSize = 0; $play.BackColor = $cAccent
    $play.ForeColor = [System.Drawing.Color]::FromArgb(10, 20, 16); $play.Font = New-Object System.Drawing.Font('Segoe UI Semibold', 13)
    $cancel = New-Object System.Windows.Forms.Button
    $cancel.Text = 'Cancel'; $cancel.Width = 110; $cancel.Height = 44; $cancel.DialogResult = 'Cancel'
    Set-Dark $cancel; $cancel.BackColor = $cBack; $cancel.FlatAppearance.BorderColor = $cEdge
    $cancel.Margin = New-Object System.Windows.Forms.Padding(10, 0, 0, 0)
    $buttons.Controls.Add($play); $buttons.Controls.Add($cancel)
    $flow.Controls.Add($buttons)
    $flow.Controls.Add((New-Label 'Your choices are remembered for next time. Saves are in Larp\data.' $fSmall $cMuted))
    $form.AcceptButton = $play
    $form.CancelButton = $cancel
    if ($env:RYUKI_SHOW_MORE) { $moreCard.Visible = $true }
    if ($Snapshot) {
        $form.Add_Shown({
            $form.Refresh()
            $bmp = New-Object System.Drawing.Bitmap($form.Width, $form.Height)
            $form.DrawToBitmap($bmp, (New-Object System.Drawing.Rectangle(0, 0, $form.Width, $form.Height)))
            $bmp.Save($Snapshot, [System.Drawing.Imaging.ImageFormat]::Png)
            $form.DialogResult = 'Cancel'
        })
    }
    $answer = $form.ShowDialog()
    if ($Snapshot) { exit 0 }
    if ($answer -ne 'OK') { exit 0 }
    foreach ($k in $radios.Keys) { if ($radios[$k].Checked) { $opt.picture = $k } }
    $opt.render = @($renderNames.Keys)[$combo.SelectedIndex]
    $opt.framegen = if ($cFg.Checked) { 'on' } else { 'off' }
    $opt.fgmethod = @($fgNames.Keys)[$cFgm.SelectedIndex]
    $opt.unlock = if ($cUnlock.Checked) { 'on' } else { 'off' }
    $opt.panel = if ($cPanel.Checked) { 'on' } else { 'off' }
    $opt.windowed = if ($cWin.Checked) { 'on' } else { 'off' }
    $opt.uhd = if ($cUhd.Checked) { 'on' } else { 'off' }
    $opt.hdr = if ($cHdr.Checked) { 'on' } else { 'off' }
    $opt.preset = @($presetNames.Keys)[$cPreset.SelectedIndex]
    $opt.sharp = @($sharpNames.Keys)[$cSharp.SelectedIndex]
    $opt.aniso = if ($cAniso.Checked) { 'on' } else { 'off' }
    $opt.hair = if ($cHair.Checked) { 'on' } else { 'off' }
    ($opt.Keys | ForEach-Object { "$_=$($opt[$_])" }) | Set-Content -LiteralPath $optFile -Encoding ascii
}

# 7. What the choices mean.
$picture = $opt.picture
if ($picture -eq 'auto') { $picture = $autoPicture }
if ($picture -like 'x*' -and $gb -lt 13) {
    $a = Show-Box "Series X needs about 13.5 GB of video memory at 1440p; your card has $gb GB. It may stutter or crash.`n`nStart anyway?" 'YesNo' 'Warning'
    if ($a -ne 'Yes') { exit 0 }
}
if ($opt.preset -eq 'pro' -and $gb -lt 15) {
    $a = Show-Box "The PS5 Pro game settings are made for 16 GB of video memory or more; your card has $gb GB. They are heavier than Series X: it may stutter or crash.`n`nStart anyway?" 'YesNo' 'Warning'
    if ($a -ne 'Yes') { exit 0 }
}
function Get-Output([int]$want) {
    if ($want -ge 1440 -and $sw -ge 2560 -and $sh -ge 1440) { return '2560x1440' }
    if ($sw -ge 1920 -and $sh -ge 1080) { return '1920x1080' }
    return '1280x720'
}
$console = 'series-s'; $textures = ''
switch ($picture) {
    'x1440' { $console = 'series-x'; $output = Get-Output 1440 }
    'x1080' { $console = 'series-x'; $output = Get-Output 1080 }
    's1440' { $output = Get-Output 1440 }
    's1080' { $output = Get-Output 1080 }
    'low8'  { $output = Get-Output 1080; $textures = '1 level down' }
}
if ($opt.uhd -eq 'on') {
    $output = '3840x2160'
    if ($gb -lt 12) {
        $a = Show-Box "4K output needs more video memory than your card's $gb GB has to spare. It may stutter or crash.`n`nStart anyway?" 'YesNo' 'Warning'
        if ($a -ne 'Yes') { exit 0 }
    }
}
$resFile = Join-Path $here 'resolution.txt'   # a WxH in it overrides the output size
if (Test-Path -LiteralPath $resFile) { $r = (Get-Content -LiteralPath $resFile -Raw).Trim(); if ($r -match '^\d+x\d+$') { $output = $r } }
$render = $opt.render
if ($render -eq 'auto') {
    $render = $autoRender
    if ($picture -eq 'low8') { $render = 'performance' }
    # A mid card on a 1080p output: 67% (1286x724), fewer pixels than its 58% at 1440p (1488x832).
    elseif ($tier -eq 'mid' -and $output -eq '1920x1080') { $render = 'quality' }
}
$scale = @{ native = '1.0'; quality = '0.67'; balanced = '0.58'; performance = '0.5' }[$render]

# 8. The game: asked once with a file picker, remembered in game-path.txt.
function Find-Game($path) {
    if (-not $path) { return $null }
    $path = ($path -replace '[\r\n"]', '').Trim()
    if (Test-Path -LiteralPath $path -PathType Leaf) { return $path }
    if (Test-Path -LiteralPath $path -PathType Container) {
        $found = Get-ChildItem -LiteralPath $path -Filter 'game_scarlett_master.exe' -Recurse -Depth 3 -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($found) { return $found.FullName }
    }
    return $null
}
$pathFile = Join-Path $here 'game-path.txt'
$title = $null
if (Test-Path -LiteralPath $pathFile) { $title = Find-Game (Get-Content -LiteralPath $pathFile -Raw) }
if (-not $title -and $DryRun) { $title = '(the game)' }
if (-not $title) {
    Show-Box "Next, pick your game: the file game_scarlett_master.exe in your game folder." | Out-Null
    $pick = New-Object System.Windows.Forms.OpenFileDialog
    $pick.Title = 'Pick game_scarlett_master.exe'
    $pick.Filter = 'The game (game_scarlett_master.exe)|game_scarlett_master.exe|All programs (*.exe)|*.exe'
    if ($pick.ShowDialog() -ne 'OK') { exit 1 }
    $title = $pick.FileName
    Set-Content -LiteralPath $pathFile -Value $title -Encoding utf8
}

# 9. Settings. The tuned ones are the same as on the tested RX 7900 XT; the card-specific ones follow the card.
Get-ChildItem env:LARP_* | ForEach-Object { Remove-Item "env:$($_.Name)" }
$env:LARP_CACHE_DIR = $cache
$env:LARP_DATA_DIR = $data
$env:LARP_FSR_PATH = Join-Path $bin 'fsr'
$env:LARP_SHADER_REPLACE = Join-Path $bin 'shader-replace'
$env:LARP_RESOLUTION = $output
$env:LARP_UPSCALER_SCALE = $scale
if ($textures) { $env:LARP_TEXTURE_DETAIL = $textures }
$env:LARP_DISPLAY_MODE = if ($opt.windowed -eq 'on') { 'windowed' } else { 'borderless' }
$env:LARP_FRAME_RATE = if ($opt.unlock -eq 'on') { '240' } else { '60' }
# Frame generation by the chosen method (Auto: by card, see $autoFg). NVIDIA DLSS goes through NVIDIA Streamline
# (bin\streamline): the layer's own DLSS frame generation was refused by the driver on an RTX 5090 (2026-12-16,
# InvalidParameter). Streamline owns the swap chain and paces the frames itself, so frame generation's own queues stay
# off; with the others they run beside the next frame (LARP_FG_ASYNC).
$fgUsed = 'off'
if ($opt.framegen -eq 'on') {
    $fgm = if ($opt.fgmethod -eq 'auto') { $autoFg } else { $opt.fgmethod }
    if ($fgm -eq 'dlss' -and (-not $dlssFgCard -or -not $hasStreamline)) {
        $why = if ($maker -ne 'NVIDIA') { 'works on NVIDIA cards only' } elseif (-not $dlssFgCard) { 'needs an RTX 40 or RTX 50 card' } else { 'needs the files in bin\streamline, which are missing' }
        Show-Box "NVIDIA DLSS frame generation $why. Using $($fgShort[$autoFg]) instead (Auto)." 'OK' 'Warning' | Out-Null
        $fgm = $autoFg
    }
    if ($fgm -eq 'xess' -and -not $hasXess) {
        Show-Box "Intel XeSS frame generation needs libxess_fg.dll and libxell.dll in bin\xess, which are missing. Using $($fgShort[$(if ($autoFg -eq 'xess') { '' } else { $autoFg })]) instead." 'OK' 'Warning' | Out-Null
        $fgm = if ($autoFg -eq 'xess') { '' } else { $autoFg }
    }
    $env:LARP_FRAME_GENERATION = '2x'
    if ($fgm -eq 'dlss') {
        $env:LARP_FG_BACKEND = 'streamline'
        $env:LARP_STREAMLINE_DIR = $streamline
    } else {
        $env:LARP_FG_ASYNC = '1'
        if ($fgm) { $env:LARP_FRAME_GENERATOR = $fgm }
    }
    $fgUsed = $fgShort[$fgm]
} else { $env:LARP_FRAME_GENERATION = 'off' }
if ($opt.panel -eq 'on') { $env:LARP_PERF_OVERLAY = '1' }
$env:LARP_BUILD_NAME = $app   # the F9 panel's footer names the build
if ($opt.hdr -eq 'on') { $env:LARP_HDR = '1' }   # HDR10 when Windows HDR is on; SDR otherwise
$env:LARP_PROMPTS = 'xbox'
$env:LARP_EVEN_PACING = '1'
$env:LARP_DEFER_LISTS = '1'
$env:LARP_OBJ_DIRTY = '1'
$env:LARP_SHADER_OPT = '11391'
$env:LARP_LOOP_FOLD = 'lights,60aa3af524b8e3d4,39f0e9aeb156a61c,8cb27ccf2d50c606,02384a60fda6f2d0,4cde906781d9b043,c5d4ff74b695d1f2,d4f7cbbbf181e452,6697dff15287e544,5cf00dc39042edaf,0a5ecfee6b79e13b,17af15c4015cb4b6,55679a0547649d0b,71883e40620a567a,48e74d16cbfa45e3,e719b4c6e4da60b5,5ad3a82b1c3cc63a,15c34c906ac8b908,1cd9bc634417a981,1702071f810bed34,a9a0b814cd938ec0,321d411b20a35ef9,910b4be059bfb28f,adc5c689b0552cc2'
$env:LARP_PRELOAD_THREADS = if ($threads -ge 12) { 'max' } else { 'medium' }
$env:LARP_HEAP_DIRECT = '1'
$env:LARP_HEAP_ONE_AT_A_TIME = '1'
$env:LARP_APU_THREAD = '1'
$env:LARP_COPY_ON_GRAPHICS = '1'
$env:LARP_OPT_SKIP_UNTOUCHED_LISTS = '0'
$env:LARP_TABLE_LOCKS = 'global'
if ($maker -eq 'AMD') {
    # Wave-size tuning: AMD only (NVIDIA and Intel run 32-lane waves only).
    $env:LARP_MESH_WAVE32 = '1'
    $env:LARP_WAVE64_STUCK = '1'
    $env:LARP_WAVE64_HASHES = '0a5ecfee6b79e13b'
}
if ($maker -eq 'NVIDIA') {
    # NVIDIA: shaders keep 32-bit maths for 16-bit values (no native 16-bit ops). With them, the driver's compiler
    # crashed on 40 compute shaders on an RTX 3060 (driver 610.47) and refused them: dark streaks on characters
    # (2026-12-17). Leila (larpcity 26f9a8e2) never uses native 16-bit ops and builds them on that PC. The shader
    # cache keeps a copy per setting, so NVIDIA cards build their shaders once more.
    $env:LARP_NATIVE_F16 = '0'
}
if ($family -eq 'RDNA 3' -or $family -eq 'RDNA 2') {
    # RX 7000 and RX 6000 GPU-hang workaround (see RDNA3-larp-crash-leave-out-guide.md; RX 6800 XT hung at the first world load 2026-12-16 with three of these in flight). Not needed on other cards.
    $env:LARP_LEAVE_OUT = '38d7a05a71b688dd,ba8d52f4ea1a1bac,04b9be3756e8f41c,38ad582f523fd7cf,b09233175cb86373,4e12d1e7c112dfc2'
}
# Mip drop hold (V1.3): a texture's finer levels are kept 2 s after the game raised them, so the streaming stops
# flipping them back and forth. On an RX 7900 XT the bench's 1% lows rose ~7 fps (34.5 -> 38-41 in the house),
# same average, same picture. It keeps finer levels a little longer, so only cards with 12 GB or more get it.
if ($gb -ge 12) { $env:LARP_DROP_HOLD_MS = '2000' }
# Crash data costs about 4 fps; on only when asked for it (a file named crash-data.txt turns it on).
if (Test-Path -LiteralPath (Join-Path $here 'crash-data.txt')) { $env:LARP_D3D12_DRED = '1' }
# Picture extras. Texture sharpness: the game sets a second texture level bias for its upscaler (-1 at full render
# size), which larp left out before 17 Dec; Console adds it as the console does, Softer eases it as larp-more-better.
switch ($opt.sharp) { 'console' { $env:LARP_TEXTURE_BIAS = 'raw' } 'soft' { $env:LARP_TEXTURE_BIAS = 'auto' } }
if ($opt.aniso -eq 'on') { $env:LARP_ANISO_16 = '1' }
if ($opt.hair -eq 'on') { $env:LARP_HAIR_TILE_SHADOWS = '1' }

# Starting game options (only if there are none yet; F10 in game changes them).
$ini = Join-Path $data '7952987A\settings.ini'
if (-not (Test-Path -LiteralPath $ini)) {
    New-Item -ItemType Directory -Force (Split-Path -Parent $ini) | Out-Null
    @('[picture]', 'antilag2 = off', 'first_person = off', '[untested]', 'desired_fps = 60', 'rt_dynamic_shadows = on') | Set-Content -LiteralPath $ini -Encoding ascii
}
# Game settings: PS5 Pro writes its values into settings.ini; going back to Console sets them to default again.
function Set-GameSettings($values) {
    $lines = [System.Collections.Generic.List[string]]@(Get-Content -LiteralPath $ini)
    foreach ($k in $values.Keys) {
        $line = "$k = $($values[$k])"
        $at = -1
        for ($i = 0; $i -lt $lines.Count; $i++) { if ($lines[$i] -match "^\s*$k\s*=") { $at = $i; break } }
        if ($at -ge 0) { $lines[$at] = $line; continue }
        $section = -1
        for ($i = 0; $i -lt $lines.Count; $i++) { if ($lines[$i].Trim() -eq '[untested]') { $section = $i; break } }
        if ($section -lt 0) { $lines.Add('[untested]'); $section = $lines.Count - 1 }
        $lines.Insert($section + 1, $line)
    }
    if ($DryRun) { Write-Host "[settings.ini] $(@($values.Keys | ForEach-Object { "$_ = $($values[$_])" }) -join ', ')"; return }
    [System.IO.File]::WriteAllLines($ini, $lines)
}
if ($opt.preset -eq 'pro') { Set-GameSettings $proSettings }
elseif ($presetBefore -eq 'pro') {
    $back = [ordered]@{}; foreach ($k in $proSettings.Keys) { $back[$k] = 'default' }
    Set-GameSettings $back
}

# Pipelines kept loaded from the first session on. After the menu's build the game keeps in memory only the graphics
# pipelines that draws used in earlier sessions (cache\pipelines\drawn-pipelines.txt, their fade-in variants in
# quad-pipelines.txt) and reloads every other one from disk at its first draw, holding the game meanwhile. A new PC's
# lists start empty: an RTX 3060 reloaded 234 in a 23-minute session (17 Dec), the game held 116 s in all, up to 2 s
# each, against 12 reloads on a PC whose lists had filled. pipeline-seed holds the lists of our own play (keys of the
# game's pipeline descriptions, the same on every PC with this game; no game files). The keys this PC's lists lack are
# added at each start, nothing is taken out. It costs memory (an estimated 0.8 GB); the game stops keeping them when
# Windows runs low.
$firstStart = -not (Get-ChildItem -LiteralPath $cache -Recurse -File -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -ne 'drawn-pipelines.txt' -and $_.Name -ne 'quad-pipelines.txt' } | Select-Object -First 1)
function Add-PipelineSeed {
    $pipes = Join-Path $cache 'pipelines'
    foreach ($file in 'drawn-pipelines.txt', 'quad-pipelines.txt') {
        $seed = Join-Path (Join-Path $here 'pipeline-seed') $file
        if (-not (Test-Path -LiteralPath $seed)) { continue }
        $list = Join-Path $pipes $file
        $have = New-Object 'System.Collections.Generic.HashSet[string]'
        if (Test-Path -LiteralPath $list) { foreach ($l in [System.IO.File]::ReadAllLines($list)) { [void]$have.Add($l.Trim()) } }
        $before = $have.Count
        $add = New-Object 'System.Collections.Generic.List[string]'
        foreach ($l in [System.IO.File]::ReadAllLines($seed)) { $k = $l.Trim(); if ($k -match '^[0-9a-f]{32}$' -and $have.Add($k)) { $add.Add($k) } }
        if ($DryRun) { Write-Host "[pipelines] ${file}: $($add.Count) keys from pipeline-seed to add, $before there"; continue }
        if ($add.Count -eq 0) { continue }
        New-Item -ItemType Directory -Force $pipes | Out-Null
        $text = ($add -join "`n") + "`n"
        if ((Test-Path -LiteralPath $list) -and (Get-Item -LiteralPath $list).Length -gt 0) {
            # A list cut short by a crash may end inside a key: start ours on a line of its own.
            $fs = [System.IO.File]::OpenRead($list)
            try { [void]$fs.Seek(-1, [System.IO.SeekOrigin]::End); $last = $fs.ReadByte() } finally { $fs.Close() }
            if ($last -ne 10) { $text = "`n" + $text }
        }
        [System.IO.File]::AppendAllText($list, $text, (New-Object System.Text.UTF8Encoding($false)))
    }
}
try { Add-PipelineSeed } catch { Write-Host "pipeline-seed not added: $($_.Exception.Message)" }  # the game fills its lists by itself, as before

$summary = "card $name ($gb GB), picture $picture ($console, output $output, render $render $scale$(if ($textures) { ", textures $textures" })), frame generation $fgUsed, fps $(if ($opt.unlock -eq 'on') { 'unlocked' } else { '60' }), hdr $($opt.hdr), game settings $($opt.preset), texture sharpness $($opt.sharp), 16x $($opt.aniso), hair shadows $($opt.hair)"
$argsList = @('run', "`"$title`"", '--execute', '--console', $console, '--', '-skipToIIS')
if ($DryRun) {
    Write-Host "would start: $summary"
    Get-ChildItem env:LARP_* | Sort-Object Name | ForEach-Object { Write-Host ("  {0} = {1}" -f $_.Name, $_.Value) }
    Write-Host "  larp.exe $($argsList -join ' ')"
    exit 0
}

# 10. First start: say it takes a while.
if ($firstStart) {
    Show-Box "First start: the game's shaders are built now. This takes about 15-25 minutes and the game is very slow or looks stuck meanwhile.`n`nDon't close it. Later starts are quick." | Out-Null
}

# 11. Play.
$log = Join-Path $logs 'play.log'
if (Test-Path -LiteralPath $log) {
    Move-Item -LiteralPath $log -Destination (Join-Path $logs ('play-' + (Get-Item -LiteralPath $log).LastWriteTime.ToString('yyyy-MM-dd_HHmm') + '.log')) -Force
}
Set-Location $here
Write-Host "Ryuki V1.3 is running. Keep this window open; it closes by itself."
Write-Host $summary
Write-Host "Game: $title"
$p = Start-Process -FilePath $exe -ArgumentList $argsList -NoNewWindow -PassThru `
    -RedirectStandardOutput $log -RedirectStandardError "$log.err"
$null = $p.Handle
$p.WaitForExit()
Add-Content -LiteralPath $log -Value "launcher: $summary"
Get-Content "$log.err" | Add-Content $log
Remove-Item -LiteralPath "$log.err"
$code = $p.ExitCode
if ($code -eq 0) { exit 0 }

# 12. Something went wrong: zip the logs to the Desktop and say what happened.
$stamp = Get-Date -Format 'yyyy-MM-dd_HHmm'
$zip = Join-Path ([Environment]::GetFolderPath('Desktop')) "Ryuki-logs-$stamp.zip"
$files = @($log) + @(Get-ChildItem -LiteralPath $data -Filter 'crashes.log' -Recurse -ErrorAction SilentlyContinue | ForEach-Object FullName)
try { Compress-Archive -LiteralPath $files -DestinationPath $zip -Force } catch { $zip = $log }
$why = (Get-Content -LiteralPath $log -Tail 40 | Where-Object { $_ -match '^(Error|Caused by|\s{4}\S)' }) -join "`n"
if ($code -eq -2005270523) {
    $text = "The graphics card got stuck and Windows reset it."
    if ($family -eq 'RDNA 3' -or $family -eq 'RDNA 2') { $text += ' (a known RX 7000 / RX 6000 problem)' }
} elseif ($why -match 'Access is denied|cannot find|not found') {
    Remove-Item -LiteralPath $pathFile -ErrorAction SilentlyContinue
    $text = "larp couldn't open the game.`n$why`n`nStart PLAY.cmd again and pick the file game_scarlett_master.exe."
} else {
    $text = "The game stopped with code $code.`n$why"
}
Show-Box "$text`n`nPlease send this file to us:`n$zip" 'OK' 'Warning' | Out-Null
exit 1
