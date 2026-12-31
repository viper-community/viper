//! Extender, Luau Script Manager, VFS Manager & Live Performance Profiler page.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use viper::__private::rt::sys::{
    create_dir, exe_dir, is_dir, list_dir, rename_replace, write_file_atomic, WidePath,
};
use viper::menu::{Menu, Page, Row};
use viper::{EntityKind, Game, Result};

pub const PAGE_EXTENDER_MAIN: u32 = 420;
pub const PAGE_LUAU_SCRIPTS: u32 = 421;
pub const PAGE_VFS_MANAGER: u32 = 422;
pub const PAGE_PERF_PROFILER: u32 = 423;
pub const PAGE_SCRIPT_THREADS: u32 = 424;

/// Pages that remain inspectable even when multiplayer cheats are off.
pub fn is_readonly_page(page: u32) -> bool {
    matches!(page, PAGE_EXTENDER_MAIN | PAGE_PERF_PROFILER | PAGE_SCRIPT_THREADS)
}

#[derive(Clone)]
struct ScriptFileEntry {
    filename: String,
    active: bool,
    size_bytes: u64,
}

struct VfsScanInfo {
    layer1_files: usize,
    layer2_files: usize,
    mods_dir_exists: bool,
    stream_dir_exists: bool,
}

struct PerfWindow {
    samples: [f32; 64],
    head: usize,
    count: usize,
    peak_ms: f32,
    last_refresh_ms: u64,
}

impl Default for PerfWindow {
    fn default() -> Self {
        Self {
            samples: [0.0; 64],
            head: 0,
            count: 0,
            peak_ms: 0.0,
            last_refresh_ms: 0,
        }
    }
}

impl PerfWindow {
    fn record(&mut self, ms: f32) {
        if !ms.is_finite() || ms < 0.0 || ms > 5000.0 {
            return;
        }
        self.samples[self.head] = ms;
        self.head = (self.head + 1) % self.samples.len();
        if self.count < self.samples.len() {
            self.count += 1;
        }
        if ms > self.peak_ms {
            self.peak_ms = ms;
        }
    }

    fn avg_ms(&self) -> f32 {
        if self.count == 0 {
            return 0.0;
        }
        let mut sum = 0.0f32;
        for i in 0..self.count {
            sum += self.samples[i];
        }
        sum / (self.count as f32)
    }

    fn reset(&mut self) {
        self.samples = [0.0; 64];
        self.head = 0;
        self.count = 0;
        self.peak_ms = 0.0;
    }
}

pub struct ExtenderMenuState {
    scripts: Vec<ScriptFileEntry>,
    vfs_layer1_enabled: bool,
    vfs_layer2_enabled: bool,
    perf: PerfWindow,
}

impl Default for ExtenderMenuState {
    fn default() -> Self {
        Self {
            scripts: Vec::new(),
            vfs_layer1_enabled: true,
            vfs_layer2_enabled: true,
            perf: PerfWindow::default(),
        }
    }
}

fn game_subpath(rel: &str) -> Option<WidePath> {
    let dir = exe_dir();
    if dir.is_empty() {
        return None;
    }
    Some(WidePath::join(&[&dir], rel))
}

fn is_luau_filename(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.len() < 6 {
        return false;
    }
    bytes[bytes.len() - 5..].eq_ignore_ascii_case(b".luau")
}

