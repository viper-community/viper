//! Live GTA VI mission/objective marker discovery for Auto-Drive.
//!
//! Scans the game's verified `BLIP_POOL` directly via `BlipMgr` (`blip_from_id` + point/radius
//! provider vtables + layered style/modifier table), avoiding script-thread-locked `MAP::` natives
//! that can fault when invoked from VIper's input hook thread.
//!
//! Selection mirrors GTA V / FiveM / RAGE 9 priority rules:
//! 1. Never selects the player's manual purple waypoint (`BLIP_STYLE_WAYPOINT` or runtime
//!    `waypoint_blip_type`, nor any blip overlapping the active manual waypoint).
//! 2. Never selects hidden, locked, unavailable, undiscovered, for-sale, or dead blips.
//! 3. Filters out static map POIs (shops, clothes/gun/liquor/convenience stores, safehouses,
//!    garages, hotels, properties, docks, helipads, taxis, personal vehicles, companions,
//!    ambient activities) UNLESS an active mission/objective modifier is explicitly layered on top.
//! 4. Prioritizes GPS-routed and primary mission/objective markers (`BLIP_STYLE_OBJECTIVE`,
//!    `BLIP_MODIFIER_OBJECTIVE`, `BLIP_STYLE_MISSION_STORY`, `BLIP_STYLE_MISSION`,
//!    `BLIP_STYLE_MISSION_RADIUS`, race checkpoints, etc.) over secondary/side/enemy markers,
//!    keeping the currently tracked blip stable across ticks when still top-priority.

use alloc::vec::Vec;

use viper::hash::joaat;
use viper::{BlipType, Game, Vec3};

/// Distance within which a blip is treated as overlapping the manual purple waypoint.
const WAYPOINT_OVERLAP_M: f32 = 3.0;
/// Prefer mission markers further away than this so we don't lock onto an objective we're
/// already standing on top of when another active marker exists at the same priority.
const MIN_PREFERRED_DIST_M: f32 = 5.0;

/// Pure snapshot of a live map blip (decoupled from game memory for unit testing).
#[derive(Clone, Debug, PartialEq)]
pub struct BlipSnapshot {
    pub id: u32,
    pub type_hash: u32,
    pub styles: Vec<u32>,
    pub pos: Vec3,
    pub has_gps_route: bool,
}

/// Selected active mission marker ready for Auto-Drive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MissionMarker {
    pub id: u32,
    pub pos: Vec3,
    pub priority: u8,
    pub has_gps_route: bool,
    pub dist_m: f32,
}

// --- Verified live GTA VI 1.0.2.1 blip styles & modifiers (cross-checked against gta6_catalog.json) ---

/// Inactive / unavailable / dead modifiers — always excluded even on mission blips.
const EXCLUDED_MODIFIERS: &[u32] = &[
    joaat("BLIP_MODIFIER_HIDDEN"),       // 0xB946AEF0 (live)
    joaat("BLIP_MODIFIER_LOCKED"),       // 0x2B30E11F (live)
    joaat("BLIP_MODIFIER_UNAVAILABLE"),  // 0x42EC7C31 (live)
    joaat("BLIP_MODIFIER_UNDISCOVERED"), // 0x794450C7 (live)
    joaat("BLIP_MODIFIER_FOR_SALE"),     // 0xDAA61911 (live)
    joaat("BLIP_STYLE_DEAD"),            // 0x00E4B5B7 (live)
];

