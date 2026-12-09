//! Paired Anim Player v0.1.0: synced two-ped animation testing & viewing framework for GTA VI.
//!
//! Press **F11** (rebindable in VIper's Key Bindings tab or `mods/viper_paired_anim.toml`) to
//! open the in-game menu. Configure custom animation dictionary & clip names (or `0x...` JOAAT
//! hashes), facial animations, and partner alignment offsets in the VIper launcher UI.

#![no_std]

extern crate alloc;

use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::RefCell;

use viper::menu::{Event, Menu, MenuHandler, Page, Row};
use viper::{Game, Key, Mod, Ped, Result, TaskId, Vec3};
use viper_rt::command::{self, Args, Handle};
use viper_rt::engine::rd;
use viper_rt::hash::joaat;
use viper_rt::link::game_addr;
use viper_rt::sys;

viper::register!(register);

const MAIN: u32 = 0;

// Menu row indices
const ROW_PICK_PARTNER: usize = 0;
const ROW_PLAY_PAIRED: usize = 1;
const ROW_PLAY_PLAYER_ONLY: usize = 2;
const ROW_STOP_ALL: usize = 3;
const ROW_TEST_DICT: usize = 4;
const ROW_LOOP: usize = 5;
const ROW_FREEZE: usize = 6;
const ROW_NO_COLLISION: usize = 7;
const ROW_ALIGN: usize = 8;
const ROW_OFFSET_FWD: usize = 9;
const ROW_OFFSET_SIDE: usize = 10;
const ROW_HEADING_OFF: usize = 11;
const ROW_RATE: usize = 12;

// Verified native command descriptors in game_scarlett_master.exe (1.0.2.1).
// Each handler's `movabs rcx, <hash>` at `id_rva` is verified before invocation.
struct NativeSpec {
    hash: u64,
    fn_rva: u32,
    id_rva: u32,
}

impl NativeSpec {
    fn verify(&self) -> Option<usize> {
        let addr = game_addr(self.id_rva);
        let r = sys::query(addr)?;
        if !r.readable() || addr + 10 > r.base + r.size {
            return None;
        }
        // SAFETY: verified committed and readable via VirtualQuery.
        let bytes: [u8; 10] = unsafe { rd(addr) };
        let mut expected = [0u8; 10];
        expected[0] = 0x48;
        expected[1] = 0xB9;
        expected[2..10].copy_from_slice(&self.hash.to_le_bytes());
        if bytes == expected {
            Some(game_addr(self.fn_rva))
        } else {
            None
        }
    }
}

const N_DOES_ANIM_DICT_EXIST: NativeSpec = NativeSpec {
    hash: 0xF280_EAF2_AC80_BB34,
    fn_rva: 0x0446_8BB0,
    id_rva: 0x0446_8BF3,
};
const N_REQUEST_ANIM_DICT: NativeSpec = NativeSpec {
    hash: 0xCDE0_6B4B_579D_5D52,
    fn_rva: 0x0446_9DE0,
    id_rva: 0x0446_9E19,
};
const N_HAS_ANIM_DICT_LOADED: NativeSpec = NativeSpec {
    hash: 0xFF64_BF35_D800_9017,
    fn_rva: 0x0446_9400,
    id_rva: 0x0446_9443,
};
const N_REMOVE_ANIM_DICT: NativeSpec = NativeSpec {
    hash: 0xAC5C_C2B9_B89C_EBAF,
    fn_rva: 0x0446_9C50,
    id_rva: 0x0446_9C89,
};
const N_PLAY_ENTITY_SCRIPTED_ANIM: NativeSpec = NativeSpec {
    hash: 0xB818_030E_885E_113A,
    fn_rva: 0x044C_15B0,
    id_rva: 0x044C_165D,
};
const N_STOP_ANIM_TASK: NativeSpec = NativeSpec {
    hash: 0x2BF1_5FF5_6800_C95E,
    fn_rva: 0x044C_41A0,
    id_rva: 0x044C_41F0,
};
const N_STOP_ANIM_PLAYBACK: NativeSpec = NativeSpec {
    hash: 0x2DC7_3A2E_11F7_366D,
    fn_rva: 0x044C_4140,
    id_rva: 0x044C_418B,
};
const N_PLAY_FACIAL_ANIM: NativeSpec = NativeSpec {
    hash: 0x5363_FF12_1E19_A357,
    fn_rva: 0x04BD_34E0,
    id_rva: 0x04BD_354A,
};
const N_FREEZE_ENTITY_POSITION: NativeSpec = NativeSpec {
    hash: 0x294E_68AB_8261_0485,
    fn_rva: 0x03C0_8A00,
    id_rva: 0x03C0_8A4B,
};
const N_SET_ENTITY_COLLISION: NativeSpec = NativeSpec {
    hash: 0xF6BA_C473_0990_7DF6,
    fn_rva: 0x03C1_34D0,
    id_rva: 0x03C1_352B,
};
const N_DETACH_ENTITY: NativeSpec = NativeSpec {
    hash: 0x4071_352C_9B32_1629,
    fn_rva: 0x03C0_71E0,
    id_rva: 0x03C0_7233,
};