fn scan_luau_scripts() -> Vec<ScriptFileEntry> {
    let mut out = Vec::new();
    if let Some(dir) = game_subpath("scripts") {
        if let Some(entries) = list_dir(&dir) {
            for e in entries {
                if !e.is_dir && is_luau_filename(&e.name) {
                    out.push(ScriptFileEntry {
                        filename: e.name,
                        active: true,
                        size_bytes: e.size,
                    });
                }
            }
        }
    }
    if let Some(dir) = game_subpath("scripts\\.disabled") {
        if let Some(entries) = list_dir(&dir) {
            for e in entries {
                if !e.is_dir && is_luau_filename(&e.name) {
                    if !out.iter().any(|x| x.filename.eq_ignore_ascii_case(&e.name)) {
                        out.push(ScriptFileEntry {
                            filename: e.name,
                            active: false,
                            size_bytes: e.size,
                        });
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a.filename.to_ascii_lowercase().cmp(&b.filename.to_ascii_lowercase()));
    out
}

fn count_dir_files_shallow(rel: &str, skip_exts: &[&str]) -> usize {
    let Some(path) = game_subpath(rel) else { return 0 };
    let Some(entries) = list_dir(&path) else { return 0 };
    let mut count = 0usize;
    for e in entries {
        if e.name.starts_with('.') || e.name.eq_ignore_ascii_case("disabled") {
            continue;
        }
        if e.is_dir {
            if !e.name.eq_ignore_ascii_case("stream") {
                let sub = format!("{rel}\\{}", e.name);
                if let Some(sp) = game_subpath(&sub) {
                    if let Some(sub_entries) = list_dir(&sp) {
                        count += sub_entries.iter().filter(|s| !s.is_dir).count();
                    }
                }
            }
        } else {
            let lower = e.name.to_ascii_lowercase();
            if !skip_exts.iter().any(|ext| lower.ends_with(ext)) {
                count += 1;
            }
        }
    }
    count
}

fn scan_vfs_status() -> VfsScanInfo {
    let mods_exists = game_subpath("mods").is_some_and(|p| is_dir(&p));
    let stream_exists = game_subpath("mods\\stream").is_some_and(|p| is_dir(&p));
    let layer1 = if mods_exists {
        count_dir_files_shallow("mods", &[".dll", ".toml", ".log", ".html", ".pdb"])
    } else {
        0
    };
    let layer2 = if stream_exists {
        count_dir_files_shallow("mods\\stream", &[".tmp", ".bak"])
    } else {
        0
    };
    VfsScanInfo {
        layer1_files: layer1,
        layer2_files: layer2,
        mods_dir_exists: mods_exists,
        stream_dir_exists: stream_exists,
    }
}

fn write_vfs_control_marker(g: &Game<'_>, l1: bool, l2: bool, rescan: bool) {
    let _ = g.store().set("extender.vfs.layer1", l1);
    let _ = g.store().set("extender.vfs.layer2", l2);
    let _ = g.store().save();
    if let Some(path) = game_subpath("mods\\.vfs_control") {
        let content = format!(
            "layer1={}\nlayer2={}\nrescan={}\nts={}\n",
            if l1 { 1 } else { 0 },
            if l2 { 1 } else { 0 },
            if rescan { 1 } else { 0 },
            g.now_ms()
        );
        let _ = write_file_atomic(&path, content.as_bytes());
    }
}

fn signal_luau_reload(g: &Game<'_>) -> bool {
    if let Some(dir) = game_subpath("scripts") {
        let _ = create_dir(&dir);
    }
    if let Some(path) = game_subpath("scripts\\.reload") {
        let payload = format!("reload={}\n", g.now_ms());
        return write_file_atomic(&path, payload.as_bytes());
    }
    false
}

fn budget_bar(ms: f32) -> String {
    let pct = ((ms / 16.6667) * 100.0).clamp(0.0, 999.0);
    let filled = (((pct / 100.0).clamp(0.0, 1.0)) * 10.0) as usize;
    let mut bar = String::with_capacity(28);
    bar.push('[');
    for i in 0..10 {
        bar.push(if i < filled { '#' } else { '.' });
    }
    let grade = if ms >= 5.0 {
        "HOT"
    } else if ms >= 2.0 {
        "WARN"
    } else {
        "OK"
    };
    bar.push_str(&format!("] {pct:.0}% {grade}"));
    bar
}

impl ExtenderMenuState {
    pub fn owns_page(page: u32) -> bool {
        (PAGE_EXTENDER_MAIN..=PAGE_SCRIPT_THREADS).contains(&page)
    }

    pub fn load_saved(&mut self, g: &Game<'_>) {
        if let Some(v) = g.store().get_bool("extender.vfs.layer1") {
            self.vfs_layer1_enabled = v;
        }
        if let Some(v) = g.store().get_bool("extender.vfs.layer2") {
            self.vfs_layer2_enabled = v;
        }
    }

    pub fn main_page(&mut self, g: &Game<'_>) -> Page {
        self.scripts = scan_luau_scripts();
        let active_s = self.scripts.iter().filter(|s| s.active).count();
        let vfs = scan_vfs_status();
        let ft_ms = viper::commands::frame_time(g) * 1000.0;
        self.perf.record(ft_ms);
        let threads = g.scripts().len();

        Page::new(
            PAGE_EXTENDER_MAIN,
            "Extender, Scripts, VFS & Profiler",
            alloc::vec![
                Row::submenu("Luau Script Manager")
                    .id("ext_luau")
                    .detail(format!("{active_s}/{} active", self.scripts.len()))
                    .description("List .luau scripts in scripts/, toggle enable/disable (.disabled/), and trigger hot-reload."),
                Row::submenu("VFS Override Manager")
                    .id("ext_vfs")
                    .detail(format!("L1:{} L2:{}", vfs.layer1_files, vfs.layer2_files))
                    .description("Inspect Layer 1 (mods/) & Layer 2 (mods/stream/) overrides and toggle VFS redirection live."),
                Row::submenu("Performance Profiler")
                    .id("ext_perf")
                    .detail(format!("{ft_ms:.1} ms"))
                    .description("Live frame time, FPS, entity pool occupancy, script thread count, and mod scope timings."),
                Row::submenu("Running Script Threads")
                    .id("ext_threads")
                    .detail(format!("{threads} threads"))
                    .description("Inspect all currently running GTA VI RAGE script threads and their statics size."),
            ],
        )
        .key("extender")
    }

    fn luau_scripts_page(&mut self) -> Page {
        self.scripts = scan_luau_scripts();
        let mut rows = alloc::vec![
            Row::action("Reload All Luau Scripts")
                .id("luau_reload")
                .detail("RELOAD")
                .description("Signals scripts/.reload to hot-reload all active .luau scripts."),
            Row::action("Refresh Script List")
                .id("luau_refresh")
                .detail(format!("{} found", self.scripts.len()))
                .description("Re-scans scripts/ and scripts/.disabled/ for .luau files."),
        ];
        if self.scripts.is_empty() {
            rows.push(
                Row::action("No .luau scripts in scripts/")
                    .id("none")
                    .description("Place .luau files inside the game's scripts/ folder to manage them here."),
            );
        } else {
            for s in &self.scripts {
                let kb = (s.size_bytes + 1023) / 1024;
                rows.push(
                    Row::action(s.filename.clone())
                        .detail(format!(
                            "{} ({kb} KB)",
                            if s.active { "ACTIVE" } else { "DISABLED" }
                        ))
                        .description("Select to toggle between scripts/ and scripts/.disabled/."),
                );
            }
        }
        Page::new(PAGE_LUAU_SCRIPTS, "Luau Script Manager", rows).key("luau_scripts")
    }

    fn vfs_manager_page(&self) -> Page {
        let vfs = scan_vfs_status();
        Page::new(
            PAGE_VFS_MANAGER,
            "VFS Override Manager",
            alloc::vec![
                Row::toggle("Layer 1 VFS Redirection (mods/)", self.vfs_layer1_enabled)
                    .id("vfs_l1")
                    .no_remember()
                    .description("Toggle loose file redirection from mods/<mount>/ live."),
                Row::toggle("Layer 2 Stream Overrides (mods/stream/)", self.vfs_layer2_enabled)
                    .id("vfs_l2")
                    .no_remember()
                    .description("Toggle RawStreamer loose asset overrides in mods/stream/ live."),
                Row::action("Layer 1 Status (fiDevice)")
                    .id("vfs_l1_stat")
                    .detail(if vfs.mods_dir_exists {
                        format!("{} file(s)", vfs.layer1_files)
                    } else {
                        String::from("NO mods/")
                    })
                    .description("Loose override files detected under <game>/mods/."),
                Row::action("Layer 2 Status (RawStreamer)")
                    .id("vfs_l2_stat")
                    .detail(if vfs.stream_dir_exists {
                        format!("{} asset(s)", vfs.layer2_files)
                    } else {
                        String::from("NO stream/")
                    })
                    .description("Streamed asset overrides detected under <game>/mods/stream/."),
                Row::action("Trigger VFS Hot-Rescan")
                    .id("vfs_rescan")
                    .detail("RESCAN")
                    .description("Writes VFS rescan control signal and re-counts override folders."),
            ],
        )
        .key("vfs_manager")
    }

    fn perf_profiler_page(&mut self, g: &Game<'_>) -> Page {
        let ft_s = viper::commands::frame_time(g);
        let ft_ms = ft_s * 1000.0;
        self.perf.record(ft_ms);
        let fps = if ft_s > 0.0001 { 1.0 / ft_s } else { 0.0 };
        let avg = self.perf.avg_ms();
        let peak = self.perf.peak_ms;

        let pools = g.pool_stats();
        let pool_line = |k: EntityKind| -> String {
            pools
                .iter()
                .find(|p| p.kind == k)
                .map(|p| format!("{}/{}", p.count, p.capacity))
                .unwrap_or_else(|| String::from("-"))
        };
        let scripts = g.scripts();
        let cmd_count = g.command_count();

        let mut rows = alloc::vec![
            Row::action("Frame Time / FPS")
                .id("perf_ft")
                .detail(format!("{ft_ms:.2} ms ({fps:.0} FPS)"))
                .description(format!("64-frame avg: {avg:.2} ms | peak: {peak:.2} ms")),
            Row::action("60 Hz Frame Budget")
                .id("perf_budget")
                .detail(budget_bar(avg))
                .description("Share of a 16.67 ms 60 FPS frame budget."),
            Row::action("Ped Pool")
                .id("pool_peds")
                .detail(pool_line(EntityKind::Ped)),
            Row::action("Vehicle Pool")
                .id("pool_vehs")
                .detail(pool_line(EntityKind::Vehicle)),
            Row::action("Object Pool")
                .id("pool_objs")
                .detail(pool_line(EntityKind::Object)),
            Row::action("Building Pool")
                .id("pool_blds")
                .detail(pool_line(EntityKind::Building)),
            Row::action("Running Script Threads")
                .id("perf_scripts")
                .detail(format!("{}", scripts.len()))
                .description(format!("Registered native command handlers: {cmd_count}")),
            Row::action("Dump Profile Report to Log")
                .id("perf_dump")
                .detail("LOG")
                .description("Writes VIper mod scope timings to viper.log."),
            Row::action("Reset Peak & Rolling Stats")
                .id("perf_reset")
                .detail("RESET"),
        ];
        // Show top 4 measured mod scopes if any.
        let scopes = g.take_profile();
        for sc in scopes.iter().take(4) {
            rows.push(
                Row::action(format!("Scope: {}", sc.name))
                    .id("perf_scope")
                    .detail(format!("avg {} us (n={})", sc.mean_us(), sc.count)),
            );
        }
        Page::new(PAGE_PERF_PROFILER, "Performance Profiler", rows).key("perf_profiler")
    }

    fn script_threads_page(&self, g: &Game<'_>) -> Page {
        let mut scripts = g.scripts();
        scripts.sort_by_key(|s| s.id());
        let rows: Vec<Row> = if scripts.is_empty() {
            alloc::vec![Row::action("No running script threads found").id("none")]
        } else {
            scripts
                .into_iter()
                .take(120)
                .map(|s| {
                    let known = crate::data::story::SCRIPT_STAGES
                        .iter()
                        .find(|st| viper::hash::joaat(st.script_name()) == s.name_hash())
                        .map(|st| st.script_name());
                    let label = match known {
                        Some(n) => format!("{n} (0x{:08X})", s.name_hash()),
                        None if s.name_hash() == crate::story_flow::STORY_PROGRAM_HASH => {
                            format!("story_controller (0x{:08X})", s.name_hash())
                        }
                        None => format!("0x{:08X}", s.name_hash()),
                    };
                    Row::action(label)
                        .id("thread_row")
                        .detail(format!("TID #{} | {}B", s.id(), s.statics_len().unwrap_or(0)))
                })
                .collect()
        };
        Page::new(PAGE_SCRIPT_THREADS, "Running Script Threads", rows).key("script_threads")
    }

    pub fn tick(&mut self, g: &Game<'_>, menu: &mut Menu) {
        if menu.page().is_some_and(|p| p.id == PAGE_PERF_PROFILER) {
            let now = g.now_ms();
            if now.saturating_sub(self.perf.last_refresh_ms) >= 500 {
                self.perf.last_refresh_ms = now;
                let fresh = self.perf_profiler_page(g);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(fresh.rows);
                }
            }
        }
    }

    pub fn selected(&mut self, g: &Game<'_>, menu: &mut Menu, page: u32, id: &str) -> Result<()> {
        match (page, id) {
            (PAGE_EXTENDER_MAIN, "ext_luau") => {
                if crate::cheats_blocked(g) {
                    return Ok(());
                }
                let pg = self.luau_scripts_page();
                menu.push(pg);
            }
            (PAGE_EXTENDER_MAIN, "ext_vfs") => {
                if crate::cheats_blocked(g) {
                    return Ok(());
                }
                menu.push(self.vfs_manager_page());
            }
            (PAGE_EXTENDER_MAIN, "ext_perf") => {
                self.perf.last_refresh_ms = g.now_ms();
                let pg = self.perf_profiler_page(g);
                menu.push(pg);
            }
            (PAGE_EXTENDER_MAIN, "ext_threads") => {
                menu.push(self.script_threads_page(g));
            }

            (PAGE_LUAU_SCRIPTS, "luau_reload") => {
                let ok = signal_luau_reload(g);
                viper::log!("extender: Luau script reload requested (marker={ok})");
                let _ = g.notify(if ok {
                    "Triggered Luau script reload (scripts/.reload)"
                } else {
                    "Could not write scripts/.reload (check scripts/ folder)"
                });
            }
            (PAGE_LUAU_SCRIPTS, "luau_refresh") => {
                let fresh = self.luau_scripts_page();
                if let Some(p) = menu.page_mut() {
                    p.set_rows(fresh.rows);
                }
                let _ = g.notify(&format!("Scanned {} Luau script(s)", self.scripts.len()));
            }

            (PAGE_VFS_MANAGER, "vfs_rescan") => {
                write_vfs_control_marker(g, self.vfs_layer1_enabled, self.vfs_layer2_enabled, true);
                let fresh = self.vfs_manager_page();
                if let Some(p) = menu.page_mut() {
                    p.set_rows(fresh.rows);
                }
                let _ = g.notify("Triggered VFS rescan");
            }

            (PAGE_PERF_PROFILER, "perf_dump") => {
                g.log_profile();
                let _ = g.notify(&format!("Wrote profile report to {}", viper::log_file_name()));
            }
            (PAGE_PERF_PROFILER, "perf_reset") => {
                self.perf.reset();
                let _ = g.take_profile();
                let fresh = self.perf_profiler_page(g);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(fresh.rows);
                }
                let _ = g.notify("Profiler stats reset");
            }
            _ => {}
        }
        Ok(())
    }

    pub fn picked(&mut self, g: &Game<'_>, menu: &mut Menu, page: u32, row: usize) -> Result<()> {
        if page == PAGE_LUAU_SCRIPTS {
            if let Some(idx) = row.checked_sub(2) {
                if let Some(entry) = self.scripts.get(idx).cloned() {
                    if let Some(disabled_dir) = game_subpath("scripts\\.disabled") {
                        let _ = create_dir(&disabled_dir);
                    }
                    let active_p = game_subpath(&format!("scripts\\{}", entry.filename));
                    let disabled_p =
                        game_subpath(&format!("scripts\\.disabled\\{}", entry.filename));
                    if let (Some(ap), Some(dp)) = (active_p, disabled_p) {
                        let moved = if entry.active {
                            rename_replace(&ap, &dp)
                        } else {
                            rename_replace(&dp, &ap)
                        };
                        if moved {
                            let _ = signal_luau_reload(g);
                            let state = if entry.active { "DISABLED" } else { "ENABLED" };
                            let _ = g.notify(&format!("Script {}: {state}", entry.filename));
                        } else {
                            let _ = g.notify(&format!("Failed to toggle {}", entry.filename));
                        }
                    }
                    let fresh = self.luau_scripts_page();
                    if let Some(p) = menu.page_mut() {
                        p.set_rows(fresh.rows);
                    }
                }
            }
        }
        Ok(())
    }

    pub fn toggled(&mut self, g: &Game<'_>, page: u32, id: &str, on: bool) -> Result<()> {
        if page != PAGE_VFS_MANAGER {
            return Ok(());
        }
        match id {
            "vfs_l1" => {
                self.vfs_layer1_enabled = on;
                write_vfs_control_marker(g, self.vfs_layer1_enabled, self.vfs_layer2_enabled, false);
                let _ = g.notify(&format!("VFS Layer 1: {}", if on { "ON" } else { "OFF" }));
            }
            "vfs_l2" => {
                self.vfs_layer2_enabled = on;
                write_vfs_control_marker(g, self.vfs_layer1_enabled, self.vfs_layer2_enabled, false);
                let _ = g.notify(&format!("VFS Layer 2 Stream: {}", if on { "ON" } else { "OFF" }));
            }
            _ => {}
        }
        Ok(())
    }
}
