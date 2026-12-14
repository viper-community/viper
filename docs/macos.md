# VIper on macOS with WinMac

This is an experimental Apple Silicon launcher for the Xbox Series build supported by VIper. Build and gameplay verification are pending. The integration targets [WinMac](https://github.com/sahib453/WinMac) at revision `bf3e811`.

## Build the launcher

Use macOS 15 or newer, Xcode Command Line Tools, current stable Rust with rustup (1.89 or newer), and Bun. From the VIper checkout run

```sh
./scripts/build-macos.sh
open dist/VIper.app
```

The script builds the trainer, keyboard and mouse mod and hot-reload host as Windows x64 DLLs. It embeds them in the Apple Silicon launcher backend, builds the React page with Bun, and packages the AppKit and WebKit host. The resulting app and ZIP in `dist/` are ad hoc signed for local development. Distribution signing and notarization are separate release tasks. The manual GitHub Actions workflow **Build VIper for macOS** produces the same ZIP and runs the game-independent checks.

## Play

1. Finish WinMac's setup in its own folder, including Wine, Rosetta and the Metal bridge. Keep the original game and its assets together outside the WinMac checkout.
2. In VIper, click **Choose WinMac** and select the configured folder or the WinMac.app inside it. VIper uses `tools/macos/repro-native.sh`. It never runs WinMac setup.
3. Use **Import WinMac settings** to copy a saved WinMac.app game selection and switches. The import merges saved values and extra switches into VIper's environment settings. Review these before launch, especially if you changed graphics modes. This is a snapshot. Further changes in WinMac.app require another import.
4. If necessary, select the original game executable or its folder. VIper validates the game and seeds the bundled mods beside it. **Play** links the enabled mods into a sibling `.viper` file. **Play without mods** gives WinMac the original executable. Neither replaces the original.
5. Use **M** or **fn + F4** for the trainer. WinMac uses F8 to release the mouse and F10 for settings. VIper skips those keys when assigning new menus, including combinations with modifiers. **Key Bindings** flags conflicts and leaves existing choices intact. For live development create `hotreload/` beside the original executable before starting, then follow the [hot reload guide](hot-reload.md).

The app shares the marketplace, custom settings pages, key bindings, developer uploads and mod rollback format with the Windows launcher. Only install mods you trust. Mods execute inside Wine with access to your files. Developer tokens go in the login Keychain.

## Command line

```sh
viper=dist/VIper.app/Contents/MacOS/viper
export VIPER_WINMAC="/path/to/WinMac"
export WINMAC_GAME_EXE="/path/to/game/game_scarlett_master.exe"
"$viper" --no-mods
"$viper" --offline
"$viper" patch "$WINMAC_GAME_EXE"
"$viper" mods
"$viper" store list
```

An explicit executable and `--runtime /path/to/WinMac` take precedence over the environment and saved choices. Without an executable, VIper also looks in WinMac's configured game folder and the usual local locations. Use `--` before title arguments. Set WinMac options such as `WINMAC_CONSOLE=series-s` in the environment or the launcher. The desktop's saved switches override inherited switches. The launcher passes arguments individually. Shell expressions are literal.

## Files and compatibility

- VIper saves preferences, cached profiles and the desktop session log in `~/Library/Application Support/VIper/`. **Open session log** opens `winmac.log`. The CLI writes to the terminal.
- WinMac builds from its own checkout. VIper uses a temporary Wine launcher link to start the Windows process in the game folder. This keeps `mods/`, `viper.toml`, `viper.log` and `hotreload/` relative to the game. The existing Wine prefix and WinMac data directory remain in use. Set `WINMAC_DATA_DIR` explicitly if the Windows username in a custom prefix differs from your Mac username. Quit the game before importing saves. VIper keeps replaced save files under `~/.local/share/VIper/save-backups/` by default.
- An optional WinMac title profile matching the retail build is adapted in a separate cache for the linked image. Its original file is preserved. WinMac still validates the mapped layout and hook sites. WinMac's balanced render-scale override requires the retail image hash, so modded launches default to quality. Use the original executable for a baseline comparison.
- Offline mode skips automatic mod downloads. WinMac's own Cargo build may still need dependencies. The signed Windows launcher updater does not deliver Mac bundles. Rebuild or replace VIper.app to change launcher versions. The marketplace can update and roll back mods independently.
- Mods that require Windows-only drivers, companion programs or another emulator's native interfaces may need additional porting. WinMac's own scripts manage shaders, the graphics backend and the Wine prefix.

## Verification after setup

Run `cargo test --locked -p viper-play` and `cargo test --locked -p viper-patch`, then build the app. From a logged-in Mac desktop, `dist/VIper.app/Contents/MacOS/viper --self-test-ui 30` opens the packaged page offscreen and waits for React to report its first render. This path uses an ephemeral WebKit data store and skips the launcher backend, game discovery and Keychain. Confirm first launch, settings persistence, a path containing spaces, and a vanilla launch. Compare the original executable's digest before and after a modded launch. Check trainer input, controller input, a key change, mod toggling, marketplace install and rollback, hot reload, save location and exit status. Check a second launch after the initial shader compilation. Use a disposable saves folder for import checks.
