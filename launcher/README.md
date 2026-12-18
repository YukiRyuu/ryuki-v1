# Launcher

These files go in the release zip, not in a build folder. The release layout is:

```
PLAY.cmd
READ ME FIRST.txt
Larp\play-ryuki-v1.ps1
Larp\bin\larp.exe, shader-replace\, fsr\, dlss\, streamline\, xess\, D3D12\
```

`PLAY.cmd` starts `Larp\play-ryuki-v1.ps1`, which checks the PC, shows the options window, picks settings for the card and starts larp.