#[derive(Clone, Copy, Default)]
struct Natives {
    does_exist: usize,
    request_dict: usize,
    has_loaded: usize,
    remove_dict: usize,
    play_scripted: usize,
    stop_task: usize,
    stop_playback: usize,
    play_facial: usize,
    freeze_pos: usize,
    set_collision: usize,
    detach: usize,
}

impl Natives {
    fn resolve() -> Self {
        let n = Self {
            does_exist: N_DOES_ANIM_DICT_EXIST.verify().unwrap_or(0),
            request_dict: N_REQUEST_ANIM_DICT.verify().unwrap_or(0),
            has_loaded: N_HAS_ANIM_DICT_LOADED.verify().unwrap_or(0),
            remove_dict: N_REMOVE_ANIM_DICT.verify().unwrap_or(0),
            play_scripted: N_PLAY_ENTITY_SCRIPTED_ANIM.verify().unwrap_or(0),
            stop_task: N_STOP_ANIM_TASK.verify().unwrap_or(0),
            stop_playback: N_STOP_ANIM_PLAYBACK.verify().unwrap_or(0),
            play_facial: N_PLAY_FACIAL_ANIM.verify().unwrap_or(0),
            freeze_pos: N_FREEZE_ENTITY_POSITION.verify().unwrap_or(0),
            set_collision: N_SET_ENTITY_COLLISION.verify().unwrap_or(0),
            detach: N_DETACH_ENTITY.verify().unwrap_or(0),
        };
        let ok = [
            n.does_exist,
            n.request_dict,
            n.has_loaded,
            n.remove_dict,
            n.play_scripted,
            n.stop_task,
            n.stop_playback,
            n.play_facial,
            n.freeze_pos,
            n.set_collision,
            n.detach,
        ]
        .iter()
        .filter(|&&a| a != 0)
        .count();
        viper::log!("paired-anim: resolved {ok}/11 animation natives");
        n
    }

    fn ready(&self) -> bool {
        self.request_dict != 0 && self.has_loaded != 0 && self.play_scripted != 0
    }

    fn does_dict_exist(&self, dict: u32) -> bool {
        if self.does_exist == 0 || dict == 0 {
            return false;
        }
        let mut a = Args::new();
        a.u32(dict);
        unsafe { command::invoke(self.does_exist, &a, 1) }.bool()
    }

    fn request_anim_dict(&self, dict: u32) {
        if self.request_dict == 0 || dict == 0 {
            return;
        }
        let mut a = Args::new();
        a.u32(dict);
        unsafe { command::invoke(self.request_dict, &a, 0) };
    }

    fn has_anim_dict_loaded(&self, dict: u32) -> bool {
        if self.has_loaded == 0 || dict == 0 {
            return false;
        }
        let mut a = Args::new();
        a.u32(dict);
        unsafe { command::invoke(self.has_loaded, &a, 1) }.bool()
    }

    fn play_scripted_anim(&self, ent: Handle, args_struct: &ScriptedAnimArgs) {
        if self.play_scripted == 0 {
            return;
        }
        let mut a = Args::new();
        a.handle(ent);
        a.ptr(args_struct as *const ScriptedAnimArgs);
        unsafe { command::invoke(self.play_scripted, &a, 0) };
    }

