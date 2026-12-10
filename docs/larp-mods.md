# LARP / LARPcity mods under VIper

VIper mods and LARP mods are two different kinds of file, loaded by two different programs, and
they can run in the same game at the same time.

| | VIper mod | LARP / LARPcity mod |
|---|---|---|
| What it is | `no_std` DLL with no entry point that exports `VIPER_LINK` | ordinary Windows DLL or `.asi` with a `DllMain` |
| Who loads it | `viper-patch` links it into a copy of the game executable | `larp.exe` calls `LoadLibraryW` on it before it starts the game |
| Where it goes | `<game folder>\mods` | `<larp root>\mods`, `<larp root>\bin\mods` or `%LOCALAPPDATA%\larp\mods` |
| Runs under | every runtime (VIctory, Darner, LARP, ...) | LARP and its forks only |

`<larp root>` is the folder above the `bin` folder that holds `larp.exe`. LARP scans the three
folders in that order and skips a file name it has already loaded; `LARP_NO_MODS=1` turns its
loader off.

## Using LARP mods with VIper

* **VIper's managed LARP runtime** (Runtime picker → LARP) lives in
  `runtimes\larp\Larp\bin\larp.exe` inside the VIper folder, so its own mods folder is
  `runtimes\larp\Larp\mods` (VIper creates it). A separate LARPcity install elsewhere has its own
  `mods` folder, which VIper's copy never looks at.
* **`%LOCALAPPDATA%\larp\mods`** is scanned by every LARP build, so mods placed there load both in
  a standalone LARPcity and in VIper's LARP.
* **Your own LARPcity install**: add it as a custom runtime
  (`"D:\Larp\bin\larp.exe" run {exe} --execute`). LARP then loads the mods of that install as usual
  and the VIper mods run too, because they are inside the patched game executable.
* A LARP mod put in the game's `mods` folder is not a VIper mod: VIper leaves it out and says where
  it belongs, instead of refusing to patch.

## What can still conflict

Both kinds of mod patch the same game in the same process. VIper changes only the prologue of the
game's cheat-input handler and one call in the UI movie loader on disk; anything else a VIper mod
does happens at run time, like a LARP mod. Expect trouble only when both sides change the same
thing: the same game function, the same camera, the same hotkey (LARP's own menu is `F10`), or both
hooking D3D12 `Present` (for example VIper's `viper_vr` together with a LARP VR build). A LARP mod
that identifies the game by the file's hash or size will not recognise the patched copy.
