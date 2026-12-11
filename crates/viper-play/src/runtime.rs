//! Managed GTA VI runtime definitions, persisted selection parsing, and `viper-mods.com`
//! download specs. All managed runtime executables are hosted exclusively on `viper-mods.com`.

#![cfg_attr(not(windows), allow(dead_code))]

use std::path::{Path, PathBuf};

/// Base URL where all VIper-managed runtime executables and release indexes live.
pub const SITE_RELEASES_BASE: &str = "https://viper-mods.com/releases";

/// Built-in, VIper-managed runtime families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ManagedRuntime {
    Darner,
    Larp,
    LarpAmd,
    // The UI and saved selections use `id()`; kebab-case alone would send "re-victory" and
    // "fox-hound", so the launcher labelled Auto (ReVIctory on AMD) with the first runtime, Darner.
    #[serde(rename = "revictory", alias = "re-victory")]
    ReVictory,
    #[serde(rename = "foxhound", alias = "fox-hound")]
    FoxHound,
    VictoryXmem,
    VictoryNvidia,
}

impl ManagedRuntime {
    pub const ALL: [ManagedRuntime; 7] = [
        ManagedRuntime::Darner,
        ManagedRuntime::Larp,
        ManagedRuntime::LarpAmd,
        ManagedRuntime::ReVictory,
        ManagedRuntime::FoxHound,
        ManagedRuntime::VictoryXmem,
        ManagedRuntime::VictoryNvidia,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            ManagedRuntime::Darner => "darner",
            ManagedRuntime::Larp => "larp",
            ManagedRuntime::LarpAmd => "larp-amd",
            ManagedRuntime::VictoryNvidia => "victory-nvidia",
            ManagedRuntime::ReVictory => "revictory",
            ManagedRuntime::VictoryXmem => "victory-xmem",
            ManagedRuntime::FoxHound => "foxhound",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id.trim() {
            "darner" => Some(ManagedRuntime::Darner),
            "larp" => Some(ManagedRuntime::Larp),
            "larp-amd" => Some(ManagedRuntime::LarpAmd),
            "victory-nvidia" => Some(ManagedRuntime::VictoryNvidia),
            "revictory" => Some(ManagedRuntime::ReVictory),
            "victory-xmem" => Some(ManagedRuntime::VictoryXmem),
            "foxhound" => Some(ManagedRuntime::FoxHound),
            _ => None,
        }
    }

    pub const fn spec(self) -> &'static RuntimeSpec {
        match self {
            ManagedRuntime::Darner => &SPEC_DARNER,
            ManagedRuntime::Larp => &SPEC_LARP,
            ManagedRuntime::LarpAmd => &SPEC_LARP_AMD,
            ManagedRuntime::VictoryNvidia => &SPEC_VICTORY_NVIDIA,
            ManagedRuntime::ReVictory => &SPEC_REVICTORY,
            ManagedRuntime::VictoryXmem => &SPEC_VICTORY_XMEM,
            ManagedRuntime::FoxHound => &SPEC_FOXHOUND,
        }
    }

    pub const fn display_name(self) -> &'static str {
        self.spec().display_name
    }

    /// The one-line description shown in the runtime picker, in the launcher's language.
    pub fn short_desc(self) -> String {
        match self {
            ManagedRuntime::Darner => tr!("native.runtime.descDarner"),
            ManagedRuntime::Larp => tr!("native.runtime.descLarp"),
            ManagedRuntime::LarpAmd => tr!("native.runtime.descLarpAmd"),
            ManagedRuntime::VictoryNvidia => tr!("native.runtime.descVictoryNvidia"),
            ManagedRuntime::ReVictory => tr!("native.runtime.descReVictory"),
            ManagedRuntime::VictoryXmem => tr!("native.runtime.descVictoryXmem"),
            ManagedRuntime::FoxHound => tr!("native.runtime.descFoxHound"),
        }
    }

    /// Executable path under `program_dir` for this managed runtime.
    pub fn exe_path(self, program_dir: &Path) -> PathBuf {
        program_dir.join(self.spec().exe_rel_path)
    }

    /// Sidecar version file path under `program_dir`.
    pub fn version_file(self, program_dir: &Path) -> PathBuf {
        program_dir.join(self.spec().version_rel_path)
    }

    /// Disk cache path for releases of this runtime.
    pub fn releases_cache_file(self, program_dir: &Path) -> PathBuf {
        program_dir.join(self.spec().releases_cache_rel_path)
    }
}

/// How upstream releases package this runtime on `viper-mods.com`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetFormat {
    /// A single Windows `.exe` asset.
    SingleExe {
        default_asset_name: &'static str,
    },
    /// A `.zip` archive extracted into `install_dir`, preserving user files across updates.
    ZipArchive {
        default_asset_name: &'static str,
        install_dir: &'static str,
        preserve_files: &'static [&'static str],
    },
}