/// Static map POIs, player/friendly assets, and ambient markers. Rejected unless an explicit
/// active mission/objective modifier is layered on top in `styles`.
const STATIC_POI_BASES: &[u32] = &[
    // Verified live GTA VI 1.0.2.1 POIs
    joaat("BLIP_STYLE_STORE"),             // 0xFF09764C
    joaat("BLIP_STYLE_STORE_CLOTHES"),     // 0x6FE5414A
    joaat("BLIP_STYLE_STORE_CONVENIENCE"), // 0xE796A576
    joaat("BLIP_STYLE_STORE_GUN"),         // 0x4D195BB9
    joaat("BLIP_STYLE_STORE_LIQUOR"),      // 0x3E61F5C6
    joaat("BLIP_STYLE_SAFEHOUSE"),         // 0xFA79D23F
    joaat("BLIP_STYLE_GARAGE"),            // 0x138641C4
    joaat("BLIP_STYLE_HOTEL"),             // 0x065960E2
    joaat("BLIP_STYLE_PROPERTY"),          // 0xC601B611
    joaat("BLIP_STYLE_DOCK"),              // 0xE464244C
    joaat("BLIP_STYLE_HELIPAD"),           // 0x4DDEA096
    joaat("BLIP_STYLE_TAXI"),              // 0xAD487746
    joaat("BLIP_STYLE_PERSONAL_VEHICLE"),  // 0xD5287ECC
    joaat("BLIP_STYLE_COMPANION"),         // 0x19365607
    joaat("BLIP_STYLE_BUDDY"),             // 0x811F9939
    joaat("BLIP_STYLE_CAR"),               // 0xAC6A6B7B
    joaat("BLIP_STYLE_COP"),               // 0xA0ED772A
    joaat("BLIP_STYLE_COLLECTIBLE"),       // 0xDE4F6F5C
    joaat("BLIP_STYLE_LOCATION"),          // 0xE4229E31
    joaat("BLIP_STYLE_ACTIVITY"),          // 0xC277C3A0
    joaat("BLIP_STYLE_FRIENDLY"),          // 0xFAAB68A9
    joaat("BLIP_STYLE_NEUTRAL"),           // 0x97B6F06C
    joaat("BLIP_STYLE_RADIUS"),            // 0xB38A23C0
    joaat("BLIP_STYLE_RADIUS_OUTLINE"),    // 0x37EB4BBD
    joaat("BLIP_STYLE_AREA"),              // 0x4A60B7C0
    joaat("BLIP_STYLE_AREA_BOUNDS"),       // 0xEEF34897
    joaat("BLIP_STYLE_OBJECT"),            // 0xFCF79604
    joaat("BLIP_STYLE_DEBUG_RED"),         // 0x66C728B8
    joaat("BLIP_STYLE_DEBUG_GREEN"),       // 0xA68C5F42
    joaat("BLIP_STYLE_DEBUG_BLUE"),        // 0x29BD62ED
    joaat("BLIP_STYLE_DEBUG_PINK"),        // 0x9A7FB0BF
    // Classic GTA / RAGE POI style aliases
    joaat("BLIP_STYLE_SHOP"),
    joaat("BLIP_STYLE_BARBER"),
    joaat("BLIP_STYLE_CLOTHES"),
    joaat("BLIP_STYLE_CLOTHING"),
    joaat("BLIP_STYLE_GUNSMITH"),
    joaat("BLIP_STYLE_AMMUNATION"),
    joaat("BLIP_STYLE_HOME"),
    joaat("BLIP_STYLE_MODSHOP"),
    joaat("BLIP_STYLE_CARWASH"),
    joaat("BLIP_STYLE_PAWNSHOP"),
];

/// Tier 5: Primary active mission objectives & story/heist mission markers.
/// Matching in `type_hash` OR layered `styles` promotes even a POI-based blip (e.g. a mission
/// directing the player to a specific store or safehouse).
const PRIMARY_OBJECTIVE_STYLES: &[u32] = &[
    BlipType::OBJECTIVE.0,                 // 0x1857A152 BLIP_STYLE_OBJECTIVE (live)
    joaat("BLIP_MODIFIER_OBJECTIVE"),      // 0xE80A86F4 (live)
    joaat("BLIP_STYLE_MISSION_STORY"),     // 0x3D8F4328 (live)
    joaat("BLIP_MODIFIER_MISSION_STORY"),  // 0x0A91E81E (live)
    joaat("BLIP_STYLE_MISSION_HEIST"),     // 0x089CB307 (live)
    joaat("BLIP_STYLE_MISSION_OBJECTIVE"),
    joaat("BLIP_STYLE_STORY_MISSION"),
    joaat("BLIP_STYLE_MAIN_MISSION"),
];

