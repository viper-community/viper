//! Story Flow (266 flow nodes: 220 named + 46 unnamed across Chapters 1-5),
//! 105 Script Stage Catalog (`START_NEW_SCRIPT_WITH_NAME_HASH`), live active flow node inspection
//! + Pass/Skip (`0x17CA1D94` / `g.skip_mission()`), and Save Protection guard.

use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use viper::commands::Args;
use viper::menu::{Menu, Page, Row};
use viper::{Flow, Game, Model, Result, Subtitle, TaskId, Vec3};

use crate::data::ci_contains;
use crate::data::story::{ScriptStageRec, StoryNodeRec, SCRIPT_STAGES, STORY_NODES};

pub const PAGE_STORY_MAIN: u32 = 320;
pub const PAGE_STORY_ACTIVE: u32 = 321;
pub const PAGE_STORY_NODES_LIST: u32 = 322;
pub const PAGE_STORY_NODE_DETAIL: u32 = 323;
pub const PAGE_STORY_STAGES_LIST: u32 = 324;
pub const PAGE_STORY_STAGE_DETAIL: u32 = 325;
pub const PAGE_SAVE_PROTECTION: u32 = 326;

const MAX_DISPLAY_ROWS: usize = 160;

// Verified GTA VI 1.0.2.1 script & save native hashes.
const HASH_REQUEST_SCRIPT_ASYNC: u64 = 0xC1D3_26E3_09B1_F532;
const HASH_HAS_SCRIPT_LOADED: u64 = 0xBB37_C9E0_E033_A2A5;
const HASH_START_NEW_SCRIPT_WITH_NAME_HASH: u64 = 0x5ACC_C56D_14E3_983C;
const HASH_IS_SAVE_IN_PROGRESS: u64 = 0xF5B0_5E48_C919_637E;
/// Story controller program hash (`story_program`).
pub const STORY_PROGRAM_HASH: u32 = 0x17CA_1D94;
const NODE_MEET_THE_HEDERS: u32 = 0x2AEA_11A4;

// Verified protagonist model hashes (Jason & Lucia).
const PROTAGONIST_HASHES: [u64; 4] = [
    0xFBF1_DAE4_1545_B75D, // Jason runtime archetype
    0x6B13_B6B4_3F95_9856, // Lucia runtime archetype
    0xB743_1D4F_0C0A_634F, // player_jason
    0xA6B9_10D6_4A40_0959, // player_lucia
];

pub fn is_protagonist_model(model: Model) -> bool {
    PROTAGONIST_HASHES.contains(&model.hash())
}

pub fn is_saving(g: &Game<'_>) -> bool {
    unsafe {
        g.call_by_hash(HASH_IS_SAVE_IN_PROGRESS, &Args::new(), 1)
            .is_some_and(|r| r.bool())
    }
}

pub struct SaveGuardState {
    pub enabled: bool,
    pub disguised: bool,
    pub last_safe_model: Model,
    pub save_in_progress: bool,
    pub save_write_count: u64,
    pub save_warned_while_disguised: bool,
    active_subtitle: Option<Subtitle>,
}

impl Default for SaveGuardState {
    fn default() -> Self {
        Self {
            enabled: true,
            disguised: false,
            last_safe_model: Model::from_hash(0xFBF1_DAE4_1545_B75D),
            save_in_progress: false,
            save_write_count: 0,
            save_warned_while_disguised: false,
            active_subtitle: None,
        }
    }
}

pub struct StoryFlowState {
    chapter_filter: u8, // 0 = all 266 nodes, 1..=5 = chapter
    listed_nodes: Vec<usize>,
    selected_node_idx: usize,
    listed_stages: Vec<usize>,
    selected_stage_idx: usize,
    allow_risky_stages: bool,
    pass_confirm_until_ms: u64,
    pass_confirm_node: u32,
    pub save_guard: Rc<RefCell<SaveGuardState>>,
    save_guard_task: Option<TaskId>,
}