    fn play_facial_anim(&self, ped: Handle, clip: u32, dict: u32) {
        if self.play_facial == 0 || clip == 0 || dict == 0 {
            return;
        }
        let mut a = Args::new();
        a.handle(ped);
        a.u32(clip);
        a.u32(dict);
        unsafe { command::invoke(self.play_facial, &a, 0) };
    }

    fn stop_anim(&self, ent: Handle, dict: u32, clip: u32) {
        if self.stop_task != 0 && dict != 0 && clip != 0 {
            let mut a = Args::new();
            a.handle(ent);
            a.u32(dict);
            a.u32(clip);
            a.f32(-4.0);
            unsafe { command::invoke(self.stop_task, &a, 0) };
        }
        if self.stop_playback != 0 {
            let mut a = Args::new();
            a.handle(ent);
            a.i32(0);
            a.bool(false);
            unsafe { command::invoke(self.stop_playback, &a, 0) };
        }
    }

    fn freeze(&self, ent: Handle, on: bool) {
        if self.freeze_pos == 0 {
            return;
        }
        let mut a = Args::new();
        a.handle(ent);
        a.bool(on);
        unsafe { command::invoke(self.freeze_pos, &a, 0) };
    }

    fn set_collision(&self, ent: Handle, on: bool) {
        if self.set_collision == 0 {
            return;
        }
        let mut a = Args::new();
        a.handle(ent);
        a.bool(on);
        a.bool(true);
        a.bool(false);
        unsafe { command::invoke(self.set_collision, &a, 0) };
    }

    fn detach(&self, ent: Handle) {
        if self.detach == 0 {
            return;
        }
        let mut a = Args::new();
        a.handle(ent);
        a.bool(true);
        a.bool(true);
        unsafe { command::invoke(self.detach, &a, 0) };
    }
}

/// Verified `PLAY_ENTITY_SCRIPTED_ANIM` argument struct (`CTaskScriptedAnimation` ctor `0x144A4E870`).
#[repr(C)]
struct ScriptedAnimArgs {
    _header: u64,          // +0x00
    dict_hash: u32,        // +0x08 (rdi + 0x00)
    clip_hash: u32,        // +0x0C (rdi + 0x04)
    phase: f32,            // +0x10 (rdi + 0x08)
    rate: f32,             // +0x14 (rdi + 0x0C)
    weight: f32,           // +0x18 (rdi + 0x10)
    filter_hash: u32,      // +0x1C (rdi + 0x14)
    blend_in: f32,         // +0x20 (rdi + 0x18)
    blend_out: f32,        // +0x24 (rdi + 0x1C)
    duration_ms: i32,      // +0x28 (rdi + 0x20)
    flags: u64,            // +0x2C (rdi + 0x24, unaligned in game struct — use packed/byte helper)
    priority: u32,         // +0x34 (rdi + 0x2C)
    ptr1: u64,             // +0x38 (rdi + 0x30)
    ptr2: u64,             // +0x40 (rdi + 0x38, also rbx + 0x40)
    ptr3: u64,             // +0x48 (rdi + 0x40)
    start_phase: f32,      // +0x50 (rdi + 0x48)
    _pad0: u32,            // +0x54
    initial_pos: [f32; 4], // +0x58 (rdi + 0x50)
    initial_rot: [f32; 4], // +0x68 (rdi + 0x60)
    _pad1: [u8; 0x10],     // +0x78
    use_initial_pos: u8,   // +0x88 (rdi + 0x80)
    _pad2: [u8; 7],        // +0x89
}

// Because `flags` is at +0x2C (4-byte aligned, not 8-byte), build a raw 0x90-byte buffer with exact offsets.
#[repr(C, align(16))]
struct RawAnimArgs([u8; 0x90]);