/// Tier 4: Active mission destinations, mission areas/radii, race checkpoints & primary radar objectives.
const MISSION_DESTINATION_STYLES: &[u32] = &[
    joaat("BLIP_STYLE_MISSION"),             // 0x63B83205 (live)
    joaat("BLIP_MODIFIER_MISSION"),          // 0x847B687A (live)
    joaat("BLIP_STYLE_MISSION_RADIUS"),      // 0xA305B416 (live)
    joaat("BLIP_STYLE_RACE_CHECKPOINT"),     // 0x23D3CF94 (live)
    joaat("BLIP_STYLE_RACE_FINISH"),         // 0xEF260B80 (live)
    joaat("BLIP_STYLE_RADAR_PRIMARY"),       // 0x7465064F (live)
    joaat("BLIP_MODIFIER_ENEMY_OBJECTIVE"),  // 0x76F4E8FE (live)
    joaat("BLIP_MODIFIER_NEUTRAL_OBJECTIVE"),// 0x3D9C88B0 (live)
    joaat("BLIP_STYLE_MISSION_TRIGGER"),
    joaat("BLIP_STYLE_MISSION_START"),
    joaat("BLIP_STYLE_MISSION_AREA"),
    joaat("BLIP_STYLE_MISSION_GIVER"),
];

/// Tier 3: Secondary objectives, side missions, and active destination/delivery checkpoints.
const SECONDARY_OBJECTIVE_STYLES: &[u32] = &[
    joaat("BLIP_STYLE_OBJECTIVE_SECONDARY"),    // 0x25C1C0DD (live)
    joaat("BLIP_MODIFIER_OBJECTIVE_SECONDARY"), // 0xE8A66F3B (live)
    joaat("BLIP_STYLE_MISSION_SIDE"),           // 0x7D01D3FB (live)
    joaat("BLIP_MODIFIER_MISSION_SIDE"),        // 0xC45132D4 (live)
    joaat("BLIP_STYLE_RADAR_SECONDARY"),        // 0xDC7160C3 (live)
    joaat("BLIP_STYLE_RADIUS_FLASH"),           // 0x4B140430 (live)
    joaat("BLIP_STYLE_CHECKPOINT"),
    joaat("BLIP_STYLE_DESTINATION"),
    joaat("BLIP_STYLE_DELIVERY"),
];

/// Tier 3 (non-POI only): Flashing/urgent markers that indicate an active alert/objective,
/// ignored when layered onto a static map POI without an explicit mission/objective modifier.
const URGENT_NON_POI_STYLES: &[u32] = &[
    BlipType::FLASH.0,                // 0x9C49F9FA BLIP_STYLE_WARNING_FLASH (live)
    joaat("BLIP_MODIFIER_URGENT"),    // 0xFD364272 (live)
    joaat("BLIP_MODIFIER_FLASH_FOREVER"), // 0xC1DBF36F (live)
];

/// Tier 2 (non-POI only): Mission pickups, hostile targets, and scripted yellow markers.
const TACTICAL_OBJECTIVE_STYLES: &[u32] = &[
    joaat("BLIP_STYLE_PICKUP"),       // 0xEC972124 (live)
    BlipType::ENEMY.0,                // 0x318C617C BLIP_STYLE_ENEMY (live)
    joaat("BLIP_MODIFIER_ENEMY"),     // 0x382616F3 (live)
    BlipType::YELLOW.0,               // 0xA0F3C9B8 BLIP_STYLE_DEBUG_YELLOW (live)
];