impl Default for StoryFlowState {
    fn default() -> Self {
        Self {
            chapter_filter: 0,
            listed_nodes: Vec::new(),
            selected_node_idx: 0,
            listed_stages: Vec::new(),
            selected_stage_idx: 0,
            allow_risky_stages: false,
            pass_confirm_until_ms: 0,
            pass_confirm_node: 0,
            save_guard: Rc::new(RefCell::new(SaveGuardState::default())),
            save_guard_task: None,
        }
    }
}

fn format_node_label(n: &StoryNodeRec) -> String {
    let t = n.title();
    if t.is_empty() {
        format!("Flow node 0x{:08X}", n.node)
    } else {
        format!("{t}")
    }
}

fn story_skip_warning(node: u32) -> &'static str {
    if node == NODE_MEET_THE_HEDERS {
        "WARNING: Skipping Meet the Heders can leave Lorena's BuckMe payee missing and block the Halifax quest!"
    } else {
        "Marks the active mission/node complete. Use a separate save slot."
    }
}

/// Launches a script by 32-bit joaat name hash (with optional stage entry hash) asynchronously via
/// `REQUEST_SCRIPT_WITH_NAME_HASH_ASYNC` -> `HAS_SCRIPT_WITH_NAME_HASH_LOADED` ->
/// `START_NEW_SCRIPT_WITH_NAME_HASH`.
pub fn launch_script_stage(
    g: &Game<'_>,
    script_name: &'static str,
    mission_name: &'static str,
    entry_hash: u32,
) -> Result<()> {
    let script_hash = viper::hash::joaat(script_name);
    if script_hash == 0 {
        let _ = g.notify("Invalid script name hash");
        return Ok(());
    }
    unsafe {
        let mut req = Args::new();
        req.u32(script_hash).u64(0).i32(0);
        let _ = g.call_by_hash(HASH_REQUEST_SCRIPT_ASYNC, &req, 1);
    }
    let _ = g.notify(&format!("Streaming script {script_name} ({mission_name})..."));
    g.sequence("viper/launch_script_stage")
        .require(8_000, move |g| unsafe {
            let mut a = Args::new();
            a.u32(script_hash);
            g.call_by_hash(HASH_HAS_SCRIPT_LOADED, &a, 1)
                .is_some_and(|r| r.bool())
        })
        .then(move |g| {
            let tid = unsafe {
                let mut a = Args::new();
                a.u32(script_hash).u64(0).u32(entry_hash);
                g.call_by_hash(HASH_START_NEW_SCRIPT_WITH_NAME_HASH, &a, 1)
                    .map(|r| r.u32())
                    .unwrap_or(0)
            };
            if tid != 0 {
                viper::log!(
                    "story_flow: started {script_name} (0x{script_hash:08X}) entry=0x{entry_hash:08X} tid={tid}"
                );
                let _ = g.notify(&format!("Started {mission_name} (thread #{tid})"));
            } else {
                let _ = g.notify(&format!(
                    "Script {script_name} did not start a thread (try Stage 0 or free roam)"
                ));
            }
            Ok(())
        })
        .start();
    Ok(())
}

impl StoryFlowState {
    pub fn owns_page(page: u32) -> bool {
        (PAGE_STORY_MAIN..=PAGE_SAVE_PROTECTION).contains(&page)
    }

