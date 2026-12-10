//! Pure-Rust hardware-to-runtime auto-detection heuristics (cross-platform, unit-tested).

#![cfg_attr(not(windows), allow(dead_code))]

use crate::runtime::ManagedRuntime;

pub const VENDOR_NVIDIA: u32 = 0x10DE;
pub const VENDOR_AMD: u32 = 0x1002;
pub const VENDOR_INTEL: u32 = 0x8086;

/// A hardware graphics adapter reported by DXGI (software adapters excluded).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuAdapter {
    pub name: String,
    pub vendor_id: u32,
    pub device_id: u32,
    pub dedicated_vram_mb: u64,
    pub is_dxgi_primary: bool,
}

/// Hardware and OS signals used to recommend the best default runtime.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SystemProfile {
    pub adapters: Vec<GpuAdapter>,
    pub total_ram_gb: Option<u64>,
    pub avail_commit_gb: Option<u64>,
    pub is_wine_or_proton: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Confidence {
    High,
    Fallback,
}

/// Auto-detected runtime recommendation surfaced in the launcher UI and used for `Auto`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeRecommendation {
    pub runtime: ManagedRuntime,
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    pub confidence: Confidence,
    pub detected_gpu: Option<String>,
    pub detected_vendor: Option<&'static str>,
    pub detected_vram_gb: Option<u64>,
    pub is_wine_or_proton: bool,
}

fn vendor_label(vendor_id: u32) -> &'static str {
    match vendor_id {
        VENDOR_NVIDIA => "NVIDIA",
        VENDOR_AMD => "AMD",
        VENDOR_INTEL => "Intel",
        _ => "Unknown",
    }
}

/// Selects the discrete/highest-VRAM hardware GPU (tie-breaking on earliest DXGI index), matching
/// `system::ensure_high_performance_gpu`'s selection on hybrid-GPU laptops.
pub fn primary_gpu(adapters: &[GpuAdapter]) -> Option<&GpuAdapter> {
    adapters
        .iter()
        .enumerate()
        .max_by(|(ia, a), (ib, b)| {
            a.dedicated_vram_mb
                .cmp(&b.dedicated_vram_mb)
                .then_with(|| ib.cmp(ia))
        })
        .map(|(_, a)| a)
}