/// Emphasis modifiers that boost a mission blip within its tier (active radar-edge / pulsing).
const ACTIVE_EMPHASIS_MODIFIERS: &[u32] = &[
    joaat("BLIP_MODIFIER_RADAR_EDGE_ALWAYS"), // 0x32850803 (live)
    joaat("BLIP_MODIFIER_URGENT"),            // 0xFD364272 (live)
    joaat("BLIP_MODIFIER_FLASH_FOREVER"),     // 0xC1DBF36F (live)
    BlipType::FLASH.0,                        // 0x9C49F9FA (live)
];

#[inline]
fn matches_any(type_hash: u32, styles: &[u32], list: &[u32]) -> bool {
    list.contains(&type_hash) || styles.iter().any(|h| list.contains(h))
}

/// Classifies a blip's mission-marker priority (`Some(priority)` higher = better, `None` = ignore).
pub fn classify_blip_priority(
    type_hash: u32,
    styles: &[u32],
    waypoint_hash: u32,
    has_gps_route: bool,
) -> Option<u8> {
    if type_hash == 0 {
        return None;
    }
    // Never treat the player's manual purple waypoint as a mission marker.
    if type_hash == BlipType::WAYPOINT.0
        || (waypoint_hash != 0 && type_hash == waypoint_hash)
        || styles.contains(&BlipType::WAYPOINT.0)
        || (waypoint_hash != 0 && styles.contains(&waypoint_hash))
    {
        return None;
    }
    // Never drive to hidden, locked, unavailable, undiscovered, for-sale, or dead blips.
    if matches_any(type_hash, styles, EXCLUDED_MODIFIERS) {
        return None;
    }

    let static_poi = STATIC_POI_BASES.contains(&type_hash);

    let tier: u8 = if matches_any(type_hash, styles, PRIMARY_OBJECTIVE_STYLES) {
        5
    } else if matches_any(type_hash, styles, MISSION_DESTINATION_STYLES) {
        4
    } else if matches_any(type_hash, styles, SECONDARY_OBJECTIVE_STYLES) {
        3
    } else if !static_poi && matches_any(type_hash, styles, URGENT_NON_POI_STYLES) {
        3
    } else if !static_poi && matches_any(type_hash, styles, TACTICAL_OBJECTIVE_STYLES) {
        2
    } else {
        return None;
    };

    let route_boost = u8::from(has_gps_route) * 20;
    let emphasis_boost = u8::from(styles.iter().any(|h| ACTIVE_EMPHASIS_MODIFIERS.contains(h))) * 4;
    Some(tier * 10 + route_boost + emphasis_boost)
}

#[inline]
fn flat_dist(a: Vec3, b: Vec3) -> f32 {
    Vec3::new(a.x, a.y, 0.0).distance(Vec3::new(b.x, b.y, 0.0))
}