    /// Starts the 1 Hz Save Protection monitor task.
    pub fn start_save_guard(&mut self, g: &Game<'_>) {
        if self.save_guard_task.is_some() {
            return;
        }
        let guard = Rc::clone(&self.save_guard);
        let mut subtitle_ticks: u32 = 0;
        self.save_guard_task = Some(g.every(1000, move |g| {
            let mut sg = guard.borrow_mut();
            let saving_now = is_saving(g);
            if saving_now && !sg.save_in_progress {
                sg.save_write_count = sg.save_write_count.saturating_add(1);
                if sg.disguised && sg.enabled {
                    sg.save_warned_while_disguised = true;
                    let _ = g.notify(
                        "SAVE PROTECTION ALERT: Save detected while disguised as NPC! Restore protagonist!",
                    );
                }
            }
            sg.save_in_progress = saving_now;

            if let Ok(me) = g.player() {
                if let Ok(model) = me.model() {
                    if is_protagonist_model(model) {
                        sg.last_safe_model = model;
                        if sg.disguised {
                            sg.disguised = false;
                            sg.save_warned_while_disguised = false;
                            if let Some(sub) = sg.active_subtitle.take() {
                                g.remove_subtitle(sub);
                            }
                        }
                    } else {
                        sg.disguised = true;
                    }
                }
            }

            if sg.enabled && sg.disguised {
                subtitle_ticks = subtitle_ticks.wrapping_add(1);
                if subtitle_ticks == 1 || subtitle_ticks % 4 == 0 {
                    if let Some(old) = sg.active_subtitle.take() {
                        g.remove_subtitle(old);
                    }
                    let msg = if sg.save_warned_while_disguised {
                        "SAVE PROTECTION: Save occurred while disguised as NPC! Restore Safe Protagonist!"
                    } else {
                        "SAVE PROTECTION: Disguised as NPC — Restore Safe Protagonist before saving"
                    };
                    sg.active_subtitle = g.subtitle(msg, 4500).ok();
                }
            } else {
                subtitle_ticks = 0;
                if let Some(old) = sg.active_subtitle.take() {
                    g.remove_subtitle(old);
                }
            }
            Ok(Flow::Continue)
        }));
    }

    /// Returns true if Save Protection is enabled and a save is currently in progress.
    pub fn blocks_model_swap(&self, g: &Game<'_>) -> bool {
        let sg = self.save_guard.borrow();
        if !sg.enabled {
            return false;
        }
        if is_saving(g) {
            let _ = g.notify("Save Protection blocked model swap during active save!");
            return true;
        }
        false
    }

    pub fn is_disguised(&self) -> bool {
        self.save_guard.borrow().disguised
    }

    pub fn restore_safe_protagonist(&self, g: &Game<'_>) -> Result<()> {
        let safe_model = self.save_guard.borrow().last_safe_model;
        if let Err(_) = g.restore_player_model() {
            let _ = crate::switch_character(g, safe_model, String::from("Protagonist"));
        }
        let _ = crate::restore_default_body_outfit(g);
        {
            let mut sg = self.save_guard.borrow_mut();
            sg.disguised = false;
            sg.save_warned_while_disguised = false;
            if let Some(sub) = sg.active_subtitle.take() {
                g.remove_subtitle(sub);
            }
        }
        let _ = g.notify("Restored safe protagonist model");
        Ok(())
    }

    pub fn stand_down(&mut self, g: &Game<'_>) {
        if let Some(id) = self.save_guard_task.take() {
            g.cancel(id);
        }
        if let Some(sub) = self.save_guard.borrow_mut().active_subtitle.take() {
            g.remove_subtitle(sub);
        }
    }

    pub fn main_page(&self, g: &Game<'_>) -> Page {
        let story_running = g.script(STORY_PROGRAM_HASH).is_some();
        let active_mission_count = self.active_mission_scripts(g).len();
        let sg = self.save_guard.borrow();
        let sg_detail = if !sg.enabled {
            String::from("OFF")
        } else if sg.disguised {
            String::from("NPC WARNING")
        } else {
            format!("ON (saves:{})", sg.save_write_count)
        };

        let named_count = STORY_NODES.iter().filter(|n| !n.title().is_empty()).count();
        let mut rows = alloc::vec![
            Row::submenu("Active Flow Nodes & Skip")
                .id("active_nodes")
                .detail(format!(
                    "{} | {}",
                    if story_running { "17CA1D94 RUN" } else { "IDLE" },
                    active_mission_count
                ))
                .description("Inspect active story controller (0x17CA1D94), running mission scripts, and Pass / Skip Active Node."),
            Row::action("Pass / Skip Active Mission Node")
                .id("pass_active_quick")
                .detail("17CA1D94")
                .description("Triggers mission controller pass & cleanup on the active story node."),
            Row::submenu("All Story Flow Nodes (Searchable)")
                .id("all_nodes")
                .detail(format!("{} ({} named)", STORY_NODES.len(), named_count))
                .description("Browse and search all 266 Story Flow nodes (220 named + 46 unnamed/hash) across Chapters 1-5."),
            Row::submenu("Chapter 1 Flow Nodes").id("ch1").detail(format!("{}", count_chapter(1))),
            Row::submenu("Chapter 2 Flow Nodes").id("ch2").detail(format!("{}", count_chapter(2))),
            Row::submenu("Chapter 3 Flow Nodes").id("ch3").detail(format!("{}", count_chapter(3))),
            Row::submenu("Chapter 4 Flow Nodes").id("ch4").detail(format!("{}", count_chapter(4))),
            Row::submenu("Chapter 5 Flow Nodes").id("ch5").detail(format!("{}", count_chapter(5))),
            Row::submenu("Script Stage Catalog (105)")
                .id("stages")
                .detail(format!("{}", SCRIPT_STAGES.len()))
                .description("Launch or warp to any of 105 verified 1.0.2.1 mission scripts via START_NEW_SCRIPT_WITH_NAME_HASH."),
            Row::submenu("Save Protection")
                .id("save_prot")
                .detail(sg_detail)
                .marked(sg.disguised)
                .description("Protects saves from NPC disguise corruption and blocks risky model swaps during active saves."),
        ];
        let _ = &mut rows;
        Page::new(PAGE_STORY_MAIN, "Story Flow & Save Protection", rows).key("story_flow")
    }

