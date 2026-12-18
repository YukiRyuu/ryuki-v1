# Ryuki V1.3.2 launcher (larp-based). Start it with "PLAY.cmd".
# It checks your PC, shows a small options window (your choices are remembered in options.txt),
# asks for the game once, and makes a log zip on your Desktop if something goes wrong.
#
# Testing only: -DryRun shows what it would start without starting it; -NoWindow skips the options window;
# LARP_CARD_TEST='<name>|<GB>|<PCI\VEN_xxxx>|<WxH>|<threads>' pretends to be another PC.
param([switch]$DryRun, [switch]$NoWindow, [string]$Snapshot = '')
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
[System.Windows.Forms.Application]::EnableVisualStyles()
$app = 'Ryuki V1.3.2'
function Show-Box($text, $buttons = 'OK', $icon = 'Information') {
    # -DryRun: the text goes to the console and a question is answered Yes, so a test opens no window.
    if ($DryRun) {
        Write-Host "[box] $($text -replace "`n+", ' ')"
        if ($buttons -like 'Yes*') { return $(if ($env:RYUKI_TEST_ANSWER) { $env:RYUKI_TEST_ANSWER } else { 'Yes' }) }
        return 'OK'
    }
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

# 4b. Files that aren't ours. Windows loads a dxgi.dll, d3d12.dll, version.dll and the like from beside larp.exe into
#     the game, and larp loads every .dll and .asi in Larp\mods, bin\mods and %LOCALAPPDATA%\larp\mods. bin ships
#     larp.exe and the folders below, nothing else. OptiScaler as bin\dxgi.dll (18 Dec, an RX 6700 XT) loaded its own
#     FidelityFX files in place of ours, overrode FSR 4's check of what the card supports and hooked the device: the
#     card stopped responding 51 s into the world. (AMD's own runtime in bin\fsr runs FSR 4.1 upscaling on RX 6000
#     by itself: a tester's RX 6700 XT ran 4.1.2 on 18 Dec, no override.) Asked once for each set of files (mods-choice.txt): move them aside to
#     Larp\mods-off (recommended) or keep them (OptiScaler then runs with crash data on; see 9).
$ours = 'larp.exe', 'D3D12', 'dlss', 'fsr', 'shader-replace', 'streamline', 'xess'
# Only what loads or belongs to a loader: .dll and .asi files, OptiScaler's and ReShade's files and folders, and a
# bin\mods folder with .dll or .asi in it. Notes, logs, desktop.ini and the like are left alone.
$foreign = @(Get-ChildItem -LiteralPath $bin -Force -ErrorAction SilentlyContinue | Where-Object { $ours -notcontains $_.Name } | Where-Object {
    $_.Name -match 'optiscaler|reshade' -or (-not $_.PSIsContainer -and $_.Extension -in '.dll', '.asi') -or
    ($_.PSIsContainer -and $_.Name -eq 'mods' -and (Get-ChildItem -LiteralPath $_.FullName -File -ErrorAction SilentlyContinue | Where-Object { $_.Extension -in '.dll', '.asi' })) })
$modFiles = @((Join-Path $here 'mods'), (Join-Path $env:LOCALAPPDATA 'larp\mods') | Where-Object { Test-Path -LiteralPath $_ } |
    ForEach-Object { Get-ChildItem -LiteralPath $_ -File -ErrorAction SilentlyContinue } | Where-Object { $_.Extension -in '.dll', '.asi' })
function Get-ModName($item) {
    $n = $item.Name
    if ($n -match 'optiscaler') { return 'OptiScaler' }
    if ($n -match 'reshade') { return 'ReShade' }
    if (-not $item.PSIsContainer -and $item.Extension -in '.dll', '.asi') {
        $v = [System.Diagnostics.FileVersionInfo]::GetVersionInfo($item.FullName)
        $t = "$($v.ProductName) $($v.FileDescription) $($v.InternalName) $($v.OriginalFilename)"
        if ($t -match 'OptiScaler') { return 'OptiScaler' }
        if ($t -match 'ReShade') { return 'ReShade' }
        if ($t -match 'MFG|Unlocker') { return 'MFG Unlocker' }
        if ($t -match 'Special ?K') { return 'Special K' }
        if (Test-Path -LiteralPath (Join-Path $item.DirectoryName 'OptiScaler.ini')) { return 'OptiScaler' }
    }
    return 'unknown'
}
$modsKept = ''; $optiKept = $false; $optiFg = $false; $noMods = $false
if ($foreign.Count + $modFiles.Count -gt 0) {
    $found = @($foreign | ForEach-Object { [pscustomobject]@{ Item = $_; Kind = (Get-ModName $_); Where = "bin\$($_.Name)" } }) +
             @($modFiles | ForEach-Object { [pscustomobject]@{ Item = $_; Kind = (Get-ModName $_); Where = $_.FullName.Replace($here, 'Larp') } })
    $list = ($found | Group-Object Kind | ForEach-Object {
        $what = if ($_.Name -eq 'unknown') { 'files Ryuki does not ship' } else { $_.Name }
        "  $what ($(($_.Group | ForEach-Object Where) -join ', '))" }) -join "`n"
    $sig = (@($found | ForEach-Object Where) | Sort-Object) -join '|'
    $isOpti = [bool]($found | Where-Object Kind -eq 'OptiScaler')
    $choiceFile = Join-Path $here 'mods-choice.txt'
    $before = if (Test-Path -LiteralPath $choiceFile) { @(Get-Content -LiteralPath $choiceFile) } else { @() }
    $answer = if ($before.Count -ge 2 -and $before[1] -eq $sig) { if ($before[0] -eq 'keep') { 'No' } else { 'Yes' } } else { '' }
    if (-not $answer) {
        $keepText = 'No: start with them. You will not be asked again for these files.'
        if ($isOpti) {
            $keepText = "No: start with them (OptiScaler mode): crash data is on, about 4 fps slower, so a hang names its cause; Ryuki's own frame generation is left off if OptiScaler makes frames."
            $keepText += " OptiScaler swaps Ryuki's FSR for its own copy and overrides AMD's checks of what your card supports."
            $keepText += ' You will not be asked again for these files.'
        }
        $answer = "$(Show-Box "These files are not part of Ryuki and are loaded into the game:`n$list`n`nThey replace or hook parts of Ryuki. OptiScaler made a graphics card stop responding (an RX 6700 XT, 18 December).`n`nYes: move them aside to Larp\mods-off (recommended; you can move them back).`n$keepText`nCancel: quit." 'YesNoCancel' 'Warning')"
    }
    if ($answer -eq 'Cancel') { exit 1 }
    if ($answer -eq 'Yes') {
        # Out of bin and Larp\mods; %LOCALAPPDATA%\larp\mods is shared with other larp builds: left there, not loaded.
        $off = Join-Path $here ('mods-off\' + (Get-Date -Format 'yyyy-MM-dd_HHmm'))
        $left = @()
        foreach ($f in $found) {
            if ($f.Where -like 'bin\*' -or $f.Item.FullName.StartsWith((Join-Path $here 'mods'))) {
                $to = Join-Path $off (Split-Path -Parent ($f.Where -replace '^Larp\\', ''))
                if ($DryRun -and -not $env:RYUKI_TEST_MOVE) { Write-Host "[move] $($f.Where) -> $to"; continue }
                try { New-Item -ItemType Directory -Force $to | Out-Null; Move-Item -LiteralPath $f.Item.FullName -Destination $to -Force }
                catch { Show-Box "$($f.Where) could not be moved (is the game still open?).`n$($_.Exception.Message)" 'OK' 'Warning' | Out-Null; exit 1 }
            } else { $left += $f.Where; $noMods = $true }
        }
        if (-not $DryRun -or $env:RYUKI_TEST_MOVE) { @('off', (($left | Sort-Object) -join '|')) | Set-Content -LiteralPath $choiceFile -Encoding utf8 }
        if ($left) { $modsKept = 'other mods not loaded' }
    } else {
        if (-not $DryRun) { @('keep', $sig) | Set-Content -LiteralPath $choiceFile -Encoding utf8 }
        $modsKept = (@($found | ForEach-Object Kind | Sort-Object -Unique) -replace '^unknown$', 'files not ours') -join ', '
        $optiKept = $isOpti
        $optiIni = Join-Path $bin 'OptiScaler.ini'
        if ($isOpti -and (Test-Path -LiteralPath $optiIni)) {
            $fgOut = (Select-String -LiteralPath $optiIni -Pattern '^\s*FGOutput\s*=\s*(\S+)' | Select-Object -First 1).Matches.Groups[1].Value
            $optiFg = $fgOut -and ($fgOut -notmatch '^(nofg|auto)$')
        }
    }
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
    'native'      = 'Native: 100% (anti-aliasing only; heaviest)'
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
    # The window (V1.3): WPF in the F9 panel's colours (#24c99d). Windows 11 gives it the system's frosted see-through
    # background (acrylic); older Windows a dark rounded panel. Everyday choices first as tiles and switches, the rest
    # under "More options"; every choice has a plain-words tip (hover it).
    # Test hooks: RYUKI_SHOW_MORE opens "More options"; RYUKI_SNAPSHOT_BG (a picture) is drawn behind -Snapshot;
    # RYUKI_SELFTEST reads the choices back without showing the window (with -DryRun: compare the settings).
    Add-Type -AssemblyName PresentationFramework, PresentationCore, WindowsBase
    [xml]$xaml = @'
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        Width="800" SizeToContent="Height" WindowStartupLocation="CenterScreen" ResizeMode="NoResize"
        Background="Transparent" Topmost="True" FontFamily="Segoe UI Variable Text, Segoe UI" FontSize="13" Foreground="#E8EAED"
        UseLayoutRounding="True" TextOptions.TextFormattingMode="Display">
  <Window.Resources>
    <Style TargetType="ToolTip">
      <Setter Property="HasDropShadow" Value="False"/>
      <Setter Property="Template"><Setter.Value><ControlTemplate TargetType="ToolTip">
        <Border Background="#F51E2226" BorderBrush="#8024C99D" BorderThickness="1" CornerRadius="8" Padding="11,8">
          <ContentPresenter TextElement.Foreground="#E8EAED" TextElement.FontSize="12.5"/>
        </Border>
      </ControlTemplate></Setter.Value></Setter>
    </Style>
    <Style TargetType="ScrollBar">
      <Setter Property="Width" Value="8"/>
      <Setter Property="Template"><Setter.Value><ControlTemplate TargetType="ScrollBar">
        <Track x:Name="PART_Track" IsDirectionReversed="True">
          <Track.Thumb><Thumb><Thumb.Template><ControlTemplate TargetType="Thumb">
            <Border CornerRadius="4" Background="#45FFFFFF"/>
          </ControlTemplate></Thumb.Template></Thumb></Track.Thumb>
        </Track>
      </ControlTemplate></Setter.Value></Setter>
    </Style>
    <Style x:Key="Tile" TargetType="RadioButton">
      <Setter Property="Foreground" Value="#E8EAED"/>
      <Setter Property="Margin" Value="0,0,8,8"/>
      <Setter Property="Cursor" Value="Hand"/>
      <Setter Property="Template"><Setter.Value><ControlTemplate TargetType="RadioButton">
        <Border x:Name="b" CornerRadius="10" Background="#12FFFFFF" BorderBrush="#24FFFFFF" BorderThickness="1" Padding="12,9">
          <ContentPresenter/>
        </Border>
        <ControlTemplate.Triggers>
          <Trigger Property="IsMouseOver" Value="True"><Setter TargetName="b" Property="Background" Value="#22FFFFFF"/></Trigger>
          <Trigger Property="IsChecked" Value="True">
            <Setter TargetName="b" Property="Background" Value="#3324C99D"/>
            <Setter TargetName="b" Property="BorderBrush" Value="#24C99D"/>
            <Setter Property="Foreground" Value="#6FEAC6"/>
          </Trigger>
          <Trigger Property="IsEnabled" Value="False"><Setter Property="Opacity" Value="0.38"/></Trigger>
        </ControlTemplate.Triggers>
      </ControlTemplate></Setter.Value></Setter>
    </Style>
    <Style x:Key="Switch" TargetType="CheckBox">
      <Setter Property="Foreground" Value="#E8EAED"/>
      <Setter Property="Cursor" Value="Hand"/>
      <Setter Property="Margin" Value="0,7,0,7"/>
      <Setter Property="Template"><Setter.Value><ControlTemplate TargetType="CheckBox">
        <Grid Background="Transparent">
          <Grid.ColumnDefinitions><ColumnDefinition/><ColumnDefinition Width="Auto"/></Grid.ColumnDefinitions>
          <ContentPresenter VerticalAlignment="Center" Margin="0,0,18,0"/>
          <Border x:Name="track" Grid.Column="1" Width="44" Height="24" CornerRadius="12" Background="#33FFFFFF" VerticalAlignment="Center">
            <Ellipse x:Name="knob" Width="18" Height="18" Fill="#E8EAED" HorizontalAlignment="Left" Margin="3,0"/>
          </Border>
        </Grid>
        <ControlTemplate.Triggers>
          <Trigger Property="IsChecked" Value="True">
            <Setter TargetName="track" Property="Background" Value="#24C99D"/>
            <Setter TargetName="knob" Property="HorizontalAlignment" Value="Right"/>
            <Setter TargetName="knob" Property="Fill" Value="#0B1512"/>
          </Trigger>
          <Trigger Property="IsMouseOver" Value="True"><Setter TargetName="track" Property="Opacity" Value="0.85"/></Trigger>
        </ControlTemplate.Triggers>
      </ControlTemplate></Setter.Value></Setter>
    </Style>
    <Style x:Key="Primary" TargetType="Button">
      <Setter Property="Foreground" Value="#0B1512"/>
      <Setter Property="FontSize" Value="16"/>
      <Setter Property="FontWeight" Value="SemiBold"/>
      <Setter Property="Cursor" Value="Hand"/>
      <Setter Property="Template"><Setter.Value><ControlTemplate TargetType="Button">
        <Border x:Name="b" CornerRadius="12" Background="#24C99D">
          <Border.Effect><DropShadowEffect Color="#24C99D" BlurRadius="22" ShadowDepth="0" Opacity="0.45"/></Border.Effect>
          <ContentPresenter HorizontalAlignment="Center" VerticalAlignment="Center"/>
        </Border>
        <ControlTemplate.Triggers>
          <Trigger Property="IsMouseOver" Value="True"><Setter TargetName="b" Property="Background" Value="#43DDB4"/></Trigger>
          <Trigger Property="IsPressed" Value="True"><Setter TargetName="b" Property="Background" Value="#1CA883"/></Trigger>
        </ControlTemplate.Triggers>
      </ControlTemplate></Setter.Value></Setter>
    </Style>
    <Style x:Key="Ghost" TargetType="Button">
      <Setter Property="Foreground" Value="#E8EAED"/>
      <Setter Property="FontSize" Value="14"/>
      <Setter Property="Cursor" Value="Hand"/>
      <Setter Property="Template"><Setter.Value><ControlTemplate TargetType="Button">
        <Border x:Name="b" CornerRadius="12" Background="#10FFFFFF" BorderBrush="#33FFFFFF" BorderThickness="1">
          <ContentPresenter HorizontalAlignment="Center" VerticalAlignment="Center"/>
        </Border>
        <ControlTemplate.Triggers>
          <Trigger Property="IsMouseOver" Value="True"><Setter TargetName="b" Property="Background" Value="#24FFFFFF"/></Trigger>
        </ControlTemplate.Triggers>
      </ControlTemplate></Setter.Value></Setter>
    </Style>
    <Style x:Key="Link" TargetType="Button">
      <Setter Property="Foreground" Value="#24C99D"/>
      <Setter Property="FontSize" Value="13.5"/>
      <Setter Property="Cursor" Value="Hand"/>
      <Setter Property="Template"><Setter.Value><ControlTemplate TargetType="Button">
        <Border x:Name="b" CornerRadius="8" Background="Transparent" Padding="10,6"><ContentPresenter/></Border>
        <ControlTemplate.Triggers>
          <Trigger Property="IsMouseOver" Value="True"><Setter TargetName="b" Property="Background" Value="#1424C99D"/></Trigger>
        </ControlTemplate.Triggers>
      </ControlTemplate></Setter.Value></Setter>
    </Style>
    <Style x:Key="Caption" TargetType="Button">
      <Setter Property="Foreground" Value="#C8CCD0"/>
      <Setter Property="Width" Value="46"/>
      <Setter Property="Height" Value="34"/>
      <Setter Property="FontFamily" Value="Segoe MDL2 Assets"/>
      <Setter Property="FontSize" Value="10"/>
      <Setter Property="Template"><Setter.Value><ControlTemplate TargetType="Button">
        <Border x:Name="b" Background="Transparent" CornerRadius="{TemplateBinding Tag}"><ContentPresenter HorizontalAlignment="Center" VerticalAlignment="Center"/></Border>
        <ControlTemplate.Triggers>
          <Trigger Property="IsMouseOver" Value="True"><Setter TargetName="b" Property="Background" Value="#22FFFFFF"/></Trigger>
        </ControlTemplate.Triggers>
      </ControlTemplate></Setter.Value></Setter>
    </Style>
    <Style x:Key="Chip" TargetType="Border">
      <Setter Property="CornerRadius" Value="11"/>
      <Setter Property="Background" Value="#16FFFFFF"/>
      <Setter Property="BorderBrush" Value="#1EFFFFFF"/>
      <Setter Property="BorderThickness" Value="1"/>
      <Setter Property="Padding" Value="10,3"/>
      <Setter Property="Margin" Value="0,0,6,6"/>
    </Style>
    <Style x:Key="Section" TargetType="Border">
      <Setter Property="CornerRadius" Value="14"/>
      <Setter Property="Background" Value="#0AFFFFFF"/>
      <Setter Property="BorderBrush" Value="#1CFFFFFF"/>
      <Setter Property="BorderThickness" Value="1"/>
      <Setter Property="Padding" Value="16,13,16,14"/>
      <Setter Property="Margin" Value="0,0,0,12"/>
    </Style>
  </Window.Resources>
  <Border x:Name="Root" CornerRadius="16" Background="#F2131518" BorderBrush="#5524C99D" BorderThickness="1" TextElement.Foreground="#E8EAED">
    <Grid>
      <Grid.RowDefinitions><RowDefinition Height="Auto"/><RowDefinition Height="*"/><RowDefinition Height="Auto"/></Grid.RowDefinitions>
      <Grid x:Name="TitleBar" Background="Transparent" Height="34">
        <StackPanel Orientation="Horizontal" VerticalAlignment="Center" Margin="20,0,0,0">
          <Ellipse Width="8" Height="8" Fill="#24C99D" Margin="0,0,9,0"/>
          <TextBlock x:Name="TitleText" Foreground="#BCC1C7" FontSize="12"/>
        </StackPanel>
        <StackPanel Orientation="Horizontal" HorizontalAlignment="Right" VerticalAlignment="Top">
          <Button x:Name="MinBtn" Style="{StaticResource Caption}" Content="&#xE921;" Tag="0"/>
          <Button x:Name="CloseBtn" Style="{StaticResource Caption}" Content="&#xE8BB;" Tag="0,15,0,0"/>
        </StackPanel>
      </Grid>
      <ScrollViewer Grid.Row="1" VerticalScrollBarVisibility="Auto" Padding="24,2,24,0">
        <StackPanel>
          <Grid x:Name="Header" Background="Transparent">
            <StackPanel>
              <StackPanel Orientation="Horizontal">
                <TextBlock Text="RYUKI" FontSize="32" FontWeight="Bold" Foreground="#24C99D" FontFamily="Segoe UI Variable Display, Segoe UI"/>
                <TextBlock x:Name="Ver" FontSize="17" Foreground="#BCC1C7" VerticalAlignment="Bottom" Margin="10,0,0,6"/>
              </StackPanel>
              <TextBlock x:Name="Ready" FontSize="14" Margin="0,0,0,10" TextWrapping="Wrap"/>
              <WrapPanel x:Name="Chips" Margin="0,0,0,10"/>
            </StackPanel>
          </Grid>
          <Border Style="{StaticResource Section}">
            <StackPanel x:Name="PicBody">
              <DockPanel Margin="0,0,0,10">
                <TextBlock x:Name="PicHint" DockPanel.Dock="Right" Foreground="#BCC1C7" FontSize="12" VerticalAlignment="Center"/>
                <TextBlock Text="Picture" FontSize="16" FontWeight="SemiBold"/>
              </DockPanel>
            </StackPanel>
          </Border>
          <Border Style="{StaticResource Section}">
            <StackPanel x:Name="SpeedBody">
              <DockPanel Margin="0,0,0,10">
                <TextBlock x:Name="SpeedHint" DockPanel.Dock="Right" Foreground="#BCC1C7" FontSize="12" VerticalAlignment="Center"/>
                <TextBlock Text="Speed" FontSize="16" FontWeight="SemiBold"/>
              </DockPanel>
            </StackPanel>
          </Border>
          <Button x:Name="MoreBtn" Style="{StaticResource Link}" HorizontalAlignment="Left" Margin="-10,-4,0,6"/>
          <Border x:Name="MoreCard" Style="{StaticResource Section}" Visibility="Collapsed">
            <StackPanel x:Name="MoreBody">
              <TextBlock Text="More options" FontSize="16" FontWeight="SemiBold"/>
              <TextBlock Text="For when you know what you want. The defaults are fine for most people." Foreground="#BCC1C7" FontSize="12" Margin="0,2,0,4"/>
            </StackPanel>
          </Border>
        </StackPanel>
      </ScrollViewer>
      <Grid Grid.Row="2" Margin="24,8,24,20">
        <TextBlock x:Name="Foot" Foreground="#BCC1C7" FontSize="12" VerticalAlignment="Center" TextWrapping="Wrap" Margin="0,0,300,0"/>
        <StackPanel Orientation="Horizontal" HorizontalAlignment="Right">
          <Button x:Name="CancelBtn" Style="{StaticResource Ghost}" Content="Cancel" Width="110" Height="46" IsCancel="True" Margin="0,0,12,0"/>
          <Button x:Name="PlayBtn" Style="{StaticResource Primary}" Content="&#x25B6;   Play" Width="170" Height="46" IsDefault="True"/>
        </StackPanel>
      </Grid>
    </Grid>
  </Border>