/// Recommends the best default [`ManagedRuntime`] for `profile`.
pub fn recommend_runtime(profile: &SystemProfile) -> RuntimeRecommendation {
    let gpu = primary_gpu(&profile.adapters);
    let detected_gpu = gpu.map(|g| g.name.clone());
    let detected_vendor = gpu.map(|g| vendor_label(g.vendor_id));
    let detected_vram_gb = gpu
        .filter(|g| g.dedicated_vram_mb > 0)
        .map(|g| (g.dedicated_vram_mb + 512) / 1024);

    match gpu {
        Some(g) if g.vendor_id == VENDOR_AMD => {
            let suffix = if profile.is_wine_or_proton {
                " (Wine/Proton)"
            } else {
                ""
            };
            let hint = profile.is_wine_or_proton.then(|| {
                "Linux + AMD detected: if you built lobomfz/VIctory-xmem locally, you can also \
                 select its victory.exe via \"+ Add custom VIctory exe\"."
                    .to_string()
            });
            RuntimeRecommendation {
                runtime: ManagedRuntime::ReVictory,
                reason: format!(
                    "AMD {}{suffix} detected — ReVIctory is built for AMD GPUs",
                    g.name
                ),
                hint,
                confidence: Confidence::High,
                detected_gpu,
                detected_vendor,
                detected_vram_gb,
                is_wine_or_proton: profile.is_wine_or_proton,
            }
        }
        Some(g) if g.vendor_id == VENDOR_NVIDIA => RuntimeRecommendation {
            runtime: ManagedRuntime::Darner,
            reason: format!(
                "NVIDIA {} detected — Darner supersedes VIctory-NVIDIA with RTX & DLSS tuning",
                g.name
            ),
            hint: None,
            confidence: Confidence::High,
            detected_gpu,
            detected_vendor,
            detected_vram_gb,
            is_wine_or_proton: profile.is_wine_or_proton,
        },
        Some(g) if g.vendor_id == VENDOR_INTEL => RuntimeRecommendation {
            runtime: ManagedRuntime::Darner,
            reason: format!(
                "Intel {} detected — defaulting to Darner (try ReVIctory or FoxHound if needed)",
                g.name
            ),
            hint: None,
            confidence: Confidence::Fallback,
            detected_gpu,
            detected_vendor,
            detected_vram_gb,
            is_wine_or_proton: profile.is_wine_or_proton,
        },
        Some(g) => RuntimeRecommendation {
            runtime: ManagedRuntime::Darner,
            reason: format!(
                "{} detected — defaulting to Darner",
                g.name
            ),
            hint: None,
            confidence: Confidence::Fallback,
            detected_gpu,
            detected_vendor,
            detected_vram_gb,
            is_wine_or_proton: profile.is_wine_or_proton,
        },
        None => RuntimeRecommendation {
            runtime: ManagedRuntime::Darner,
            reason: "No dedicated GPU detected — defaulting to Darner".to_string(),
            hint: None,
            confidence: Confidence::Fallback,
            detected_gpu: None,
            detected_vendor: None,
            detected_vram_gb: None,
            is_wine_or_proton: profile.is_wine_or_proton,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gpu(name: &str, vendor_id: u32, vram_mb: u64, primary: bool) -> GpuAdapter {
        GpuAdapter {
            name: name.to_string(),
            vendor_id,
            device_id: 0,
            dedicated_vram_mb: vram_mb,
            is_dxgi_primary: primary,
        }
    }

    #[test]
    fn desktop_amd_rx_6900_xt_recommends_revictory() {
        let rec = recommend_runtime(&SystemProfile {
            adapters: vec![gpu("AMD Radeon RX 6900 XT", VENDOR_AMD, 16338, true)],
            total_ram_gb: Some(32),
            avail_commit_gb: Some(40),
            is_wine_or_proton: false,
        });
        assert_eq!(rec.runtime, ManagedRuntime::ReVictory);
        assert_eq!(rec.confidence, Confidence::High);
        assert_eq!(rec.detected_vendor, Some("AMD"));
        assert_eq!(rec.detected_vram_gb, Some(16));
        assert!(rec.hint.is_none());
    }

    #[test]
    fn linux_proton_amd_rx_7900_xt_recommends_revictory_with_xmem_hint() {
        let rec = recommend_runtime(&SystemProfile {
            adapters: vec![gpu("AMD Radeon RX 7900 XT", VENDOR_AMD, 20480, true)],
            total_ram_gb: Some(32),
            avail_commit_gb: Some(48),
            is_wine_or_proton: true,
        });
        assert_eq!(rec.runtime, ManagedRuntime::ReVictory);
        assert_eq!(rec.confidence, Confidence::High);
        assert!(rec.is_wine_or_proton);
        assert!(rec.hint.as_deref().is_some_and(|h| h.contains("VIctory-xmem")));
    }

    #[test]
    fn hybrid_optimus_laptop_picks_discrete_nvidia_over_intel_igpu() {
        let rec = recommend_runtime(&SystemProfile {
            adapters: vec![
                gpu("Intel(R) UHD Graphics", VENDOR_INTEL, 128, true),
                gpu("NVIDIA GeForce RTX 4060 Laptop GPU", VENDOR_NVIDIA, 8192, false),
            ],
            total_ram_gb: Some(16),
            avail_commit_gb: Some(36),
            is_wine_or_proton: false,
        });
        assert_eq!(rec.runtime, ManagedRuntime::Darner);
        assert_eq!(rec.confidence, Confidence::High);
        assert_eq!(rec.detected_vendor, Some("NVIDIA"));
        assert_eq!(rec.detected_vram_gb, Some(8));
    }

    #[test]
    fn hybrid_amd_igpu_with_nvidia_dgpu_picks_nvidia() {
        let rec = recommend_runtime(&SystemProfile {
            adapters: vec![
                gpu("AMD Radeon(TM) Graphics", VENDOR_AMD, 512, true),
                gpu("NVIDIA GeForce RTX 4070", VENDOR_NVIDIA, 12288, false),
            ],
            total_ram_gb: Some(32),
            avail_commit_gb: Some(48),
            is_wine_or_proton: false,
        });
        assert_eq!(rec.runtime, ManagedRuntime::Darner);
        assert_eq!(rec.confidence, Confidence::High);
        assert_eq!(rec.detected_vendor, Some("NVIDIA"));
    }

    #[test]
    fn intel_arc_and_empty_adapters_fallback_to_darner() {
        let intel = recommend_runtime(&SystemProfile {
            adapters: vec![gpu("Intel(R) Arc(TM) A770 Graphics", VENDOR_INTEL, 16384, true)],
            ..Default::default()
        });
        assert_eq!(intel.runtime, ManagedRuntime::Darner);
        assert_eq!(intel.confidence, Confidence::Fallback);

        let empty = recommend_runtime(&SystemProfile::default());
        assert_eq!(empty.runtime, ManagedRuntime::Darner);
        assert_eq!(empty.confidence, Confidence::Fallback);
        assert!(empty.detected_gpu.is_none());
    }
}