    fn active_mission_scripts(&self, g: &Game<'_>) -> Vec<(u32, &'static ScriptStageRec)> {
        let scripts = g.scripts();
        let mut out = Vec::new();
        for s in scripts {
            let h = s.name_hash();
            if let Some(rec) = SCRIPT_STAGES
                .iter()
                .find(|r| viper::hash::joaat(r.script_name()) == h)
            {
                out.push((s.id(), rec));
            }
        }
        out
    }

    fn active_nodes_page(&self, g: &Game<'_>) -> Page {
        let story_script = g.script(STORY_PROGRAM_HASH);
        let active_missions = self.active_mission_scripts(g);
        let mut rows = Vec::new();
        rows.push(
            Row::action("Story Controller (0x17CA1D94)")
                .id("ctrl_status")
                .detail(match story_script {
                    Some(s) => format!("TID #{} ({}B)", s.id(), s.statics_len().unwrap_or(0)),
                    None => String::from("NOT LOADED"),
                })
                .description("Live status of GTA VI's 1.0.2.1 story flow controller thread."),
        );
        rows.push(
            Row::action("Pass / Skip Active Node (17CA1D94)")
                .id("pass_active")
                .detail("SKIP")
                .description("Arms the story mission controller pass & cleanup handler (same as skip_mission). Press twice within 4s to confirm."),
        );
        rows.push(
            Row::action("Refresh Active Flow Snapshot")
                .id("refresh_active")
                .detail(format!("{} scripts", g.scripts().len()))
                .description("Re-scans running script threads against the 105-mission catalog."),
        );
        if active_missions.is_empty() {
            rows.push(
                Row::action("No Active Mission Scripts Running")
                    .id("no_active")
                    .description("Free roam active. Use Story Flow Nodes or Script Stage Catalog to launch a mission."),
            );
        } else {
            for (tid, rec) in active_missions {
                rows.push(
                    Row::action(format!("{} [TID #{tid}]", rec.mission_name()))
                        .id("active_item")
                        .detail(rec.script_name())
                        .description(format!(
                            "Active script {} (stage1=0x{:08X}, {}). Select Pass/Skip above to complete.",
                            rec.script_name(),
                            rec.stage1_hash,
                            rec.tier_badge()
                        )),
                );
            }
        }
        Page::new(PAGE_STORY_ACTIVE, "Active Story Flow Nodes", rows).key("story_active")
    }