impl RawAnimArgs {
    fn build(dict: u32, clip: u32, rate: f32, looping: bool) -> Self {
        let mut buf = [0u8; 0x90];
        let put_u32 = |b: &mut [u8], off: usize, v: u32| b[off..off + 4].copy_from_slice(&v.to_le_bytes());
        let put_i32 = |b: &mut [u8], off: usize, v: i32| b[off..off + 4].copy_from_slice(&v.to_le_bytes());
        let put_f32 = |b: &mut [u8], off: usize, v: f32| b[off..off + 4].copy_from_slice(&v.to_le_bytes());
        let put_u64 = |b: &mut [u8], off: usize, v: u64| b[off..off + 8].copy_from_slice(&v.to_le_bytes());

        // rdi = buf + 8
        put_u32(&mut buf, 0x08, dict);
        put_u32(&mut buf, 0x0C, clip);
        put_f32(&mut buf, 0x10, 0.0); // phase
        put_f32(&mut buf, 0x14, rate); // rate
        put_f32(&mut buf, 0x18, 1.0); // weight
        put_u32(&mut buf, 0x1C, 0); // filter_hash
        put_f32(&mut buf, 0x20, 8.0); // blend_in
        put_f32(&mut buf, 0x24, -8.0); // blend_out
        put_i32(&mut buf, 0x28, -1); // duration_ms (-1 = full/loop)
        put_u64(&mut buf, 0x2C, if looping { 1 } else { 0 }); // AF_LOOPING = 1
        put_u32(&mut buf, 0x34, 0); // priority
        put_f32(&mut buf, 0x50, 0.0); // start_phase
        Self(buf)
    }

    fn as_args(&self) -> &ScriptedAnimArgs {
        // SAFETY: RawAnimArgs is 0x90 bytes, 16-byte aligned, read by game code via raw byte offsets.
        unsafe { &*(self.0.as_ptr() as *const ScriptedAnimArgs) }
    }
}

fn parse_hash_or_name(s: &str) -> u32 {
    let t = s.trim();
    if t.is_empty() {
        return 0;
    }
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        if let Ok(v) = u32::from_str_radix(hex, 16) {
            return v;
        }
    }
    joaat(t)
}

fn parse_f32(s: &str, default: f32) -> f32 {
    s.trim().parse::<f32>().unwrap_or(default)
}

fn parse_bool(s: &str, default: bool) -> bool {
    match s.trim() {
        "true" | "1" | "yes" => true,
        "false" | "0" | "no" => false,
        _ => default,
    }
}

fn wrap_deg(mut d: f32) -> f32 {
    while d < 0.0 {
        d += 360.0;
    }
    while d >= 360.0 {
        d -= 360.0;
    }
    d
}

const RATES: [f32; 5] = [0.25, 0.5, 1.0, 1.5, 2.0];
const HEADINGS: [f32; 4] = [0.0, 90.0, 180.0, 270.0];

struct State {
    natives: Natives,
    partner: Option<Handle>,
    dict_a: String,
    clip_a: String,
    dict_b: String,
    clip_b: String,
    facial_dict: String,
    facial_clip: String,
    offset_fwd: f32,
    offset_side: f32,
    heading_idx: usize,
    rate_idx: usize,
    loop_anim: bool,
    freeze_peds: bool,
    disable_collision: bool,
    align_partner: bool,
    pending_task: Option<TaskId>,
    last_dict_a: u32,
    last_clip_a: u32,
    last_dict_b: u32,
    last_clip_b: u32,
}

impl State {
    fn new() -> Self {
        Self {
            natives: Natives::default(),
            partner: None,
            dict_a: String::new(),
            clip_a: String::new(),
            dict_b: String::new(),
            clip_b: String::new(),
            facial_dict: String::new(),
            facial_clip: String::new(),
            offset_fwd: 0.8,
            offset_side: 0.0,
            heading_idx: 2, // 180 deg face-to-face
            rate_idx: 2,    // 1.0x
            loop_anim: true,
            freeze_peds: true,
            disable_collision: true,
            align_partner: true,
            pending_task: None,
            last_dict_a: 0,
            last_clip_a: 0,
            last_dict_b: 0,
            last_clip_b: 0,
        }
    }