impl AssetFormat {
    pub const fn default_asset_name(self) -> &'static str {
        match self {
            AssetFormat::SingleExe { default_asset_name } => default_asset_name,
            AssetFormat::ZipArchive {
                default_asset_name, ..
            } => default_asset_name,
        }
    }
}

/// Runtime-specific launch and tuning behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchStyle {
    /// Darner (supersedes VIctory-NVIDIA): `play` subcommand + NVIDIA `tuned::apply`.
    Darner,
    /// Legacy `VIctory-NVIDIA`: `play` subcommand + NVIDIA `tuned::apply`.
    VictoryNvidia,
    /// `ReVIctory`: `run <exe> --execute` + AMD defaults (no NVIDIA `tuned::apply`).
    ReVictory,
    /// `VIctory-xmem` (experimental): `run <exe> --execute` (no NVIDIA `tuned::apply`).
    VictoryXmem,
    /// `FoxHound`: automatic `profile.toml` `[image].blake3` adaptation.
    FoxHound,
    /// `LARP` (larpcity/larp): `run <exe> --execute` + `LARP_*` env vars.
    Larp,
    /// `LARP (AMD)` (iceboerg00/larp-amd): `run <exe> --execute` + `LARP_*` env vars.
    LarpAmd,
}

/// Static descriptor for a VIper-managed runtime (hosted exclusively on `viper-mods.com`).
pub struct RuntimeSpec {
    pub kind: ManagedRuntime,
    pub id: &'static str,
    pub site_slug: &'static str,
    pub display_name: &'static str,
    // The one-line description is `ManagedRuntime::short_desc` (translated).
    pub legacy: bool,
    pub experimental: bool,
    pub exe_rel_path: &'static str,
    pub version_rel_path: &'static str,
    pub releases_cache_rel_path: &'static str,
    pub asset: AssetFormat,
    pub launch_style: LaunchStyle,
    pub supports_shader_tools: bool,
}

impl RuntimeSpec {
    pub fn latest_pointer_url(&self) -> String {
        format!("{SITE_RELEASES_BASE}/{}/latest.toml", self.site_slug)
    }

    pub fn releases_index_url(&self) -> String {
        format!("{SITE_RELEASES_BASE}/{}/releases.json", self.site_slug)
    }

    pub fn asset_download_url(&self, tag: &str, asset_name: &str) -> String {
        format!("{SITE_RELEASES_BASE}/{}/{tag}/{asset_name}", self.site_slug)
    }
}

static SPEC_DARNER: RuntimeSpec = RuntimeSpec {
    kind: ManagedRuntime::Darner,
    id: "darner",
    site_slug: "darner",
    display_name: "Darner",
    legacy: false,
    experimental: false,
    exe_rel_path: "viper-darner.exe",
    version_rel_path: "viper-darner.version",
    releases_cache_rel_path: ".viper-darner-releases.json",
    asset: AssetFormat::SingleExe {
        default_asset_name: "darner.exe",
    },
    launch_style: LaunchStyle::Darner,
    supports_shader_tools: true,
};

static SPEC_LARP: RuntimeSpec = RuntimeSpec {
    kind: ManagedRuntime::Larp,
    id: "larp",
    site_slug: "larp",
    display_name: "LARP",
    legacy: false,
    experimental: false,
    exe_rel_path: "runtimes/larp/Larp/bin/larp.exe",
    version_rel_path: "runtimes/larp/.version",
    releases_cache_rel_path: ".viper-larp-releases.json",
    asset: AssetFormat::ZipArchive {
        default_asset_name: "larp-v1.2.3-windows-FULL.zip",
        install_dir: "runtimes/larp",
        preserve_files: &["options.ini", "controls.ini", "bindings.ini", "game-dir.txt"],
    },
    launch_style: LaunchStyle::Larp,
    supports_shader_tools: false,
};

static SPEC_LARP_AMD: RuntimeSpec = RuntimeSpec {
    kind: ManagedRuntime::LarpAmd,
    id: "larp-amd",
    site_slug: "larp-amd",
    display_name: "LARP (AMD)",
    legacy: false,
    experimental: false,
    exe_rel_path: "runtimes/larp-amd/bin/larp.exe",
    version_rel_path: "runtimes/larp-amd/.version",
    releases_cache_rel_path: ".viper-larp-amd-releases.json",
    asset: AssetFormat::ZipArchive {
        default_asset_name: "larp-amd-fix-4.5.1.zip",
        install_dir: "runtimes/larp-amd",
        preserve_files: &["options.ini", "controls.ini", "bindings.ini", "game-dir.txt"],
    },
    launch_style: LaunchStyle::LarpAmd,
    supports_shader_tools: false,
};