    pub fn save_protection_page(&self, g: &Game<'_>) -> Page {
        let sg = self.save_guard.borrow();
        let saving = is_saving(g);
        Page::new(
            PAGE_SAVE_PROTECTION,
            "Save Protection",
            alloc::vec![
                Row::toggle("Save Protection Guard", sg.enabled)
                    .id("sg_toggle")
                    .description("Warns while disguised as an NPC and blocks model swaps while a save is in progress."),
                Row::action("Status")
                    .id("sg_status")
                    .detail(if sg.disguised { "DISGUISED (NPC)" } else { "SAFE PROTAGONIST" })
                    .description(format!(
                        "Active save: {} | Observed save writes: {} | Last safe model: 0x{:016X}",
                        if saving { "YES" } else { "NO" },
                        sg.save_write_count,
                        sg.last_safe_model.hash()
                    )),
                Row::action("Restore Safe Protagonist")
                    .id("sg_restore")
                    .detail("RESTORE")
                    .description("Immediately restores your original Jason/Lucia protagonist model, default body outfit, and alpha."),
                Row::action("Emergency Character Failsafe")
                    .id("sg_failsafe")
                    .detail("FAILSAFE")
                    .description("Clears tasks, resets alpha, and restores protagonist model if stuck invisible or soft-locked."),
            ],
        )
        .key("save_protection")
    }

    fn build_nodes_rows(&mut self, query: &str) -> Vec<Row> {
        self.listed_nodes.clear();
        let mut rows = Vec::new();
        let mut total = 0usize;
        for (i, n) in STORY_NODES.iter().enumerate() {
            if self.chapter_filter != 0 && n.chapter != self.chapter_filter {
                continue;
            }
            let title = format_node_label(n);
            let hash_s = format!("0x{:08X}", n.node);
            if !query.is_empty()
                && !ci_contains(&title, query)
                && !ci_contains(&hash_s, query)
                && !ci_contains(n.id(), query)
                && !ci_contains(n.category_name(), query)
            {
                continue;
            }
            total += 1;
            if rows.len() < MAX_DISPLAY_ROWS {
                self.listed_nodes.push(i);
                let detail = if n.self_start() {
                    format!("CH{} {} AUTO", n.chapter, n.category_name())
                } else {
                    format!("CH{} {}", n.chapter, n.category_name())
                };
                rows.push(
                    Row::submenu(title)
                        .detail(detail)
                        .description(format!(
                            "Node {hash_s} | Chapter {} / {}{}",
                            n.chapter,
                            n.category_name(),
                            if n.id().is_empty() {
                                String::new()
                            } else {
                                format!(" | {}", n.id())
                            }
                        )),
                );
            }
        }
        if total > MAX_DISPLAY_ROWS {
            rows.push(
                Row::action(format!("... +{} more (type to search)", total - MAX_DISPLAY_ROWS))
                    .id("more_hint"),
            );
        }
        if rows.is_empty() {
            rows.push(Row::action("No matching story flow nodes").id("none"));
        }
        rows
    }

    fn node_detail_page(&self, idx: usize) -> Page {
        let n = &STORY_NODES[idx];
        let label = format_node_label(n);
        let hash_s = format!("0x{:08X}", n.node);
        // Find matching ScriptStage entry by title if one exists.
        let matching_stage = if !n.title().is_empty() {
            SCRIPT_STAGES
                .iter()
                .position(|s| s.mission_name().eq_ignore_ascii_case(n.title()))
        } else {
            None
        };
        let mut rows = alloc::vec![
            Row::action("Jump / Launch Story Flow Node")
                .id("node_run")
                .detail(hash_s.clone())
                .description(format!(
                    "{} Chapter {} / {} (node {hash_s}).",
                    story_skip_warning(n.node),
                    n.chapter,
                    n.category_name()
                )),
            Row::action("Pass / Skip Active Node (17CA1D94)")
                .id("node_pass")
                .detail("PASS")
                .description(story_skip_warning(n.node)),
        ];
        if let Some(si) = matching_stage {
            let st = &SCRIPT_STAGES[si];
            rows.push(
                Row::action(format!("Launch Linked Script ({})", st.script_name()))
                    .id("node_launch_script")
                    .detail(st.tier_badge())
                    .description(format!(
                        "Starts {} at Stage 1 (0x{:08X}).",
                        st.script_name(),
                        st.stage1_hash
                    )),
            );
            if st.has_warp() {
                rows.push(
                    Row::action("Warp to Mission Anchor")
                        .id("node_warp")
                        .detail(format!("{:.0}, {:.0}", st.warp_x, st.warp_y))
                        .description("Teleports to the verified Leonida mission trigger point."),
                );
            }
        }
        Page::new(PAGE_STORY_NODE_DETAIL, label, rows).key("story_node_detail")
    }