    fn load_from_mod(&mut self, m: &Mod) {
        self.dict_a = m.setting("dict_a").unwrap_or("").trim().to_string();
        self.clip_a = m.setting("clip_a").unwrap_or("").trim().to_string();
        self.dict_b = m.setting("dict_b").unwrap_or("").trim().to_string();
        self.clip_b = m.setting("clip_b").unwrap_or("").trim().to_string();
        self.facial_dict = m.setting("facial_dict").unwrap_or("").trim().to_string();
        self.facial_clip = m.setting("facial_clip").unwrap_or("").trim().to_string();
        if let Some(v) = m.setting("offset_fwd") {
            self.offset_fwd = parse_f32(v, 0.8).clamp(-5.0, 5.0);
        }
        if let Some(v) = m.setting("offset_side") {
            self.offset_side = parse_f32(v, 0.0).clamp(-5.0, 5.0);
        }
        if let Some(v) = m.setting("heading_offset") {
            let h = wrap_deg(parse_f32(v, 180.0));
            self.heading_idx = ((h + 45.0) / 90.0) as usize % 4;
        }
        if let Some(v) = m.setting("rate") {
            let r = parse_f32(v, 1.0);
            let mut best = 2;
            let mut best_d = 999.0;
            for (i, &cand) in RATES.iter().enumerate() {
                let d = (cand - r).abs();
                if d < best_d {
                    best_d = d;
                    best = i;
                }
            }
            self.rate_idx = best;
        }
        if let Some(v) = m.setting("loop_anim") {
            self.loop_anim = parse_bool(v, true);
        }
        if let Some(v) = m.setting("freeze_peds") {
            self.freeze_peds = parse_bool(v, true);
        }
        if let Some(v) = m.setting("disable_collision") {
            self.disable_collision = parse_bool(v, true);
        }
        if let Some(v) = m.setting("align_partner") {
            self.align_partner = parse_bool(v, true);
        }
    }

    fn effective_dict_b(&self) -> &str {
        if self.dict_b.is_empty() {
            &self.dict_a
        } else {
            &self.dict_b
        }
    }

    fn effective_clip_b(&self) -> &str {
        if self.clip_b.is_empty() {
            &self.clip_a
        } else {
            &self.clip_b
        }
    }

    fn rate(&self) -> f32 {
        RATES[self.rate_idx % RATES.len()]
    }

    fn heading_offset(&self) -> f32 {
        HEADINGS[self.heading_idx % HEADINGS.len()]
    }

    fn partner_label(&self) -> String {
        match self.partner {
            Some(h) => format!("Select Partner Ped (Locked: {:X})", h.0[0] & 0xFFFF_FFFF),
            None => String::from("Select Nearest Partner Ped (None)"),
        }
    }

    fn build_rows(&self) -> Vec<Row> {
        let a_lbl = if self.dict_a.is_empty() {
            String::from("(not set — configure in VIper Launcher UI)")
        } else {
            format!("{}/{}", self.dict_a, self.clip_a)
        };
        let mut rows = Vec::with_capacity(14);
        rows.push(
            Row::action(self.partner_label())
                .description("Locks the closest alive NPC within 15m as Ped B (click again to re-pick)"),
        );
        rows.push(
            Row::action("Play Synced Paired Anim")
                .description(format!("Plays Ped A + Ped B together: {a_lbl}")),
        );
        rows.push(
            Row::action("Play Player-Only Anim")
                .description(format!("Quick single-ped test on player: {a_lbl}")),
        );
        rows.push(
            Row::action("Stop Both Anims & Unlock Peds")
                .description("Stops animations, unfreezes, detaches, and restores collision"),
        );
        rows.push(
            Row::action("Check If Anim Dict Exists")
                .description("Calls DOES_ANIM_DICT_EXIST on configured dict_a / dict_b"),
        );
        rows.push(Row::toggle("Loop Animation", self.loop_anim));
        rows.push(Row::toggle("Freeze Both Peds During Playback", self.freeze_peds));
        rows.push(Row::toggle("Disable Collision During Playback", self.disable_collision));
        rows.push(Row::toggle("Align Partner Before Play", self.align_partner));
        rows.push(Row::action(format!(
            "Partner Forward Offset: {:+.1} m (cycle)",
            self.offset_fwd
        )));
        rows.push(Row::action(format!(
            "Partner Side Offset: {:+.1} m (cycle)",
            self.offset_side
        )));
        rows.push(Row::action(format!(
            "Partner Heading Offset: {:.0} deg (cycle)",
            self.heading_offset()
        )));
        rows.push(Row::action(format!(
            "Playback Rate: {:.2}x (cycle)",
            self.rate()
        )));
        rows
    }
}