</Window>
'@
    $win = [Windows.Markup.XamlReader]::Load((New-Object System.Xml.XmlNodeReader $xaml))
    function Get-El($n) { $win.FindName($n) }
    $brushes = New-Object System.Windows.Media.BrushConverter
    $muted = $brushes.ConvertFromString('#BCC1C7')
    function New-Text($text, [double]$size = 13, $brush = $null, [switch]$Bold) {
        $t = New-Object System.Windows.Controls.TextBlock
        $t.Text = $text; $t.FontSize = $size; $t.TextWrapping = 'Wrap'
        if ($brush) { $t.Foreground = $brush }
        if ($Bold) { $t.FontWeight = [System.Windows.FontWeights]::SemiBold }
        $t
    }
    function New-Tip($text) { $t = New-Text $text 12.5; $t.MaxWidth = 340; $t }
    function Split-Name($text) {
        if ($text -match '^(.*?): (.*)$') { return @($Matches[1], $Matches[2]) }
        if ($text -match '^(.*?) \((.*)\)$') { return @($Matches[1], $Matches[2]) }
        @($text, '')
    }
    function Add-Caption($parent, $text) {
        $t = New-Text $text 12 $muted
        $t.Margin = New-Object System.Windows.Thickness(0, 8, 0, 6)
        [void]$parent.Children.Add($t)
    }
    # A row of tiles (one choice of several): the name's part before ': ' as the title, the rest under it.
    function Add-Tiles($parent, [int]$columns, $names, $value, $subs, $tip) {
        $grid = New-Object System.Windows.Controls.Primitives.UniformGrid
        $grid.Columns = $columns
        $grid.Margin = New-Object System.Windows.Thickness(0, 0, -8, -8)
        $group = [guid]::NewGuid().ToString()
        foreach ($k in $names.Keys) {
            $parts = Split-Name $names[$k]
            $sub = if ($subs -and $subs.Contains($k)) { $subs[$k] } else { $parts[1] }
            $rb = New-Object System.Windows.Controls.RadioButton
            $rb.GroupName = $group; $rb.Tag = $k; $rb.Style = $win.FindResource('Tile'); $rb.IsChecked = ($k -eq $value)
            $sp = New-Object System.Windows.Controls.StackPanel
            [void]$sp.Children.Add((New-Text $parts[0] 14 -Bold))
            if ($sub) { $s = New-Text $sub 12 $muted; $s.Margin = New-Object System.Windows.Thickness(0, 2, 0, 0); [void]$sp.Children.Add($s) }
            $rb.Content = $sp
            $rb.ToolTip = New-Tip $(if ($tip) { "$($names[$k])`n`n$tip" } else { $names[$k] })
            [void]$grid.Children.Add($rb)
        }
        [void]$parent.Children.Add($grid)
        $grid
    }
    function Get-Picked($grid) { foreach ($c in $grid.Children) { if ($c.IsChecked) { return [string]$c.Tag } } }
    # An on/off switch with a title and a line under it.
    function Add-Switch($parent, $title, $sub, $on, $tip) {
        $c = New-Object System.Windows.Controls.CheckBox
        $c.Style = $win.FindResource('Switch'); $c.IsChecked = ($on -eq 'on')
        $sp = New-Object System.Windows.Controls.StackPanel
        [void]$sp.Children.Add((New-Text $title 14))
        if ($sub) { [void]$sp.Children.Add((New-Text $sub 12 $muted)) }
        $c.Content = $sp
        if ($tip) { $c.ToolTip = New-Tip $tip }
        [void]$parent.Children.Add($c)
        $c
    }
    function Get-On($c) { if ($c.IsChecked) { 'on' } else { 'off' } }

    # Header: the name, and what this PC is.
    (Get-El 'TitleText').Text = $app
    (Get-El 'Ver').Text = ($app -replace '^Ryuki\s*', '')
    (Get-El 'Ready').Text = 'Already set up for this PC: just press Play. Hover anything to see what it does.'
    foreach ($chip in @($name, "$gb GB video memory", "${sw} x ${sh} screen", "$threads CPU threads")) {
        $b = New-Object System.Windows.Controls.Border
        $b.Style = $win.FindResource('Chip'); $b.Child = New-Text $chip 12
        [void](Get-El 'Chips').Children.Add($b)
    }
    # 1. Picture.
    (Get-El 'PicHint').Text = "Auto picks: $((Split-Name $pictureNames[$autoPicture])[0])"
    $picGrid = Add-Tiles (Get-El 'PicBody') 3 $pictureNames $opt.picture $null 'How much detail the game draws. Auto picks what your video memory can hold; pick a lighter one if the game stutters or textures go missing.'
    # 2. Speed: render size, frame generation, the fps panel.
    $speed = Get-El 'SpeedBody'
    (Get-El 'SpeedHint').Text = "Auto picks: $((Split-Name $renderNames[$autoRender])[0]), $($fgShort[$autoFg])"
    $upName = if ($maker -eq 'NVIDIA' -and $name -match 'RTX') { 'DLSS' } else { 'FSR' }   # RTX cards upscale with DLSS (bin\dlss)
    Add-Caption $speed "Render size: smaller is faster; $upName sharpens it back up to your screen"
    $renGrid = Add-Tiles $speed 5 $renderNames $opt.render $null 'The game is drawn at this size and FSR scales it up to your screen. Smaller is faster but softer.'
    $cFg = Add-Switch $speed 'Frame generation' 'About twice as many pictures on screen; feels smoother' $opt.framegen 'Adds an in-between picture after each real one. Smoother on a high refresh screen; adds a little input delay.'
    $cFg.Margin = New-Object System.Windows.Thickness(0, 14, 0, 8)
    $fgSubs = [ordered]@{ auto = $fgShort[$autoFg]; xess = 'cleanest on fast turns'; fsr = 'lighter; can break up on fast turns'; dlss = 'RTX 40 / 50 only' }
    $fgGrid = Add-Tiles $speed 4 $fgNames $opt.fgmethod $fgSubs $null
    $fgGrid.IsEnabled = [bool]$cFg.IsChecked
    $cFg.Add_Click({ $fgGrid.IsEnabled = [bool]$cFg.IsChecked })
    $cPanel = Add-Switch $speed 'FPS panel' 'F9 shows and hides it while you play' $opt.panel 'A small panel with frames per second and CPU and GPU use.'
    $cPanel.Margin = New-Object System.Windows.Thickness(0, 14, 0, 0)
    # 3. More options, folded away until asked for.
    $more = Get-El 'MoreBody'
    $cWin = Add-Switch $more 'Play in a window' 'Instead of full screen' $opt.windowed 'Useful for recording or a second screen.'
    $cUhd = Add-Switch $more '4K output' '3840 x 2160; about a quarter fewer frames than 1440p' $opt.uhd 'For 4K screens. Heavier on the graphics card.'
    $cHdr = Add-Switch $more 'HDR' 'Turn on "Use HDR" in Windows display settings first' $opt.hdr 'Brighter highlights on an HDR screen. Windows HDR must be on.'
    $cUnlock = Add-Switch $more 'Unlock fps above 60' 'Experimental: the game runs faster than on a console' $opt.unlock 'The game was made for 60. Above that some things may run too fast.'
    Add-Caption $more 'Game settings'
    $presetGrid = Add-Tiles $more 2 $presetNames $opt.preset $null 'The game''s own quality settings.'
    Add-Caption $more 'Texture sharpness'
    $sharpGrid = Add-Tiles $more 3 $sharpNames $opt.sharp $null $null
    $cAniso = Add-Switch $more '16x texture filtering' 'Sharper ground in the distance (no visible change in our test)' $opt.aniso 'It does no harm; we saw no difference.'
    $cHair = Add-Switch $more 'Hair in the sun''s shadows' 'Backlit hair no longer glows; game version 1.0.2.1 only' $opt.hair 'Fixes glowing hair against the sun.'
    $moreBtn = Get-El 'MoreBtn'; $moreCard = Get-El 'MoreCard'
    $moreBtn.Content = "More options  $([char]0x25BE)"
    $moreBtn.Add_Click({
        $open = $moreCard.Visibility -ne 'Visible'
        $moreCard.Visibility = if ($open) { 'Visible' } else { 'Collapsed' }
        $moreBtn.Content = if ($open) { "Fewer options  $([char]0x25B4)" } else { "More options  $([char]0x25BE)" }
    })
    if ($env:RYUKI_SHOW_MORE) { $moreCard.Visibility = 'Visible'; $moreBtn.Content = "Fewer options  $([char]0x25B4)" }
    (Get-El 'Foot').Text = 'Your choices are remembered for next time. Saves are in Larp\data.'
    # Buttons and dragging (the window draws its own title bar).
    (Get-El 'PlayBtn').Add_Click({ $win.DialogResult = $true })
    (Get-El 'CloseBtn').Add_Click({ $win.DialogResult = $false })
    (Get-El 'MinBtn').Add_Click({ $win.WindowState = 'Minimized' })
    foreach ($n in 'TitleBar', 'Header') { (Get-El $n).Add_MouseLeftButtonDown({ if ($_.ButtonState -eq 'Pressed') { $win.DragMove() } }) }
    $win.Title = $app
    $win.MaxHeight = [System.Windows.SystemParameters]::WorkArea.Height - 24
    $root = Get-El 'Root'

    if ($Snapshot) {
        # A picture of the window over $env:RYUKI_SNAPSHOT_BG, frosted behind it as Windows 11 does it; not shown on screen.
        $w = $win.Width
        $win.Content = $null
        $root.Background = $brushes.ConvertFromString('#E2101215')
        $root.Measure((New-Object System.Windows.Size($w, [double]::PositiveInfinity)))
        $h = [math]::Ceiling($root.DesiredSize.Height)
        $stage = New-Object System.Windows.Controls.Grid
        $stage.Width = $w + 120; $stage.Height = $h + 120; $stage.ClipToBounds = $true
        $stage.Background = $brushes.ConvertFromString('#1B1F24')
        if ($env:RYUKI_SNAPSHOT_BG -and (Test-Path -LiteralPath $env:RYUKI_SNAPSHOT_BG)) {
            $bi = New-Object System.Windows.Media.Imaging.BitmapImage
            $bi.BeginInit(); $bi.UriSource = [Uri]$env:RYUKI_SNAPSHOT_BG; $bi.CacheOption = 'OnLoad'; $bi.EndInit()
            foreach ($frosted in $false, $true) {
                $img = New-Object System.Windows.Controls.Image
                $img.Source = $bi; $img.Stretch = 'UniformToFill'
                if ($frosted) {
                    $img.Effect = New-Object System.Windows.Media.Effects.BlurEffect -Property @{ Radius = 36 }
                    $img.Clip = New-Object System.Windows.Media.RectangleGeometry((New-Object System.Windows.Rect(60, 60, $w, $h)), 16, 16)
                }
                [void]$stage.Children.Add($img)
            }
        }
        $root.Width = $w; $root.Margin = New-Object System.Windows.Thickness(60); $root.VerticalAlignment = 'Top'; $root.HorizontalAlignment = 'Left'
        [void]$stage.Children.Add($root)
        $stage.Measure((New-Object System.Windows.Size($stage.Width, $stage.Height)))
        $stage.Arrange((New-Object System.Windows.Rect(0, 0, $stage.Width, $stage.Height)))
        $stage.UpdateLayout()
        $rtb = New-Object System.Windows.Media.Imaging.RenderTargetBitmap([int]$stage.Width, [int]$stage.Height, 96, 96, [System.Windows.Media.PixelFormats]::Pbgra32)
        $rtb.Render($stage)
        $enc = New-Object System.Windows.Media.Imaging.PngBitmapEncoder
        $enc.Frames.Add([System.Windows.Media.Imaging.BitmapFrame]::Create($rtb))
        $fs = [IO.File]::Create($Snapshot); $enc.Save($fs); $fs.Close()
        exit 0
    }
    # See-through: Windows 11 22H2 and later draw the system's acrylic behind the window (rounded by Windows); older
    # Windows get the rounded dark panel as it is.
    try { Add-Type -Namespace Ryuki -Name Dwm -MemberDefinition '[DllImport("dwmapi.dll")] public static extern int DwmSetWindowAttribute(IntPtr h, int a, ref int v, int s);' -ErrorAction Stop; $dwm = $true } catch { $dwm = $false }
    $acrylic = $dwm -and [Environment]::OSVersion.Version.Build -ge 22621
    if ($acrylic) {
        $chrome = New-Object System.Windows.Shell.WindowChrome
        $chrome.CaptionHeight = 0; $chrome.UseAeroCaptionButtons = $false
        $chrome.GlassFrameThickness = New-Object System.Windows.Thickness(-1)
        $chrome.ResizeBorderThickness = New-Object System.Windows.Thickness(0)
        [System.Windows.Shell.WindowChrome]::SetWindowChrome($win, $chrome)
        $root.CornerRadius = New-Object System.Windows.CornerRadius(0); $root.BorderThickness = New-Object System.Windows.Thickness(0)
        $root.Background = $brushes.ConvertFromString('#E2101215')
        (Get-El 'CloseBtn').Tag = New-Object System.Windows.CornerRadius(0)
    } else {
        $win.WindowStyle = 'None'; $win.AllowsTransparency = $true
    }
    $win.Add_SourceInitialized({
        if (-not $dwm) { return }
        $hwnd = (New-Object System.Windows.Interop.WindowInteropHelper($win)).Handle
        $v = 1; [void][Ryuki.Dwm]::DwmSetWindowAttribute($hwnd, 20, [ref]$v, 4)        # dark frame
        if ($acrylic) {
            [System.Windows.Interop.HwndSource]::FromHwnd($hwnd).CompositionTarget.BackgroundColor = [System.Windows.Media.Colors]::Transparent
            $v = 2; [void][Ryuki.Dwm]::DwmSetWindowAttribute($hwnd, 33, [ref]$v, 4)    # rounded corners
            $v = 3; [void][Ryuki.Dwm]::DwmSetWindowAttribute($hwnd, 38, [ref]$v, 4)    # acrylic backdrop
        }
    })
    $answer = if ($env:RYUKI_SELFTEST) { $true } else { $win.ShowDialog() }
    if (-not $answer) { exit 0 }
    $opt.picture = Get-Picked $picGrid
    $opt.render = Get-Picked $renGrid
    $opt.framegen = Get-On $cFg
    $opt.fgmethod = Get-Picked $fgGrid
    $opt.unlock = Get-On $cUnlock
    $opt.panel = Get-On $cPanel
    $opt.windowed = Get-On $cWin
    $opt.uhd = Get-On $cUhd
    $opt.hdr = Get-On $cHdr
    $opt.preset = Get-Picked $presetGrid
    $opt.sharp = Get-Picked $sharpGrid
    $opt.aniso = Get-On $cAniso
    $opt.hair = Get-On $cHair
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
# same average, same picture. It keeps finer levels a little longer, so only cards with 16 GB or more get it
# (15: some 16 GB cards report 15.9). Not 12 GB cards (18 Dec): an RX 6700 XT at Series S 1080p native filled its
# 10.8 GB budget within 15 minutes.
if ($gb -ge 15) { $env:LARP_DROP_HOLD_MS = '2000' }
# Crash data costs about 4 fps; on only when asked for it (a file named crash-data.txt), for the session after one that
# ended with the card stuck (crash-data-next.txt, written at 12), and with OptiScaler kept (4b).
$crashNext = Join-Path $here 'crash-data-next.txt'
$crashWhy = ''
if (Test-Path -LiteralPath (Join-Path $here 'crash-data.txt')) { $crashWhy = 'asked' }
elseif (Test-Path -LiteralPath $crashNext) { $crashWhy = 'after a hang' }
elseif ($optiKept) { $crashWhy = 'OptiScaler' }
if ($crashWhy) { $env:LARP_D3D12_DRED = '1' }
if ($noMods) { $env:LARP_NO_MODS = '1' }
if ($optiFg -and $env:LARP_FRAME_GENERATION -ne 'off') {
    # Two frame generators would fight over the same pictures: OptiScaler's (its FGOutput) is the one asked for.
    $env:LARP_FRAME_GENERATION = 'off'
    Remove-Item env:LARP_FG_ASYNC, env:LARP_FRAME_GENERATOR, env:LARP_FG_BACKEND, env:LARP_STREAMLINE_DIR -ErrorAction SilentlyContinue
    $fgUsed = 'by OptiScaler'
}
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
if ($modsKept) { $summary += ", mods: $modsKept" }
if ($crashWhy) { $summary += ", crash data on ($crashWhy)" }
$argsList = @('run', "`"$title`"", '--execute', '--console', $console, '--', '-skipToIIS')
if ($DryRun) {
    Write-Host "would start: $summary"
    Get-ChildItem env:LARP_* | Sort-Object Name | ForEach-Object { Write-Host ("  {0} = {1}" -f $_.Name, $_.Value) }
    Write-Host "  larp.exe $($argsList -join ' ')"
    exit 0
}

# 10. The session after a hang: crash data is on for it.
if ($crashWhy -eq 'after a hang') {
    Show-Box "Your last session ended with the graphics card stuck.`n`nCrash data is on for this session (about 4 fps slower), so if it happens again the log names the exact cause. It switches itself off after a session that ends without a hang." | Out-Null
}

# 10b. First start: say it takes a while.
if ($firstStart) {
    Show-Box "First start: the game's shaders are built now. This takes about 15-25 minutes and the game is very slow or looks stuck meanwhile.`n`nDon't close it. Later starts are quick." | Out-Null
}

# 11. Play.
$log = Join-Path $logs 'play.log'
if (Test-Path -LiteralPath $log) {
    Move-Item -LiteralPath $log -Destination (Join-Path $logs ('play-' + (Get-Item -LiteralPath $log).LastWriteTime.ToString('yyyy-MM-dd_HHmm') + '.log')) -Force
}
Set-Location $here
Write-Host "Ryuki V1.3.2 is running. Keep this window open; it closes by itself."
Write-Host $summary
Write-Host "Game: $title"
$crashLogs = @{}
Get-ChildItem -LiteralPath $data -Filter 'crashes.log' -Recurse -ErrorAction SilentlyContinue | ForEach-Object { $crashLogs[$_.FullName] = $_.Length }
$p = Start-Process -FilePath $exe -ArgumentList $argsList -NoNewWindow -PassThru `
    -RedirectStandardOutput $log -RedirectStandardError "$log.err"
$null = $p.Handle
$p.WaitForExit()
Add-Content -LiteralPath $log -Value "launcher: $summary"
Get-Content "$log.err" | Add-Content $log
Remove-Item -LiteralPath "$log.err"
$code = $p.ExitCode
# DXGI's device removed, hung and reset codes, or a host GPU failure written to crashes.log in this session.
$newCrash = (Get-ChildItem -LiteralPath $data -Filter 'crashes.log' -Recurse -ErrorAction SilentlyContinue | ForEach-Object {
    $from = if ($crashLogs.ContainsKey($_.FullName)) { $crashLogs[$_.FullName] } else { 0 }
    if ($_.Length -gt $from) {
        $fs = [System.IO.File]::Open($_.FullName, 'Open', 'Read', 'ReadWrite')
        try { [void]$fs.Seek($from, 'Begin'); (New-Object System.IO.StreamReader($fs)).ReadToEnd() } finally { $fs.Close() }
    } }) -join "`n"
$hung = ($code -in -2005270523, -2005270522, -2005270521) -or ($newCrash -match 'GPU failure|device removed|device hung|DEVICE_(REMOVED|HUNG|RESET)')
if ($hung) { Set-Content -LiteralPath $crashNext -Value "The session that ended $(Get-Date -Format 'yyyy-MM-dd HH:mm') stopped with the graphics card stuck." -Encoding utf8 }
elseif (Test-Path -LiteralPath $crashNext) { Remove-Item -LiteralPath $crashNext -ErrorAction SilentlyContinue }
if ($code -eq 0) { exit 0 }

# 12. Something went wrong: zip the logs to the Desktop and say what happened.
$stamp = Get-Date -Format 'yyyy-MM-dd_HHmm'
$zip = Join-Path ([Environment]::GetFolderPath('Desktop')) "Ryuki-logs-$stamp.zip"
$files = @($log) + @(Get-ChildItem -LiteralPath $data -Filter 'crashes.log' -Recurse -ErrorAction SilentlyContinue | ForEach-Object FullName)
try { Compress-Archive -LiteralPath $files -DestinationPath $zip -Force } catch { $zip = $log }
$why = (Get-Content -LiteralPath $log -Tail 40 | Where-Object { $_ -match '^(Error|Caused by|\s{4}\S)' }) -join "`n"
if ($hung) {
    $text = "The graphics card got stuck and Windows reset it."
    if ($family -eq 'RDNA 3' -or $family -eq 'RDNA 2') { $text += ' (a known RX 7000 / RX 6000 problem)' }
    if ($optiKept) { $text += "`n`nOptiScaler is in use: it may be the cause. Start again and answer Yes to move it aside." ; Remove-Item -LiteralPath (Join-Path $here 'mods-choice.txt') -ErrorAction SilentlyContinue }
    if ($crashWhy) { $text += "`n`nCrash data was on: the log zip names the cause." } else { $text += "`n`nCrash data is on for your next session, so a repeat names the cause." }
} elseif ($why -match 'Access is denied|cannot find|not found') {
    Remove-Item -LiteralPath $pathFile -ErrorAction SilentlyContinue
    $text = "larp couldn't open the game.`n$why`n`nStart PLAY.cmd again and pick the file game_scarlett_master.exe."
} else {
    $text = "The game stopped with code $code.`n$why"
}
Show-Box "$text`n`nPlease send this file to us:`n$zip" 'OK' 'Warning' | Out-Null
exit 1