    fn build_stages_rows(&mut self, query: &str) -> Vec<Row> {
        self.listed_stages.clear();
        let mut rows = Vec::new();
        for (i, s) in SCRIPT_STAGES.iter().enumerate() {
            if !query.is_empty()
                && !ci_contains(s.mission_name(), query)
                && !ci_contains(s.script_name(), query)
                && !ci_contains(s.tier_badge(), query)
            {
                continue;
            }
            self.listed_stages.push(i);
            rows.push(
                Row::submenu(s.mission_name())
                    .detail(s.tier_badge())
                    .description(format!(
                        "Script: {} | Stage 1: 0x{:08X}{}",
                        s.script_name(),
                        s.stage1_hash,
                        if s.has_warp() { " | Has Warp Coords" } else { "" }
                    )),
            );
        }
        if rows.is_empty() {
            rows.push(Row::action("No matching script stages").id("none"));
        }
        rows
    }

    fn stage_detail_page(&self, idx: usize) -> Page {
        let s = &SCRIPT_STAGES[idx];
        let mut rows = alloc::vec![
            Row::action("Launch Script (Stage 1)")
                .id("stage_launch_1")
                .detail(if s.has_stage1() {
                    format!("0x{:08X}", s.stage1_hash)
                } else {
                    String::from("NO S1")
                })
                .description(format!(
                    "Streams and launches {} via START_NEW_SCRIPT_WITH_NAME_HASH (tier: {}).",
                    s.script_name(),
                    s.tier_badge()
                )),
            Row::action("Launch Script (Stage 0 / Opening)")
                .id("stage_launch_0")
                .detail("0x00000000")
                .description("Starts the mission script from stage 0 without a stage-jump hash."),
            Row::action("Launch Script (Custom Stage Hash)")
                .id("stage_launch_custom")
                .detail("INPUT")
                .description("Enter a 32-bit 0xHash or stage name to pass as the entry hash."),
            Row::toggle("Allow Risky / Crash-Tier Launches", self.allow_risky_stages)
                .id("stage_allow_risky")
                .no_remember()
                .description("Unlocks launching stages marked CRASH RISK on 1.0.2.1."),
        ];
        if s.has_warp() {
            rows.push(
                Row::action("Warp to Mission Trigger")
                    .id("stage_warp")
                    .detail(format!("{:.0}, {:.0}, {:.0}", s.warp_x, s.warp_y, s.warp_z))
                    .description("Teleports the player to this mission's verified Leonida start location."),
            );
        }
        Page::new(PAGE_STORY_STAGE_DETAIL, s.mission_name(), rows).key("story_stage_detail")
    }

    fn try_pass_active_node(&mut self, g: &Game<'_>, node_hint: u32) -> Result<()> {
        let now = g.now_ms();
        if self.pass_confirm_node != node_hint || now > self.pass_confirm_until_ms {
            self.pass_confirm_node = node_hint;
            self.pass_confirm_until_ms = now.saturating_add(4_000);
            let _ = g.notify(&format!(
                "Press Pass/Skip again within 4s to confirm. {}",
                if node_hint == NODE_MEET_THE_HEDERS {
                    "WARNING: Meet the Heders skip can block Halifax quest!"
                } else {
                    "Use a separate save slot."
                }
            ));
            return Ok(());
        }
        self.pass_confirm_until_ms = 0;
        match g.skip_mission()? {
            true => {
                let _ = g.notify("Passing / skipping active mission node (0x17CA1D94)...");
            }
            false => {
                let _ = g.notify("No active story mission controller node to skip");
            }
        }
        Ok(())
    }

