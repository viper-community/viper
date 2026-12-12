# Releasing: signed updates and the mod store

Players' copies of VIper install a release only if its manifest is signed with the **release key**,
an Ed25519 key pair:

* the public keys are `keys/update.pub` (64 hex digits each, one per line), built into
  `viper-patch` and everything that links it; a document signed by any of them is accepted;
* the private key is 64 hex digits (the key seed) that **never** goes into the repository, a file
  in it, a commit, an issue or a log. `viper-release` reads it only from the `VIPER_SIGNING_KEY`
  environment variable.

Whoever holds the private key can ship code to every player, so keep it in a password manager or
an OS keychain and keep a backup on a drive that stays unplugged. Prefer signing on your own machine over giving the key to
CI: a CI job that holds the key runs every build script and action it uses with access to it.
The release workflow signs only when the `VIPER_SIGNING_KEY` secret exists; without it, sign the
two documents yourself (below) and upload the `.sig` files.

## The tool

```sh
cargo run -p viper-release -- keygen                     # once: new key pair (see below)
cargo run -p viper-release -- update-manifest --version 0.2.0 --zip viper-0.2.0-windows.zip \
    --zip-url https://github.com/viper-community/viper/releases/download/v0.2.0/viper-0.2.0-windows.zip \
    --out dist/update-v1.toml
cargo run -p viper-release -- store-index --source store/mods.toml --tag v0.2.0 --out dist/store-v1.toml
VIPER_SIGNING_KEY=... cargo run -p viper-release -- sign dist/update-v1.toml dist/store-v1.toml
cargo run -p viper-release -- verify dist/update-v1.toml dist/store-v1.toml
```

`sign` refuses a key that isn't in `keys/update.pub`, and checks each document the way players'
copies will (kind, format, expiry, versions, http(s) URLs, hashes, paths inside the install folder)
before writing `<file>.sig`.

## A release

Players download one thing: `viper-<version>-windows.zip`, holding `viper.exe`. Everything else on
the release is fetched by installed copies on their own.

1. Set `version` in the root `Cargo.toml` to the new version; it is what installed copies compare
   against, and only a higher version is installed. (VIctory is built into `viper.exe`, so moving
   to a newer VIctory commit is a VIper release like any other.)