static SPEC_VICTORY_NVIDIA: RuntimeSpec = RuntimeSpec {
    kind: ManagedRuntime::VictoryNvidia,
    id: "victory-nvidia",
    site_slug: "victory",
    display_name: "VIctory-NVIDIA (Legacy)",
    legacy: true,
    experimental: false,
    exe_rel_path: "viper-victory.exe",
    version_rel_path: "viper-victory.version",
    releases_cache_rel_path: ".viper-victory-releases.json",
    asset: AssetFormat::SingleExe {
        default_asset_name: "victory.exe",
    },
    launch_style: LaunchStyle::VictoryNvidia,
    supports_shader_tools: true,
};

static SPEC_REVICTORY: RuntimeSpec = RuntimeSpec {
    kind: ManagedRuntime::ReVictory,
    id: "revictory",
    site_slug: "revictory",
    display_name: "ReVIctory (AMD)",
    legacy: false,
    experimental: false,
    exe_rel_path: "viper-revictory.exe",
    version_rel_path: "viper-revictory.version",
    releases_cache_rel_path: ".viper-revictory-releases.json",
    asset: AssetFormat::SingleExe {
        default_asset_name: "victory.exe",
    },
    launch_style: LaunchStyle::ReVictory,
    supports_shader_tools: true,
};

static SPEC_VICTORY_XMEM: RuntimeSpec = RuntimeSpec {
    kind: ManagedRuntime::VictoryXmem,
    id: "victory-xmem",
    site_slug: "victory-xmem",
    display_name: "VIctory-xmem",
    legacy: false,
    experimental: true,
    exe_rel_path: "viper-victory-xmem.exe",
    version_rel_path: "viper-victory-xmem.version",
    releases_cache_rel_path: ".viper-victory-xmem-releases.json",
    asset: AssetFormat::SingleExe {
        default_asset_name: "victory.exe",
    },
    launch_style: LaunchStyle::VictoryXmem,
    supports_shader_tools: true,
};

static SPEC_FOXHOUND: RuntimeSpec = RuntimeSpec {
    kind: ManagedRuntime::FoxHound,
    id: "foxhound",
    site_slug: "foxhound",
    display_name: "FoxHound",
    legacy: false,
    experimental: false,
    exe_rel_path: "runtimes/foxhound/victory.exe",
    version_rel_path: "runtimes/foxhound/.version",
    releases_cache_rel_path: ".viper-foxhound-releases.json",
    asset: AssetFormat::ZipArchive {
        default_asset_name: "foxhound-windows-x64.zip",
        install_dir: "runtimes/foxhound",
        preserve_files: &["profile.toml", "bcpack-tables.bin", "pipelines.bin"],
    },
    launch_style: LaunchStyle::FoxHound,
    supports_shader_tools: false,
};

/// Parsed high-level user runtime selection from `.viper-update-state.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeSelection {
    /// Automatic GPU/system-based selection (default).
    Auto,
    /// Explicit managed runtime, optionally pinned to a specific release tag.
    Managed {
        runtime: ManagedRuntime,
        pinned_tag: Option<String>,
    },
    /// User-added external VIctory exe or custom command (from `[[runtimes]]`).
    Saved(String),
}

impl RuntimeSelection {
    /// Parses a persisted `selected_runtime` string (including legacy `"victory-release:<tag>"`).
    pub fn parse(id: Option<&str>) -> Self {
        let Some(raw) = id.map(str::trim).filter(|s| !s.is_empty()) else {
            return RuntimeSelection::Auto;
        };
        if raw == viper_patch::update::AUTO_RUNTIME_ID {
            return RuntimeSelection::Auto;
        }
        if let Some((slug, tag)) = viper_patch::update::parse_managed_runtime_id(raw) {
            if let Some(runtime) = ManagedRuntime::from_id(slug) {
                return RuntimeSelection::Managed {
                    runtime,
                    pinned_tag: tag.map(str::to_owned),
                };
            }
        }
        if let Some(tag) = viper_patch::update::parse_victory_release_id(raw) {
            return RuntimeSelection::Managed {
                runtime: ManagedRuntime::VictoryNvidia,
                pinned_tag: Some(tag.to_owned()),
            };
        }
        RuntimeSelection::Saved(raw.to_owned())
    }

    /// Formats the persisted string id (`None` for `Auto`).
    pub fn to_id(&self) -> Option<String> {
        match self {
            RuntimeSelection::Auto => None,
            RuntimeSelection::Managed {
                runtime,
                pinned_tag: None,
            } => Some(format!(
                "{}{}",
                viper_patch::update::MANAGED_RUNTIME_PREFIX,
                runtime.id()
            )),
            RuntimeSelection::Managed {
                runtime,
                pinned_tag: Some(tag),
            } => Some(format!(
                "{}{}:{tag}",
                viper_patch::update::MANAGED_RUNTIME_PREFIX,
                runtime.id()
            )),
            RuntimeSelection::Saved(id) => Some(id.clone()),
        }
    }