    pub fn selected(&mut self, g: &Game<'_>, menu: &mut Menu, page: u32, id: &str) -> Result<()> {
        match (page, id) {
            (PAGE_STORY_MAIN, "active_nodes") => menu.push(self.active_nodes_page(g)),
            (PAGE_STORY_MAIN, "pass_active_quick") => self.try_pass_active_node(g, STORY_PROGRAM_HASH)?,
            (PAGE_STORY_MAIN, "all_nodes") => {
                self.chapter_filter = 0;
                let rows = self.build_nodes_rows("");
                menu.push(
                    Page::new(PAGE_STORY_NODES_LIST, "All Story Flow Nodes (266)", rows)
                        .with_search()
                        .key("story_nodes_all"),
                );
            }
            (PAGE_STORY_MAIN, ch @ ("ch1" | "ch2" | "ch3" | "ch4" | "ch5")) => {
                let c = ch.as_bytes()[2] - b'0';
                self.chapter_filter = c;
                let rows = self.build_nodes_rows("");
                menu.push(
                    Page::new(PAGE_STORY_NODES_LIST, format!("Chapter {c} Flow Nodes"), rows)
                        .with_search()
                        .key("story_nodes_ch"),
                );
            }
            (PAGE_STORY_MAIN, "stages") => {
                let rows = self.build_stages_rows("");
                menu.push(
                    Page::new(PAGE_STORY_STAGES_LIST, "Script Stage Catalog (105)", rows)
                        .with_search()
                        .key("story_stages"),
                );
            }
            (PAGE_STORY_MAIN, "save_prot") => menu.push(self.save_protection_page(g)),

            (PAGE_STORY_ACTIVE, "pass_active") => self.try_pass_active_node(g, STORY_PROGRAM_HASH)?,
            (PAGE_STORY_ACTIVE, "refresh_active") => {
                let fresh = self.active_nodes_page(g);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(fresh.rows);
                }
                let _ = g.notify("Refreshed active story flow snapshot");
            }

            (PAGE_STORY_NODE_DETAIL, "node_run") => {
                if self.is_disguised() {
                    let _ = g.notify("Restore Safe Protagonist before running Story Flow!");
                    return Ok(());
                }
                let n = &STORY_NODES[self.selected_node_idx];
                if !n.title().is_empty() {
                    if let Some(st) = SCRIPT_STAGES
                        .iter()
                        .find(|s| s.mission_name().eq_ignore_ascii_case(n.title()))
                    {
                        return launch_script_stage(
                            g,
                            st.script_name(),
                            st.mission_name(),
                            if st.has_stage1() { st.stage1_hash } else { 0 },
                        );
                    }
                }
                // Try direct script launch by node hash if no named script alias matched.
                let hash = n.node;
                unsafe {
                    let mut req = Args::new();
                    req.u32(hash).u64(0).i32(0);
                    let _ = g.call_by_hash(HASH_REQUEST_SCRIPT_ASYNC, &req, 1);
                    let mut start = Args::new();
                    start.u32(hash).u64(0).u32(0);
                    let tid = g
                        .call_by_hash(HASH_START_NEW_SCRIPT_WITH_NAME_HASH, &start, 1)
                        .map(|r| r.u32())
                        .unwrap_or(0);
                    if tid != 0 {
                        let _ = g.notify(&format!("Started flow node 0x{hash:08X} (TID #{tid})"));
                    } else {
                        let _ = g.notify(&format!(
                            "Flow node 0x{hash:08X} queued (use Script Stage Catalog for direct script launches)"
                        ));
                    }
                }
            }
            (PAGE_STORY_NODE_DETAIL, "node_pass") => {
                let node = STORY_NODES[self.selected_node_idx].node;
                self.try_pass_active_node(g, node)?;
            }
            (PAGE_STORY_NODE_DETAIL, "node_launch_script") => {
                let n = &STORY_NODES[self.selected_node_idx];
                if let Some(st) = SCRIPT_STAGES
                    .iter()
                    .find(|s| s.mission_name().eq_ignore_ascii_case(n.title()))
                {
                    launch_script_stage(
                        g,
                        st.script_name(),
                        st.mission_name(),
                        if st.has_stage1() { st.stage1_hash } else { 0 },
                    )?;
                }
            }
            (PAGE_STORY_NODE_DETAIL, "node_warp") => {
                let n = &STORY_NODES[self.selected_node_idx];
                if let Some(st) = SCRIPT_STAGES
                    .iter()
                    .find(|s| s.mission_name().eq_ignore_ascii_case(n.title()) && s.has_warp())
                {
                    crate::teleport_to(
                        g,
                        Vec3::new(st.warp_x, st.warp_y, st.warp_z),
                        st.mission_name(),
                    )?;
                    menu.close();
                }
            }

            (PAGE_STORY_STAGE_DETAIL, "stage_launch_1" | "stage_launch_0") => {
                if self.is_disguised() {
                    let _ = g.notify("Restore Safe Protagonist before launching missions!");
                    return Ok(());
                }
                let st = &SCRIPT_STAGES[self.selected_stage_idx];
                if st.tier == 4 && !self.allow_risky_stages {
                    let _ = g.notify(
                        "Blocked: stage is marked CRASH RISK. Enable 'Allow Risky Launches' to override.",
                    );
                    return Ok(());
                }
                let entry = if id == "stage_launch_1" && st.has_stage1() {
                    st.stage1_hash
                } else {
                    0
                };
                launch_script_stage(g, st.script_name(), st.mission_name(), entry)?;
                menu.close();
            }
            (PAGE_STORY_STAGE_DETAIL, "stage_launch_custom") => {
                let st = &SCRIPT_STAGES[self.selected_stage_idx];
                let sname = st.script_name();
                let mname = st.mission_name();
                menu.close();
                g.ask_text("Custom Stage Hash (0x... or name)", "", move |g, input| {
                    let Some(raw) = input else { return Ok(()) };
                    let Some(h) = crate::data::parse_u32_or_joaat(&raw) else {
                        let _ = g.notify("Invalid stage hash");
                        return Ok(());
                    };
                    launch_script_stage(g, sname, mname, h)
                })?;
            }
            (PAGE_STORY_STAGE_DETAIL, "stage_warp") => {
                let st = &SCRIPT_STAGES[self.selected_stage_idx];
                if st.has_warp() {
                    crate::teleport_to(
                        g,
                        Vec3::new(st.warp_x, st.warp_y, st.warp_z),
                        st.mission_name(),
                    )?;
                    menu.close();
                }
            }

            (PAGE_SAVE_PROTECTION, "sg_restore") => {
                self.restore_safe_protagonist(g)?;
                let fresh = self.save_protection_page(g);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(fresh.rows);
                }
            }
            (PAGE_SAVE_PROTECTION, "sg_failsafe") => {
                if let Ok(me) = g.player() {
                    let _ = me.clear_tasks();
                    let _ = me.reset_alpha();
                }
                self.restore_safe_protagonist(g)?;
                let _ = g.notify("Emergency character failsafe completed");
            }
            _ => {}
        }
        Ok(())
    }

    pub fn picked(&mut self, menu: &mut Menu, page: u32, row: usize) -> Result<()> {
        match page {
            PAGE_STORY_NODES_LIST => {
                if let Some(&idx) = self.listed_nodes.get(row) {
                    self.selected_node_idx = idx;
                    menu.push(self.node_detail_page(idx));
                }
            }
            PAGE_STORY_STAGES_LIST => {
                if let Some(&idx) = self.listed_stages.get(row) {
                    self.selected_stage_idx = idx;
                    menu.push(self.stage_detail_page(idx));
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub fn search(&mut self, menu: &mut Menu, page: u32, text: &str) -> Result<()> {
        match page {
            PAGE_STORY_NODES_LIST => {
                let rows = self.build_nodes_rows(text);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(rows);
                }
            }
            PAGE_STORY_STAGES_LIST => {
                let rows = self.build_stages_rows(text);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(rows);
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub fn toggled(&mut self, g: &Game<'_>, page: u32, id: &str, on: bool) -> Result<()> {
        match (page, id) {
            (PAGE_SAVE_PROTECTION, "sg_toggle") => {
                let mut sg = self.save_guard.borrow_mut();
                sg.enabled = on;
                if !on {
                    if let Some(sub) = sg.active_subtitle.take() {
                        g.remove_subtitle(sub);
                    }
                }
                let _ = g.notify(&format!("Save Protection: {}", if on { "ON" } else { "OFF" }));
            }
            (PAGE_STORY_STAGE_DETAIL, "stage_allow_risky") => {
                self.allow_risky_stages = on;
            }
            _ => {}
        }
        Ok(())
    }
}

fn count_chapter(ch: u8) -> usize {
    STORY_NODES.iter().filter(|n| n.chapter == ch).count()
}