/// Picks the best active mission marker from a set of live blip snapshots.
///
/// - Rejects invalid/origin coords, player waypoint blips, overlapping manual waypoint coords,
///   and static map POIs.
/// - Prefers GPS-routed and highest-priority mission objectives.
/// - Preserves `preferred_id` while it remains live at top priority so Auto-Drive never
///   oscillates between two equal-tier mission blips mid-drive.
pub fn select_best_mission_marker(
    blips: &[BlipSnapshot],
    here: Vec3,
    manual_waypoint: Option<(f32, f32)>,
    waypoint_hash: u32,
    preferred_id: Option<u32>,
) -> Option<MissionMarker> {
    let mut candidates: Vec<MissionMarker> = Vec::new();
    for b in blips {
        if !b.pos.is_finite() || (b.pos.x == 0.0 && b.pos.y == 0.0) {
            continue;
        }
        if let Some((wx, wy)) = manual_waypoint {
            if flat_dist(b.pos, Vec3::new(wx, wy, 0.0)) <= WAYPOINT_OVERLAP_M {
                continue;
            }
        }
        let Some(priority) = classify_blip_priority(b.type_hash, &b.styles, waypoint_hash, b.has_gps_route) else {
            continue;
        };
        candidates.push(MissionMarker {
            id: b.id,
            pos: b.pos,
            priority,
            has_gps_route: b.has_gps_route,
            dist_m: flat_dist(here, b.pos),
        });
    }

    if candidates.is_empty() {
        return None;
    }

    let max_priority = candidates.iter().map(|c| c.priority).max().unwrap_or(0);

    // Keep tracking our current mission blip while it stays at top priority (prevents mid-drive
    // flip-flopping when passing closer to a second equal-tier marker).
    if let Some(pref) = preferred_id {
        if let Some(&kept) = candidates
            .iter()
            .find(|c| c.id == pref && c.priority >= max_priority)
        {
            return Some(kept);
        }
    }

    // Among top-priority markers, prefer ones we aren't already standing directly on top of,
    // breaking ties by nearest 2D distance.
    let top_far = candidates
        .iter()
        .filter(|c| c.priority == max_priority && c.dist_m > MIN_PREFERRED_DIST_M)
        .min_by(|a, b| a.dist_m.total_cmp(&b.dist_m));

    top_far
        .or_else(|| {
            candidates
                .iter()
                .filter(|c| c.priority == max_priority)
                .min_by(|a, b| a.dist_m.total_cmp(&b.dist_m))
        })
        .copied()
}

/// Reads all live point & radius blips directly from GTA VI's verified `BLIP_POOL`.
#[cfg(not(test))]
pub fn scan_live_blips() -> Vec<BlipSnapshot> {
    use viper::__private::rt::engine::{gameui, plausible, rd};
    use viper::__private::rt::layout::game::{self as g, blip, pool};
    use viper::__private::rt::link::game_addr;

    let mut out = Vec::new();
    // SAFETY: `BLIP_POOL` is pinned by `viper_layout::game::BLIP_POOL_READ`. Every candidate slot
    // pointer is verified live via `gameui::blip_from_id(id) == ptr` before reading fields, and
    // provider vtables are checked against pinned `BLIP_POINT_VTABLE` / `BLIP_RADIUS_VTABLE`.
    unsafe {
        let pool_ptr = rd::<usize>(game_addr(g::BLIP_POOL));
        if !plausible(pool_ptr) {
            return out;
        }
        let storage = rd::<usize>(pool_ptr + pool::STORAGE);
        let stride = rd::<u32>(pool_ptr + pool::STRIDE) as usize;
        let cap = rd::<u32>(pool_ptr + pool::CAPACITY) as usize;
        if !plausible(storage) || !(336..=4096).contains(&stride) || !(1..=8192).contains(&cap) {
            return out;
        }

        let point_vt = game_addr(g::BLIP_POINT_VTABLE);
        let radius_vt = game_addr(g::BLIP_RADIUS_VTABLE);
        let edge_always = joaat("BLIP_MODIFIER_RADAR_EDGE_ALWAYS");

        for i in 0..cap {
            let ptr = storage + stride * i;
            let id = rd::<u32>(ptr + blip::ID);
            if id == 0 || gameui::blip_from_id(id) != ptr {
                continue;
            }
            if rd::<u8>(ptr + blip::REMOVING) != 0 {
                continue;
            }
            let provider = rd::<usize>(ptr + blip::PROVIDER);
            if !plausible(provider) {
                continue;
            }
            let vt = rd::<usize>(provider);
            let raw_pos = if vt == point_vt {
                rd::<[f32; 4]>(provider + blip::POINT_POS)
            } else if vt == radius_vt {
                rd::<[f32; 4]>(provider + blip::RADIUS_CENTRE)
            } else {
                continue;
            };
            let pos = Vec3::new(raw_pos[0], raw_pos[1], raw_pos[2]);
            if !pos.is_finite() || (pos.x == 0.0 && pos.y == 0.0) {
                continue;
            }
            let type_hash = rd::<u32>(ptr + blip::TYPE);
            let styles = gameui::blip_styles(id);
            let has_gps_route = styles.contains(&edge_always);
            out.push(BlipSnapshot {
                id,
                type_hash,
                styles,
                pos,
                has_gps_route,
            });
        }
    }
    out
}