2. Build the zip (`.github/workflows/release.yml` shows how) and write `update-v1.toml` from it
   with `--zip` and `--zip-url` (the zip's download address on the release). The manifest lists
   each file in the zip with its SHA-256 and the zip's own; installed copies download the zip,
   check it, take the files out, check them, and self-test the new `viper.exe` before installing.
3. Write `store-v1.toml` from `store/mods.toml`, then sign both.
4. Publish the release: the zip, plus `update-v1.toml`, `update-v1.toml.sig`, `store-v1.toml`,
   `store-v1.toml.sig` and the store's own mods (`viper_waypoint.dll`). The workflow does this when
   the `VIPER_SIGNING_KEY` secret is set; otherwise upload the signed files to the release by hand
   (`gh release upload <tag> ...`). Never upload unsigned ones.

Installed copies read `releases/latest/download/update-v1.toml` and `.../store-v1.toml`, so the
newest release must always carry both.

## Choosing which releases installed copies get

Installed copies install the version named by the `update-v1.toml` on the latest release (after
asking the player), so that document alone decides what they are offered. A release can therefore
go up for new players without being pushed to everyone who has VIper already. `scripts/publish.sh`
does the uploading (push the tag first; `--dry-run` shows what it would change):

```sh
# a release installed copies are offered: signs a new update-v1.toml for it
VIPER_SIGNING_KEY=... scripts/publish.sh release v0.2.0 dist/viper-0.2.0-windows.zip --ota --notes "What changed"
# a release that is only a download: carries the update documents served now over unchanged,
# so installed copies keep being offered what they were offered before
scripts/publish.sh release v0.2.1 dist/viper-0.2.1-windows.zip
# later, offer an already published release to installed copies
VIPER_SIGNING_KEY=... scripts/publish.sh ota v0.2.1
```

Every release carries `viper.exe` as an asset of its own and a manifest with one entry per file,
which every installed updater reads, the oldest included. Offering an older release than the one
offered so far (to stop a bad one spreading) reaches only copies older than it: nothing is
downgraded, so copies that took the bad one need a newer fix. `GH` names the `gh` command to use and
`VIPER_REPO` the repository.

The trainer is built into `viper.exe`, which copies it to `mods/viper_trainer.dll` on the first
start. After an update, that copy is replaced with the new built-in trainer while it is still the
untouched copy VIper put there; a trainer the player replaced or deleted is left alone.

## Expiry

Every document carries `expires` (180 days unless `--expires-days` says otherwise), and installed
copies refuse an expired one. Without it, anyone between a player and GitHub could keep serving an
old, validly signed manifest or store index forever, so the player would never see a new release or
a revoked mod. So, **before the latest release's documents expire**, even when there is nothing new:

```sh
cargo run -p viper-release -- renew dist/update-v1.toml dist/store-v1.toml
VIPER_SIGNING_KEY=... cargo run -p viper-release -- sign dist/update-v1.toml dist/store-v1.toml
```

and replace the four `.toml`/`.sig` assets on the latest release (`gh release upload --clobber`). If they do expire, installed copies keep
working; they just install nothing until fresh documents are up.

## Changing the store between releases

Edit `store/mods.toml`, write and sign a new `store-v1.toml` (its `serial` is the current time, so it is
newer than any before), and replace the two assets on the latest release.

## A/B tests

A release can go to some installed copies first. Every copy has a fixed `ab_group`, four hex
digits (`0000` to `fffe`). Group `ffff` (`beta`) is reserved for players who enable the launcher's
"Become Beta Tester" toggle and is never assigned automatically. The `ab_group` is never sent
anywhere: every copy downloads the same `update-v1.toml` and works out for itself which release in
it is its own. `viper update` prints the `ab_group`, and `VIPER_AB_TEST_GROUP=1234` (or `beta`) in
the environment overrides it (to try a test release on purpose).

The release for everyone stays at the top of the manifest; test releases are added under it for
ranges of `ab_group` values (hex, both ends included, or `beta` which writes `ffff`):

```sh
# the release for everyone, as usual
cargo run -p viper-release -- update-manifest --version 0.2.0 --zip viper-0.2.0-windows.zip --zip-url URL --out dist/update-v1.toml
# the test release, on its own release (tag v0.3.0-beta.1) and with its own zip
cargo run -p viper-release -- update-manifest --version 0.3.0-beta.1 --zip viper-0.3.0-beta.1-windows.zip --zip-url URL --out dist/beta.toml
# offer it to opt-in beta testers (`beta` -> `ffff`), or a quarter of all copies (`0000-3fff`)
cargo run -p viper-release -- add-test --groups beta --release dist/beta.toml dist/update-v1.toml
VIPER_SIGNING_KEY=... cargo run -p viper-release -- sign dist/update-v1.toml
```

A copy takes the newest release it may have: the test release when its group is in one of the
ranges and the test release is newer, the release for everyone otherwise. `0000-3fff` is a quarter of
all copies, `0000-00ff` one in 256. Every release in a manifest needs its own version.

* **Widening** a test: run `add-test` again with the same release and wider ranges (it replaces the
  entry), sign, and replace `update-v1.toml` and its `.sig` on the latest release.
* **Ending** it: publish the tested version (or a newer one) as the release for everyone. Copies that
  took the test release keep it until a newer release comes, since nothing is downgraded; so a test
  release that went wrong is fixed with a newer test release for the same groups, then the release
  for everyone moves past it.

Which zip a copy downloads still shows its range to whoever serves the files, so don't treat the
group as secret, only as never reported.

## Withdrawing a mod

If a listed mod turns out to be malicious or badly broken, remove its entry and add its SHA-256 to
`store/mods.toml`, then publish the store index as above:

```toml
[[revoked]]
sha256 = "..."
reason = "what it does wrong, in a few words"
```

Every installed copy that reads the index moves any DLL with that hash out of its `mods` folder
(to `mods/.disabled/`) and shows the reason. Keep revoked entries in the list for good.

## Withdrawing a release

Releases are never downgraded, so a bad release is fixed by publishing a newer one. Each update
keeps the program it replaced as `viper.previous.exe`, and the launcher window offers players to go
back to it ("Trouble with VIper 0.2.0? Go back to VIper 0.1.9", before the game starts and after it
stopped with a problem; `viper rollback` on the command line). Going back swaps the two programs, so
the player can switch forward the same way, and the version they left isn't offered again as an
update; the next newer release is. Nothing switches by itself: the player decides.
A new `viper.exe` is only installed after it passed `viper.exe --self-test`, reporting exactly the
manifest's version, so a release whose program can't start can't be installed.

## Known-bad versions

A launcher release that turns out broken (0.2.26-beta.3 showed many players a blank window) is
marked known-bad in the signed manifest:

```sh
scripts/mark-bad.sh 0.2.26-beta.3
```

It fetches the live `releases/latest/update-v1.toml` from KV, adds the version to its `bad` list
(`viper-release mark-bad`, which refuses to mark a version the manifest offers), signs it with the
release key from the Keychain, verifies it, uploads the document and its signature together and
verifies the live pair. If the signature upload fails, it puts the original pair back.

The list is part of the signed document, so a forged or unsigned list is refused like any bad
manifest. A copy running a listed version checks the list at start, before it opens any window
(so a broken page or WebView2 can't stop it), and, if the manifest offers a newer good release for
its channel (the release for everyone, or its `[[test]]` release when Beta Tester is on), installs it
without a click: download, signature, self-test of the new program, swap, restart. The new launcher
says "VIper updated from vX (a known-bad version) to vY". If no newer good release exists yet, it
only warns. It never does this with a game running (then before Play), never offline, and never as a
downgrade. No listed version is ever offered as an update. Every other update stays click-to-apply.

`viper-release update-manifest --keep-bad-from <live manifest>` carries the list into a new
manifest (`scripts/publish.sh` does this), and `add-test`, `renew` and `sign` keep it. Check that
the list is still there (`bad = [...]` near the top) before uploading a manifest built another way.

## The GitLab mirror

Launchers fall back to `https://gitlab.com/viper-mods-group/viper/-/releases/permalink/latest/downloads/<file>`
(update-v1.toml, store-v1.toml and their .sig) when viper-mods.com and GitHub can't be reached. That
path resolves only for release links with a direct asset path; a file in the generic package registry
alone 404s there (0.2.26 shipped like that at first). `scripts/publish.sh` mirrors every file it puts
on GitHub to the GitLab release of the same tag (`gitlab_mirror`: package `viper/<version>`, link with
`direct_asset_path=/<name>`), with the token from `GITLAB_TOKEN`. After a release by hand, check:

```sh
curl -sL -o /dev/null -w '%{http_code}\n' https://gitlab.com/viper-mods-group/viper/-/releases/permalink/latest/downloads/store-v1.toml
```

## The install zip

Browsers hold back a bare `viper.exe` (SmartScreen, Defender's cloud reputation), so newcomers get
`VIper-<version>-install.zip` from the GitHub release instead: `install.bat`, `update.bat` and
`README.txt`, no program inside. `install.bat` downloads `viper.exe` from the same release with
Windows' curl (a file curl fetches carries no Mark-of-the-Web) into `%LOCALAPPDATA%\VIper`, checks
it against the SHA-256 baked in at packaging time, adds "VIper" shortcuts and starts it. Build it
from the exact `viper.exe` uploaded next to it, after the Windows gate:

```sh
scripts/package-zip.sh 0.2.26-beta.8 dist/viper.exe dist   # -> dist/VIper-0.2.26-beta.8-install.zip
```

Upload both to the release (`viper.exe` and the zip). `viper-mods.com/download` sends the zip
cohort to the URL in KV `install/zip_url`; set it to the new zip's asset URL once an end-to-end
install on a test PC passed. install.bat writes `%LOCALAPPDATA%\VIper\install.toml` (a random
`install_id`); the scripts and a launcher that finds it send install-funnel stage events to
`/api/install/event` (`crates/viper-play/src/install_funnel.rs`).

## The Windows gate

No launcher goes out without passing the Windows gate on the exact `viper.exe` being uploaded:

```sh
scripts/windows-gate.sh dist/viper.exe              # the first PC in the hosts file that answers
scripts/windows-gate.sh dist/viper.exe --host NAME
```

The PCs come from a private hosts file outside the repository (`$VIPER_GATE_HOSTS`, or
`~/.config/viper-gate/hosts`), one per line: `NAME USER@ADDRESS SSH_KEY GATE_FOLDER`. The PC needs a
logged-on user (WebView2 runs in that session). It copies the exe to the PC, checks the copy's
SHA-256, then:

- **Defender**: an on-demand scan of that file (`MpCmdRun -Scan -ScanType 3 -DisableRemediation`),
  and no Defender detection of it while the gate runs;
- **`viper.exe --self-test`**: the program starts and its updater works;
- **`viper.exe --self-test-ui`**: the real launcher page loads in WebView2 (off-screen, in the
  logged-on user's session through an InteractiveToken task, on a hidden desktop, with a private
  profile that never touches the player's settings) and reports that it rendered within 30 s.
  0.2.26-beta.3 fails here: WebView2 refused its 2.2 MB inline page.

It prints one line per check and `GATE PASS` / `GATE FAIL: <reasons>`, and exits non-zero on any
failure or when no Windows PC answers. `scripts/publish.sh` runs it before uploading anything
(`--gate-host` picks the PC). The local `./publish.sh` / `./publish-beta.sh` must run it too, right
after copying the built `viper.exe` back and before the first `kv.sh put`:

```sh
"$ROOT/scripts/windows-gate.sh" "$STAGE/viper.exe" || die "the Windows gate refused this build"
```

When it fails, don't publish. `--self-test-ui` names the reason (WebView2 could not start, with
its error and the runtime version; or no ready message from the page, with the last page-load
event). Run the exe by hand on that PC to look, fix it, build again. A Defender hit on our own
build is a false positive until shown otherwise: submit the file to Microsoft
(microsoft.com/wdsi/filesubmission) and don't ship it until the verdict is clean.

Two cargo tests guard the same failure in source: `crates/viper-play/tests/ui_delivery.rs` fails if
the page is ever handed to WebView2 inline (`with_html`), checks that it loads from `viper://`, and
fails above a 6 MB page budget (it warns above 1.5 MB).

At run time, the launcher logs to `launcher.log` the WebView2 creation error and the runtime version
when WebView2 can't start, and "launcher page rendered in N ms" when it can. If the page doesn't
report its first render within 15 s, it logs "launcher page did not render: <reason>", sends the
logs (Beta Testers), and switches the window to the plain Win32 controls. That window has an "Update
to vX" button whenever a newer launcher is offered, so a launcher whose page can't show still
updates with a click.

## Changing the document format

The format number is in the file name (`update-v1.toml`). If the format must change, keep publishing
`update-v1.toml` alongside `update-v2.toml`, describing a release whose updater reads v2, so copies
with the old updater get to the new one through it.

## Rotating the key

1. Generate the new key (`keygen --public new.pub`) and append its line to `keys/update.pub`.
2. Ship a release with both keys built in, signed with the old one (or with both:
   `VIPER_SIGNING_KEY=old,new` writes one signature line per key).
3. Once players have had time to update through it, remove the old line and sign with the new key
   only. Copies older than step 2 must update through that release first, so keep its manifest
   around (renewed) for a while.

If a private key is ever exposed, do this at once and say so in the release notes: until a player
has a release without the exposed key, whoever has it can sign updates for that player.

## The store-only key

`keys/store.pub` holds a second kind of key that signs **only** `store-v1.toml`. The marketplace
server holds its private half so it can publish mod releases built and attested by GitHub Actions
(see `docs/mod-repos.md`) without the release key. `viper-patch` accepts store-only keys for store
indexes and never for an update manifest, and `viper-release sign` refuses to sign an update
manifest with one. A leaked store key can therefore list mods (each still checked against its
SHA-256), but never ship a launcher; rotate it like the release key, with a launcher release.

A `.sig` file may hold several lines, and a document passes when any line is good. While older
launchers (built before `keys/store.pub` existed) are still around, each store index carries a
store-key line and a release-key line, the second added on the maintainer's machine.