fn pick_nearest_partner(g: &Game<'_>) -> Option<(Handle, f32)> {
    let me = g.player().ok()?;
    let my_h = me.entity().handle().ok()?;
    let my_pos = me.position().ok()?;
    let mut best: Option<(Handle, f32)> = None;
    for ped in g.peds_near(my_pos, 15.0) {
        if !ped.is_alive() {
            continue;
        }
        let Ok(h) = ped.entity().handle() else { continue };
        if h.0 == my_h.0 {
            continue;
        }
        let Ok(p) = ped.position() else { continue };
        let dx = p.x - my_pos.x;
        let dy = p.y - my_pos.y;
        let dz = p.z - my_pos.z;
        let d2 = dx * dx + dy * dy + dz * dz;
        if best.is_none_or(|(_, bd2)| d2 < bd2) {
            best = Some((h, d2));
        }
    }
    best
}

fn find_ped_by_handle<'a>(g: &'a Game<'a>, target: Handle) -> Option<Ped<'a>> {
    let me = g.player().ok()?;
    let pos = me.position().ok()?;
    for ped in g.peds_near(pos, 50.0) {
        if let Ok(h) = ped.entity().handle() {
            if h.0 == target.0 {
                return Some(ped);
            }
        }
    }
    None
}

fn align_partner_to_player(g: &Game<'_>, st: &State, partner_h: Handle) {
    let Ok(me) = g.player() else { return };
    let Ok(pos) = me.position() else { return };
    let heading = me.heading().unwrap_or(0.0);
    let Some(partner) = find_ped_by_handle(g, partner_h) else { return };

    // GTA heading: 0 = +Y (North), 90 = -X (West).
    let rad = heading.to_radians();
    let (sin_h, cos_h) = (sin_approx(rad), cos_approx(rad));
    let fwd_x = -sin_h;
    let fwd_y = cos_h;
    let right_x = cos_h;
    let right_y = sin_h;

    let target = Vec3::new(
        pos.x + fwd_x * st.offset_fwd + right_x * st.offset_side,
        pos.y + fwd_y * st.offset_fwd + right_y * st.offset_side,
        pos.z,
    );
    let _ = partner.teleport(target);
    let _ = partner.set_heading(wrap_deg(heading + st.heading_offset()));
}

fn sin_approx(mut x: f32) -> f32 {
    const PI: f32 = core::f32::consts::PI;
    const TWO_PI: f32 = 2.0 * PI;
    while x > PI {
        x -= TWO_PI;
    }
    while x < -PI {
        x += TWO_PI;
    }
    let x2 = x * x;
    x * (1.0 - x2 / 6.0 * (1.0 - x2 / 20.0 * (1.0 - x2 / 42.0)))
}

fn cos_approx(x: f32) -> f32 {
    sin_approx(x + core::f32::consts::FRAC_PI_2)
}