#[cfg(test)]
pub fn scan_live_blips() -> Vec<BlipSnapshot> {
    Vec::new()
}

/// Finds the best active mission marker in the live game world.
pub fn find_active_mission_marker(
    g: &Game<'_>,
    here: Vec3,
    preferred_id: Option<u32>,
) -> Option<MissionMarker> {
    let blips = scan_live_blips();
    let waypoint_hash = g.waypoint_blip_type().map(|t| t.0).unwrap_or(0);
    let manual_wp = g.waypoint();
    select_best_mission_marker(&blips, here, manual_wp, waypoint_hash, preferred_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn snap(id: u32, kind: &str, styles: &[&str], x: f32, y: f32, gps: bool) -> BlipSnapshot {
        BlipSnapshot {
            id,
            type_hash: joaat(kind),
            styles: styles.iter().map(|s| joaat(s)).collect(),
            pos: Vec3::new(x, y, 10.0),
            has_gps_route: gps,
        }
    }

    #[test]
    fn static_pois_and_manual_waypoint_are_rejected() {
        let wp_hash = BlipType::WAYPOINT.0;
        let blips = vec![
            snap(1, "BLIP_STYLE_WAYPOINT", &[], 100.0, 100.0, true),
            snap(2, "BLIP_STYLE_STORE", &[], 40.0, 0.0, false),
            snap(3, "BLIP_STYLE_STORE_CLOTHES", &["BLIP_STYLE_WARNING_FLASH"], 50.0, 0.0, false),
            snap(4, "BLIP_STYLE_STORE_GUN", &[], 60.0, 0.0, false),
            snap(5, "BLIP_STYLE_SAFEHOUSE", &[], 70.0, 0.0, false),
            snap(6, "BLIP_STYLE_GARAGE", &[], 80.0, 0.0, false),
            snap(7, "BLIP_STYLE_BARBER", &[], 90.0, 0.0, false),
            snap(8, "BLIP_STYLE_ACTIVITY", &[], 110.0, 0.0, false),
            snap(9, "BLIP_STYLE_PERSONAL_VEHICLE", &[], 20.0, 0.0, false),
            snap(10, "BLIP_STYLE_COMPANION", &[], 30.0, 0.0, false),
        ];
        assert_eq!(
            select_best_mission_marker(&blips, Vec3::ZERO, Some((100.0, 100.0)), wp_hash, None),
            None,
            "Auto-Drive must never mistake shops, safehouses, garages, activities, or player waypoint for a mission marker"
        );
    }

    #[test]
    fn hidden_locked_and_unavailable_mission_blips_are_rejected() {
        let blips = vec![
            snap(1, "BLIP_STYLE_MISSION_STORY", &["BLIP_MODIFIER_LOCKED"], 100.0, 0.0, false),
            snap(2, "BLIP_STYLE_OBJECTIVE", &["BLIP_MODIFIER_HIDDEN"], 120.0, 0.0, true),
            snap(3, "BLIP_STYLE_MISSION", &["BLIP_MODIFIER_UNAVAILABLE"], 140.0, 0.0, false),
        ];
        assert_eq!(
            select_best_mission_marker(&blips, Vec3::ZERO, None, BlipType::WAYPOINT.0, None),
            None
        );
    }

    #[test]
    fn prefers_gps_routed_and_primary_objective_over_closer_side_mission_or_shop() {
        let blips = vec![
            snap(1, "BLIP_STYLE_STORE_CLOTHES", &[], 25.0, 0.0, false),
            snap(2, "BLIP_STYLE_MISSION_SIDE", &[], 80.0, 0.0, false),
            snap(3, "BLIP_STYLE_MISSION", &[], 150.0, 0.0, false),
            snap(4, "BLIP_STYLE_OBJECTIVE", &["BLIP_MODIFIER_RADAR_EDGE_ALWAYS"], 450.0, 0.0, true),
        ];
        let picked = select_best_mission_marker(&blips, Vec3::ZERO, None, BlipType::WAYPOINT.0, None)
            .expect("should select primary GPS-routed objective");
        assert_eq!(picked.id, 4);
        assert!(picked.has_gps_route);
    }

    #[test]
    fn poi_with_layered_objective_modifier_is_accepted_as_mission_destination() {
        // e.g. a story mission tells the player "Go to the Gun Store" and layers BLIP_MODIFIER_OBJECTIVE.
        let blips = vec![
            snap(1, "BLIP_STYLE_STORE_CLOTHES", &[], 30.0, 0.0, false),
            snap(2, "BLIP_STYLE_STORE_GUN", &["BLIP_MODIFIER_OBJECTIVE"], 220.0, 50.0, false),
        ];
        let picked = select_best_mission_marker(&blips, Vec3::ZERO, None, BlipType::WAYPOINT.0, None)
            .expect("store layered with BLIP_MODIFIER_OBJECTIVE must be selected");
        assert_eq!(picked.id, 2);
    }

    #[test]
    fn blip_overlapping_manual_waypoint_is_excluded() {
        let blips = vec![
            snap(1, "BLIP_STYLE_OBJECTIVE", &[], 300.0, 400.0, false),
            snap(2, "BLIP_STYLE_MISSION_STORY", &[], 600.0, 400.0, false),
        ];
        let picked = select_best_mission_marker(
            &blips,
            Vec3::ZERO,
            Some((300.5, 400.5)),
            BlipType::WAYPOINT.0,
            None,
        )
        .expect("must skip blip sitting on manual waypoint and pick mission marker #2");
        assert_eq!(picked.id, 2);
    }

    #[test]
    fn preferred_id_prevents_mid_drive_oscillation_until_higher_tier_appears() {
        let blips = vec![
            snap(10, "BLIP_STYLE_MISSION", &[], 120.0, 0.0, false),
            snap(11, "BLIP_STYLE_MISSION", &[], 200.0, 0.0, false),
        ];
        // Tracking #11 stays locked onto #11 even when passing closer to equal-tier #10.
        let kept = select_best_mission_marker(&blips, Vec3::ZERO, None, BlipType::WAYPOINT.0, Some(11))
            .expect("kept tracked mission");
        assert_eq!(kept.id, 11);

        // Once a higher-priority primary objective (#12) spawns, immediately switch to #12.
        let blips_upgraded = vec![
            snap(10, "BLIP_STYLE_MISSION", &[], 120.0, 0.0, false),
            snap(11, "BLIP_STYLE_MISSION", &[], 200.0, 0.0, false),
            snap(12, "BLIP_STYLE_OBJECTIVE", &[], 350.0, 0.0, true),
        ];
        let upgraded = select_best_mission_marker(
            &blips_upgraded,
            Vec3::ZERO,
            None,
            BlipType::WAYPOINT.0,
            Some(11),
        )
        .expect("switched to higher priority objective");
        assert_eq!(upgraded.id, 12);
    }

    #[test]
    fn skips_marker_already_at_player_feet_when_another_exists() {
        let blips = vec![
            snap(1, "BLIP_STYLE_OBJECTIVE", &[], 1.5, 1.0, false),
            snap(2, "BLIP_STYLE_OBJECTIVE", &[], 300.0, 0.0, false),
        ];
        let picked = select_best_mission_marker(&blips, Vec3::ZERO, None, BlipType::WAYPOINT.0, None)
            .expect("should pick next objective rather than one 1.8 m away");
        assert_eq!(picked.id, 2);
    }
}
