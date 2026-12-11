# Mod repositories: build, attest, publish

Every mod in the VIper store lives in its own public repository in the `viper-mods` GitHub
organization, named `mod-<id>` (for example `viper-mods/mod-weather-fix`). GitHub Actions builds
the mod there and records a signed attestation of the DLL it built. The marketplace server
checks that attestation and the source, then publishes the release. It never builds or runs mod
code itself, and nobody uploads DLLs by hand.

## What a mod repository holds

Start a new mod from the template repository
[viper-mods/mod-template](https://github.com/viper-mods/mod-template) ("Use this template"): it
holds exactly this layout and builds green as it is.

```text
Cargo.toml              the crate; `viper` as a git dependency pinned by `rev`
Cargo.lock              committed: CI builds with --locked
.cargo/config.toml      x86_64-pc-windows-msvc, rust-lld, /NOENTRY /NODEFAULTLIB /DYNAMICBASE
src/                    the mod
CHANGELOG.md            one `## v<version>` section per release
LICENSE                 the license text (GPL-3.0-or-later for forks of VIper's own mods)
README.md
viper-mod.toml          store metadata (below)
CODEOWNERS              from templates/mod-repo/, unchanged
.github/workflows/build.yml   from templates/mod-repo/, unchanged
```

Optional: a launcher settings page (`*.ui.html`) and a thumbnail, named in `viper-mod.toml`.
No secrets, no binaries, no game data.

The `viper` dependency:

```toml
[dependencies]
viper = { git = "https://github.com/viper-community/viper", rev = "<commit>" }
```

### viper-mod.toml

```toml
id = "weather-fix"            # store id: lower-case a-z, 0-9, -; the repository is mod-<id>
dll = "viper_weather_fix.dll" # what cargo builds; installed as mods/<dll>
name = "Weather Fix"
description = "..."
license = "GPL-3.0-or-later"  # SPDX
abi = 2                       # VIper link ABI
upstream = "https://github.com/<owner>/<repo>"   # optional: where this fork came from
ui = "viper_weather_fix.ui.html"                 # optional
thumbnail = "thumbnail.png"                      # optional
```

The version is the `version` in `Cargo.toml`. `name` and `description` seed the store entry when a
mod is first listed; later releases keep whatever the store shows.

## The build

`.github/workflows/build.yml` is a short stub that calls
`viper-community/viper/.github/workflows/build-mod.yml` pinned by commit SHA. That reusable
workflow has two jobs:

* **build**: read-only token, no secrets. Installs the Rust toolchain for
  `x86_64-pc-windows-msvc` (or the one in `rust-toolchain.toml`), runs
  `cargo build --release --locked`, and uploads the DLL and its SHA-256 as the `viper-mod`
  artifact.
* **attest**: runs only for pushes to `main`. It never checks out or runs the mod's code: it
  downloads the artifact, checks its digest against the build job's, and attests it with
  `actions/attest-build-provenance` (Sigstore's public-good instance; free for public
  repositories).

Pull requests build too, so authors see failures, but they are never attested or published.

## Releasing

1. Change the code, bump `version` in `Cargo.toml` (SemVer; it must be higher than the store's),
   add a `## v<version>` section to `CHANGELOG.md`, and update `Cargo.lock`.
2. Open a pull request to `main` and merge it once the build passes. `main` takes changes only
   through pull requests; changes to `.github/` or `CODEOWNERS` also need a VIper maintainer's
   review.
3. The marketplace checks `main` every few minutes. When the version went up, it fetches the
   artifact and its attestation and checks:
   * the attestation: Sigstore bundle against the public-good root; its subject is the DLL's
     SHA-256; the repository, `refs/heads/main`, the commit, and that it was made by
     `build-mod.yml` at an allowed commit;
   * `.github/` and `CODEOWNERS` at that commit match the template byte for byte;
   * the PE file: x64, no entry point, no imports, no TLS, `VIPER_LINK` exported, no section that
     is both writable and executable, under 8 MB;
   * the version is higher than the store's, the changelog has its section, and `viper-mod.toml`
     names this repository's id and DLL;
   * a scan of the source: build scripts, proc macros and dependencies outside the allow list,
     network, process, file or memory-protection API use, large byte arrays or high-entropy
     blobs, binaries, obfuscation, near-copies of another mod, very large diffs, and license or
     owner changes.

   A clean release is published at once: the DLL, its `mods.json` entry and a newly signed
   `store-v1.toml`. Anything the scan finds holds the release for a maintainer to approve or
   reject; it is not an error, and the author sees the findings.

### Beta versions

A SemVer pre-release version (`0.4.17-beta.1`) is published as the mod's **beta**, beside its
release: the DLL goes to `mods/beta/<file>`, and the `mods.json` entry and the signed index get a
`beta` block (version, URL, SHA-256, size, ABI) while `version`, `url` and `sha256` stay the
release's. Only players who turned on *Get beta versions* for the mod (or *Beta versions for all
mods*) in the launcher get it; launchers from before beta versions ignore the block. A beta needs a
release first, keeps the mod's file name and must be newer than the beta already out. Precedence
is SemVer's, so `0.4.17-beta.2 < 0.4.17`: publishing the release `0.4.17` ends the beta, and beta
players move on to it. For a beta of the next version, bump the patch first (`0.4.17-beta.1`
after `0.4.16`, never `0.4.16-beta.1`, which is older than `0.4.16`). The checks are the same as
for a release.

### Rollback

The launcher keeps the last two builds of every mod it updates or replaces (in
`mods/.backups/`), so a player can roll back from the mod's page. A rolled-back mod is pinned:
no update reaches it until the player unpins it or picks Update.

## Who can do what

The organization's base permission is *No access*, and members can't create repositories. The
mod's author gets *Maintain* on its repository only. Branch protection on `main` requires a pull
request and code-owner review, and applies to admins too. A VIper GitHub App opens the setup and
template-update pull requests and reads build runs and attestations.

## Signing

The store index is signed with the store-only key (see `docs/releasing.md`), which can't sign a
launcher update.