fn start_playback(g: &Game<'_>, state: &Rc<RefCell<State>>, paired: bool) {
    let (natives, dict_a, clip_a, dict_b, clip_b, f_dict, f_clip, partner) = {
        let mut st = state.borrow_mut();
        if let Some(id) = st.pending_task.take() {
            g.cancel(id);
        }
        let da = parse_hash_or_name(&st.dict_a);
        let ca = parse_hash_or_name(&st.clip_a);
        let db = parse_hash_or_name(st.effective_dict_b());
        let cb = parse_hash_or_name(st.effective_clip_b());
        let fd = parse_hash_or_name(&st.facial_dict);
        let fc = parse_hash_or_name(&st.facial_clip);
        (st.natives, da, ca, db, cb, fd, fc, st.partner)
    };

    if !natives.ready() {
        let _ = g.notify("Paired Anim: animation natives not resolved on this build");
        return;
    }
    if dict_a == 0 || clip_a == 0 {
        let _ = g.notify("Set dict_a & clip_a in the VIper Launcher UI first!");
        return;
    }
    if paired && partner.is_none() {
        let _ = g.notify("Pick a Partner Ped first (row 1)!");
        return;
    }

    if !natives.does_dict_exist(dict_a) {
        let _ = g.notify(&format!("Anim dict A (0x{dict_a:08X}) does not exist"));
        viper::log!("paired-anim: DOES_ANIM_DICT_EXIST(0x{dict_a:08X}) == false");
        return;
    }
    if paired && dict_b != dict_a && !natives.does_dict_exist(dict_b) {
        let _ = g.notify(&format!("Anim dict B (0x{dict_b:08X}) does not exist"));
        viper::log!("paired-anim: DOES_ANIM_DICT_EXIST(0x{dict_b:08X}) == false");
        return;
    }

    natives.request_anim_dict(dict_a);
    if paired && dict_b != dict_a {
        natives.request_anim_dict(dict_b);
    }
    if f_dict != 0 && f_clip != 0 {
        natives.request_anim_dict(f_dict);
    }

    let state_cl = Rc::clone(state);
    let tries = Rc::new(RefCell::new(0u32));
    let task = g.every(50, move |g| {
        let mut t = tries.borrow_mut();
        *t += 1;
        let loaded_a = natives.has_anim_dict_loaded(dict_a);
        let loaded_b = !paired || dict_b == dict_a || natives.has_anim_dict_loaded(dict_b);
        if loaded_a && loaded_b {
            let mut st = state_cl.borrow_mut();
            st.pending_task = None;
            st.last_dict_a = dict_a;
            st.last_clip_a = clip_a;
            st.last_dict_b = dict_b;
            st.last_clip_b = clip_b;

            let Ok(me) = g.player() else { return Ok(viper::Flow::Stop) };
            let Ok(my_h) = me.entity().handle() else { return Ok(viper::Flow::Stop) };

            if paired {
                if let Some(ph) = partner {
                    if st.align_partner {
                        align_partner_to_player(g, &st, ph);
                    }
                    if st.disable_collision {
                        natives.set_collision(my_h, false);
                        natives.set_collision(ph, false);
                    }
                    if st.freeze_peds {
                        natives.freeze(my_h, true);
                        natives.freeze(ph, true);
                    }
                    let raw_a = RawAnimArgs::build(dict_a, clip_a, st.rate(), st.loop_anim);
                    let raw_b = RawAnimArgs::build(dict_b, clip_b, st.rate(), st.loop_anim);
                    natives.play_scripted_anim(my_h, raw_a.as_args());
                    natives.play_scripted_anim(ph, raw_b.as_args());
                    if f_dict != 0 && f_clip != 0 && natives.has_anim_dict_loaded(f_dict) {
                        natives.play_facial_anim(my_h, f_clip, f_dict);
                        natives.play_facial_anim(ph, f_clip, f_dict);
                    }
                    let _ = g.notify("Paired Anim: playing synced on Ped A + Ped B");
                }
            } else {
                if st.freeze_peds {
                    natives.freeze(my_h, true);
                }
                let raw_a = RawAnimArgs::build(dict_a, clip_a, st.rate(), st.loop_anim);
                natives.play_scripted_anim(my_h, raw_a.as_args());
                if f_dict != 0 && f_clip != 0 && natives.has_anim_dict_loaded(f_dict) {
                    natives.play_facial_anim(my_h, f_clip, f_dict);
                }
                let _ = g.notify("Paired Anim: playing on Player");
            }
            return Ok(viper::Flow::Stop);
        }
        if *t >= 60 {
            let mut st = state_cl.borrow_mut();
            st.pending_task = None;
            let _ = g.notify("Paired Anim: timed out loading anim dict");
            return Ok(viper::Flow::Stop);
        }
        Ok(viper::Flow::Continue)
    });
    state.borrow_mut().pending_task = Some(task);
}

fn stop_all(g: &Game<'_>, st: &mut State) {
    if let Some(id) = st.pending_task.take() {
        g.cancel(id);
    }
    let n = st.natives;
    if let Ok(me) = g.player() {
        if let Ok(h) = me.entity().handle() {
            n.stop_anim(h, st.last_dict_a, st.last_clip_a);
            n.detach(h);
            n.freeze(h, false);
            n.set_collision(h, true);
        }
    }
    if let Some(ph) = st.partner {
        n.stop_anim(ph, st.last_dict_b, st.last_clip_b);
        n.detach(ph);
        n.freeze(ph, false);
        n.set_collision(ph, true);
    }
}

struct PairedAnimMenu {
    state: Rc<RefCell<State>>,
}

impl PairedAnimMenu {
    fn refresh(&self, menu: &mut Menu) {
        let rows = self.state.borrow().build_rows();
        if let Some(p) = menu.page_mut() {
            p.set_rows(rows);
        }
    }
}