    /// Resolves `Auto` using `recommended`, returning the active managed runtime and optional tag
    /// (or `None` when a `Saved` external/custom runtime is selected).
    pub fn resolve_managed(
        &self,
        recommended: ManagedRuntime,
    ) -> Option<(ManagedRuntime, Option<&str>)> {
        match self {
            RuntimeSelection::Auto => Some((recommended, None)),
            RuntimeSelection::Managed {
                runtime,
                pinned_tag,
            } => Some((*runtime, pinned_tag.as_deref())),
            RuntimeSelection::Saved(_) => None,
        }
    }
}

/// Applies ReVIctory's default AMD performance/streaming env vars without overriding any variable
/// the user already configured in their environment.
pub fn apply_revictory_defaults(cmd: &mut std::process::Command, perf_mode: bool) {
    const DEFAULTS: &[(&str, &str)] = &[
        ("VICTORY_NVIDIA", "0"),
        ("VICTORY_RT_PRESET", "nort"),
    ];
    for &(k, v) in DEFAULTS {
        if std::env::var_os(k).is_none() {
            cmd.env(k, v);
        }
    }
    if perf_mode && std::env::var_os("VICTORY_FRAME_INTERVAL_MS").is_none() {
        cmd.env("VICTORY_FRAME_INTERVAL_MS", "33.333");
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn serialized_names_are_the_ids_the_ui_uses() {
        for r in ManagedRuntime::ALL {
            assert_eq!(serde_json::to_value(r).unwrap(), serde_json::Value::String(r.id().into()), "{r:?}");
            assert_eq!(serde_json::from_value::<ManagedRuntime>(serde_json::Value::String(r.id().into())).unwrap(), r);
        }
        assert_eq!(serde_json::from_str::<ManagedRuntime>("\"re-victory\"").unwrap(), ManagedRuntime::ReVictory);
    }

    use super::*;

    #[test]
    fn parses_auto_managed_legacy_and_saved_selections() {
        assert_eq!(RuntimeSelection::parse(None), RuntimeSelection::Auto);
        assert_eq!(RuntimeSelection::parse(Some("")), RuntimeSelection::Auto);
        assert_eq!(RuntimeSelection::parse(Some("auto")), RuntimeSelection::Auto);

        assert_eq!(
            RuntimeSelection::parse(Some("managed:darner")),
            RuntimeSelection::Managed {
                runtime: ManagedRuntime::Darner,
                pinned_tag: None,
            }
        );
        assert_eq!(
            RuntimeSelection::parse(Some("managed:darner:v2026.12.01.02")),
            RuntimeSelection::Managed {
                runtime: ManagedRuntime::Darner,
                pinned_tag: Some("v2026.12.01.02".into()),
            }
        );
        assert_eq!(
            RuntimeSelection::parse(Some("managed:revictory:v0.2.0")),
            RuntimeSelection::Managed {
                runtime: ManagedRuntime::ReVictory,
                pinned_tag: Some("v0.2.0".into()),
            }
        );
        assert_eq!(
            RuntimeSelection::parse(Some("managed:larp:v1.2.3")),
            RuntimeSelection::Managed {
                runtime: ManagedRuntime::Larp,
                pinned_tag: Some("v1.2.3".into()),
            }
        );
        assert_eq!(
            RuntimeSelection::parse(Some("managed:larp-amd:v2026.12.06-amd-4.5.1")),
            RuntimeSelection::Managed {
                runtime: ManagedRuntime::LarpAmd,
                pinned_tag: Some("v2026.12.06-amd-4.5.1".into()),
            }
        );
        // Legacy victory-release:<tag> maps to VictoryNvidia pinned tag.
        assert_eq!(
            RuntimeSelection::parse(Some("victory-release:v2026.11.28.03")),
            RuntimeSelection::Managed {
                runtime: ManagedRuntime::VictoryNvidia,
                pinned_tag: Some("v2026.11.28.03".into()),
            }
        );
        assert_eq!(
            RuntimeSelection::parse(Some("my-xmem")),
            RuntimeSelection::Saved("my-xmem".into())
        );
    }

    #[test]
    fn all_managed_runtime_urls_point_only_to_viper_mods() {
        for rt in ManagedRuntime::ALL {
            let spec = rt.spec();
            assert!(spec.latest_pointer_url().starts_with("https://viper-mods.com/releases/"));
            assert!(spec.releases_index_url().starts_with("https://viper-mods.com/releases/"));
            assert!(spec
                .asset_download_url("v1", spec.asset.default_asset_name())
                .starts_with("https://viper-mods.com/releases/"));
        }
    }
}