impl MenuHandler for PairedAnimMenu {
    fn open(&mut self, _g: &Game<'_>) -> Result<Page> {
        let rows = self.state.borrow().build_rows();
        Ok(Page::new(MAIN, "Paired Anim Player v0.1", rows))
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        match event {
            Event::Selected {
                page: MAIN,
                row: ROW_PICK_PARTNER,
            } => {
                if let Some((h, d2)) = pick_nearest_partner(g) {
                    self.state.borrow_mut().partner = Some(h);
                    let _ = g.notify(&format!("Partner locked ({:.1}m away)", sqrt_approx(d2)));
                } else {
                    self.state.borrow_mut().partner = None;
                    let _ = g.notify("No alive NPC found within 15m");
                }
                self.refresh(menu);
            }
            Event::Selected {
                page: MAIN,
                row: ROW_PLAY_PAIRED,
            } => {
                start_playback(g, &self.state, true);
            }
            Event::Selected {
                page: MAIN,
                row: ROW_PLAY_PLAYER_ONLY,
            } => {
                start_playback(g, &self.state, false);
            }
            Event::Selected {
                page: MAIN,
                row: ROW_STOP_ALL,
            } => {
                stop_all(g, &mut self.state.borrow_mut());
                let _ = g.notify("Paired Anim: stopped & unlocked peds");
            }
            Event::Selected {
                page: MAIN,
                row: ROW_TEST_DICT,
            } => {
                let st = self.state.borrow();
                let da = parse_hash_or_name(&st.dict_a);
                let ok_a = st.natives.does_dict_exist(da);
                let _ = g.notify(&format!("Dict A (0x{da:08X}) exists: {ok_a}"));
                viper::log!("paired-anim: check dict_a='{}' (0x{da:08X}) -> {ok_a}", st.dict_a);
            }
            Event::Toggled {
                page: MAIN,
                row: ROW_LOOP,
                on,
            } => {
                self.state.borrow_mut().loop_anim = on;
                self.refresh(menu);
            }
            Event::Toggled {
                page: MAIN,
                row: ROW_FREEZE,
                on,
            } => {
                self.state.borrow_mut().freeze_peds = on;
                self.refresh(menu);
            }
            Event::Toggled {
                page: MAIN,
                row: ROW_NO_COLLISION,
                on,
            } => {
                self.state.borrow_mut().disable_collision = on;
                self.refresh(menu);
            }
            Event::Toggled {
                page: MAIN,
                row: ROW_ALIGN,
                on,
            } => {
                self.state.borrow_mut().align_partner = on;
                self.refresh(menu);
            }
            Event::Selected {
                page: MAIN,
                row: ROW_OFFSET_FWD,
            } => {
                let mut st = self.state.borrow_mut();
                st.offset_fwd = if st.offset_fwd >= 2.0 { -1.0 } else { st.offset_fwd + 0.2 };
                drop(st);
                self.refresh(menu);
            }
            Event::Selected {
                page: MAIN,
                row: ROW_OFFSET_SIDE,
            } => {
                let mut st = self.state.borrow_mut();
                st.offset_side = if st.offset_side >= 1.4 { -1.4 } else { st.offset_side + 0.2 };
                drop(st);
                self.refresh(menu);
            }
            Event::Selected {
                page: MAIN,
                row: ROW_HEADING_OFF,
            } => {
                let mut st = self.state.borrow_mut();
                st.heading_idx = (st.heading_idx + 1) % HEADINGS.len();
                drop(st);
                self.refresh(menu);
            }
            Event::Selected {
                page: MAIN,
                row: ROW_RATE,
            } => {
                let mut st = self.state.borrow_mut();
                st.rate_idx = (st.rate_idx + 1) % RATES.len();
                drop(st);
                self.refresh(menu);
            }
            _ => {}
        }
        Ok(())
    }
}

fn sqrt_approx(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    let mut g = x * 0.5;
    for _ in 0..6 {
        g = 0.5 * (g + x / g);
    }
    g
}

fn register(m: &mut Mod) {
    let mut initial = State::new();
    initial.load_from_mod(m);
    let state = Rc::new(RefCell::new(initial));
    let s_start = Rc::clone(&state);
    m.on_start(move |_g| {
        s_start.borrow_mut().natives = Natives::resolve();
        Ok(())
    });

    let s_menu = Rc::clone(&state);
    m.menu(Key::F11, PairedAnimMenu { state: s_menu });
}
