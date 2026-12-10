//! On-screen Keyboard & Mouse key-hint substitution for GTA VI (Scarlett 1.0.2.1).
//!
//! Hooks `TEXT_GET_STRING` (`0x010F_BF80`) and rewrites RAGE `~INPUT_*~`, `~PAD_*~`,
//! and `~INPUTGROUP_*~` button prompt tokens into the active Keyboard & Mouse binding
//! (e.g. `[F]`, `[Space]`, `[Tab]`, `[Q]`, `[R]`, `[LMB]`, `[RMB]`, `[W]`, `[S]`).
//!
//! It also rewrites the game's HUD prompt list (the bottom-right UI prompts: pickups, phone
//! "Select / Exit", fight "tap" prompts...). Those draw an Xbox glyph from the prompt's action
//! (`INPUTHC_0x<action hash>`), and this Xbox build has no keyboard glyphs (the source → icon
//! table `sub_141B4E7C0` only covers pad sources), so under K&M the glyph string is cleared and
//! the key label is put in front of the prompt text instead (`[E] Pick Up`).
//!
//! Labels follow the contextual mappings in `kbm::evaluate_with`: the weapon pickup prompt shows
//! the interact key, the body pickup prompt the phone key, and the phone's exit prompt Esc.
//!
//! Automatically switches back to native Xbox glyphs whenever a physical controller
//! is used (`kbm::is_kbm_active()`).

use alloc::string::String;

use crate::kbm::{bind_contradicts, bind_for_pad, Bind, KeyBindings, Layout, PadSource, PlayContext, PromptState};
use crate::keycap_art::KeycapId;

/// Maps a native GTA VI Xbox `Main_Button_%d` icon ID (from `sub_141B4E7C0` / `PARSE_GLYPH`)
/// to the active stylized Keyboard & Mouse [`KeycapId`] for the current bindings, play context,
/// and live HUD prompt state.
pub fn keycap_for_xbox_button(
    icon_id: u32,
    b: &KeyBindings,
    ctx: PlayContext,
    prompts: PromptState,
) -> Option<KeycapId> {
    let menu = matches!(ctx, PlayContext::Menu);
    let foot = matches!(ctx, PlayContext::OnFoot { .. });
    let in_world = !menu;
    let phone_exit = prompts.phone() && in_world;
    let pickup_weapon = prompts.pickup_weapon && foot && !prompts.phone();
    let pickup_body = prompts.pickup_body && foot && !prompts.phone();

    let label = match icon_id {
        // D-Pad Up / Down / Left / Right (from 0x619d170[0..4] = [4, 7, 5, 6])
        4 => match ctx {
            PlayContext::Menu => b.phone_up.label().or(Some("Up")),
            PlayContext::OnFoot { .. } | PlayContext::Vehicle { .. } => {
                if b.phone_open != Bind::None {
                    b.phone_open.label()
                } else {
                    b.phone_up.label().or(Some("Up"))
                }
            }
        },
        5 => match ctx {
            PlayContext::Menu => b.phone_left.label().or(Some("Left")),
            PlayContext::OnFoot { .. } | PlayContext::Vehicle { .. } => b.special.label(),
        },
        6 => match ctx {
            PlayContext::Menu => b.phone_right.label().or(Some("Right")),
            PlayContext::OnFoot { .. } => b.interact.label(),
            PlayContext::Vehicle { .. } => b.veh_headlights.label(),
        },
        7 => match ctx {
            PlayContext::Menu => b.phone_down.label().or(Some("Down")),
            PlayContext::OnFoot { .. } | PlayContext::Vehicle { .. } => b.character_wheel.label(),
        },
        // D-Pad multi-direction icons
        8 => Some("Up/Down"),
        9 => Some("Left/Right"),
        10 | 11 => Some("Arrows"),
        // Left Stick (0x619d150[0..4] = [14,15,12,13], 0x619d170[16..18] = [19,18])
        12..=15 | 17..=20 => {
            if menu {
                Some("Arrows")
            } else if (b.move_forward, b.move_back, b.move_left, b.move_right)
                == (Bind::W, Bind::S, Bind::A, Bind::D)
            {
                Some("WASD")
            } else {
                Some("Arrows")
            }
        }
        // L3, the left stick click (0x619d170[10] = 16; the map's Recenter hint shows it)
        16 => match ctx {
            PlayContext::Menu => b.menu_lstick.label(),
            PlayContext::Vehicle { .. } => b.veh_horn.label(),
            PlayContext::OnFoot { .. } => b.sprint.label(),
        },
        // Right Stick (0x619d150[4..8] = [23,24,21,22], 0x619d170[18..20] = [28,27])
        21..=24 | 26..=29 => Some("Mouse"),
        // R3, the right stick click (0x619d170[13] = 25; the map's 2D View hint shows it)
        25 => match ctx {
            PlayContext::Menu => b.menu_rstick.label(),
            PlayContext::Vehicle { .. } => b.veh_look_behind.label(),
            PlayContext::OnFoot { .. } => b.look_behind.label(),
        },
        // A button (0x619d170[6] = 30)
        30 => match ctx {
            PlayContext::Menu => b.menu_select.label(),
            PlayContext::OnFoot { .. } if prompts.phone() => {
                b.phone_accept.label().or_else(|| b.menu_select.label())
            }
            PlayContext::OnFoot { .. } => b.jump.label(),
            PlayContext::Vehicle { .. } => b.veh_handbrake.label(),
        },
        // B button (0x619d170[5] = 31)
        31 if phone_exit => b.pause.label().or_else(|| b.phone_back.label()),
        31 => match ctx {
            PlayContext::Menu => b.menu_back.label(),
            PlayContext::OnFoot { .. } => b.crouch.label(),
            PlayContext::Vehicle { .. } => b.menu_back.label(),
        },
        // X button (0x619d170[7] = 32)
        32 => match ctx {
            PlayContext::Menu => b.menu_x.label(),
            PlayContext::OnFoot { armed: true, .. } => b.reload.label(),
            PlayContext::OnFoot { armed: false, .. } => b.aim.label(),
            PlayContext::Vehicle { .. } => b.veh_weapon_cycle.label(),
        },
        // Y button (0x619d170[4] = 33)
        33 if pickup_body => b.phone_open.label(),
        33 if menu => b.menu_y.label(),
        33 => b.enter_vehicle.label(),
        // LB (0x619d170[8] = 34)
        34 if pickup_weapon => b.interact.label(),
        34 => match ctx {
            PlayContext::Menu => b.menu_tab_left.label(),
            PlayContext::Vehicle { .. } => b.veh_aim.label(),
            PlayContext::OnFoot { .. } => b.weapon_wheel.label(),
        },
        // LT (0x619d170[9] = 35)
        35 => match ctx {
            PlayContext::Vehicle { .. } => b.veh_brake.label(),
            PlayContext::Menu | PlayContext::OnFoot { .. } => b.aim.label(),
        },
        // RB (0x619d170[11] = 36)
        36 => match ctx {
            PlayContext::Menu => b.menu_tab_right.label(),
            PlayContext::Vehicle { .. } => b.veh_shoot.label(),
            PlayContext::OnFoot { .. } => b.cover.label(),
        },
        // RT (0x619d170[12] = 37)
        37 => match ctx {
            PlayContext::Vehicle { .. } => b.veh_accel.label(),
            PlayContext::Menu | PlayContext::OnFoot { .. } => b.shoot.label(),
        },
        // View and Menu (0x619d170[15] = 38, [14] = 39). Which is which is not confirmed in the
        // game yet (the stick clicks were mislabelled here before, as View / Menu).
        38 => b.map.label(),
        39 => b.pause.label(),
        // LB+RB bumpers combo
        40 | 41 if menu => {
            if (b.menu_tab_left, b.menu_tab_right) == (Bind::Q, Bind::E) {
                Some("Q/E")
            } else {
                b.menu_tab_left.label()
            }
        }
        _ => return None,
    }?;

    KeycapId::from_label(label)
}

/// What each Xbox prompt icon id is on the pad. Seen in the game: 30-33 are A, B, X, Y, 34/36 the
/// bumpers (`INPUT_FRONTEND_LB/RB`), 16 and 25 the stick clicks (the map's Recenter / 2D View hints
/// show L3 / R3 there). `None` for ids not pinned down yet: those keep the hand-written choice.
pub fn pad_source_for_icon(icon_id: u32) -> Option<PadSource> {
    Some(match icon_id {
        4 => PadSource::UP,
        5 => PadSource::LEFT,
        6 => PadSource::RIGHT,
        7 => PadSource::DOWN,
        16 => PadSource::LS,
        25 => PadSource::RS,
        30 => PadSource::A,
        31 => PadSource::B,
        32 => PadSource::X,
        33 => PadSource::Y,
        34 => PadSource::LB,
        35 => PadSource::LeftTrigger,
        36 => PadSource::RB,
        37 => PadSource::RightTrigger,
        _ => return None,
    })
}

/// The keycap for an Xbox icon: the key the input layer turns into that pad button in `ctx`. The
/// hand-written choice ([`keycap_for_xbox_button`]) is kept unless the input layer shows it drives a
/// different pad button there ([`bind_contradicts`]); it picks the friendliest of several keys
/// (T over Up for the phone). Otherwise any bound key that produces the button.
pub fn keycap_for_icon(icon_id: u32, b: &KeyBindings, ctx: PlayContext, prompts: PromptState) -> Option<KeycapId> {
    let preferred = keycap_for_xbox_button(icon_id, b, ctx, prompts);
    let Some(src) = pad_source_for_icon(icon_id) else {
        return preferred;
    };
    if let Some(k) = preferred {
        let bound = b.all_binds().into_iter().find(|bind| bind.label().and_then(KeycapId::from_label) == Some(k));
        match bound {
            Some(bind) if !bind_contradicts(b, ctx, prompts, bind, src) => return Some(k),
            // Group icons (WASD, Mouse, Q/E) aren't single bindings: keep them.
            None => return Some(k),
            Some(_) => {}
        }
    }
    bind_for_pad(b, ctx, prompts, src)
        .and_then(Bind::label)
        .and_then(KeycapId::from_label)
}

/// Maps a single RAGE prompt token (`INPUT_*`, `PAD_*`, or `INPUTGROUP_*`) to the
/// currently bound Keyboard & Mouse key label for `(bindings, ctx)`.
fn label_for_single_token(
    token: &str,
    b: &KeyBindings,
    ctx: PlayContext,
    prompts: PromptState,
) -> Option<&'static str> {
    let foot = matches!(ctx, PlayContext::OnFoot { .. });
    let menu = matches!(ctx, PlayContext::Menu);
    let in_world = !menu;
    // The phone's exit prompt: Esc (the aim key closes it too).
    let phone_exit = prompts.phone() && in_world;
    let pickup_weapon = prompts.pickup_weapon && foot && !prompts.phone();
    let pickup_body = prompts.pickup_body && foot && !prompts.phone();

    let mv_all = if (b.move_forward, b.move_back, b.move_left, b.move_right)
        == (Bind::W, Bind::S, Bind::A, Bind::D)
    {
        "WASD"
    } else if (b.move_forward, b.move_back, b.move_left, b.move_right)
        == (Bind::Up, Bind::Down, Bind::Left, Bind::Right)
    {
        "Arrows"
    } else {
        b.move_forward.label().unwrap_or("Move")
    };

    let melee_label = if b.layout == Layout::Default && b.melee_attack == Bind::V {
        b.shoot.label()
    } else if b.layout == Layout::LeftHanded && b.melee_attack == Bind::Enter {
        b.shoot.label()
    } else {
        b.melee_attack.label()
    };

    let grapple_label = if b.layout == Layout::LeftHanded {
        b.melee_attack.label()
    } else {
        b.enter_vehicle.label()
    };

    let bumpers_label = if (b.menu_tab_left, b.menu_tab_right) == (Bind::Q, Bind::E) {
        Some("Q/E")
    } else {
        b.menu_tab_left.label().or_else(|| b.menu_tab_right.label())
    };

    let phone_open_label = if b.phone_up == Bind::Up && b.phone_open == Bind::T {
        Some("Up / T")
    } else {
        b.phone_open.label().or_else(|| b.phone_up.label())
    };

    match token {
        // --- Input groups ---
        "INPUTGROUP_MOVE"
        | "INPUTGROUP_SCRIPT_LSTICK_ALL"
        | "INPUTGROUP_FRONTEND_LSTICK_ALL" => Some(mv_all),
        "INPUTGROUP_LOOK"
        | "INPUTGROUP_WHEEL"
        | "INPUTGROUP_SCRIPT_RSTICK_ALL"
        | "INPUTGROUP_FRONTEND_RSTICK_ALL" => Some("Mouse"),
        "INPUTGROUP_SCRIPT_DPAD_ALL" | "INPUTGROUP_FRONTEND_DPAD_ALL" => Some("Arrows"),
        "INPUTGROUP_SCRIPT_DPAD_UD" | "INPUTGROUP_FRONTEND_DPAD_UD" => Some("Up/Down"),
        "INPUTGROUP_SCRIPT_DPAD_LR" | "INPUTGROUP_FRONTEND_DPAD_LR" => Some("Left/Right"),
        "INPUTGROUP_FRONTEND_BUMPERS" | "INPUTGROUP_SCRIPT_BUMPERS" if menu => bumpers_label,

        // --- Combat / Mouse ---
        "INPUT_ATTACK" | "INPUT_ATTACK2" => b.shoot.label(),
        "INPUT_AIM" | "INPUT_ACCURATE_AIM" => b.aim.label(),
        "INPUT_RELOAD" => b.reload.label(),
        "INPUT_MELEE_ATTACK"
        | "INPUT_MELEE_ATTACK_LIGHT"
        | "INPUT_MELEE_ATTACK_HEAVY"
        | "INPUT_MELEE_ATTACK1"
        | "INPUT_MELEE_ATTACK2" => melee_label,
        "INPUT_MELEE_BLOCK" => b.melee_block.label(),
        "INPUT_MELEE_GRAPPLE" | "INPUT_MELEE_ATTACK_ALTERNATE" => grapple_label,
        "INPUT_INTERACT_LOCKON" => b.aim.label(),
        "INPUT_AIM_SWITCH_SHOULDER" | "INPUT_SWITCH_SHOULDER" => b.switch_shoulder.label(),
        "INPUT_QUICK_SWAP_WEAPON" => b.enter_vehicle.label(),
        "INPUT_SNIPER_ZOOM_IN"
        | "INPUT_SNIPER_ZOOM_IN_ONLY"
        | "INPUT_SNIPER_ZOOM_IN_SECONDARY"
        | "INPUT_SELECT_NEXT_WEAPON"
        | "INPUT_NEXT_WEAPON" => b.sniper_zoom_in.label(),
        "INPUT_SNIPER_ZOOM_OUT"
        | "INPUT_SNIPER_ZOOM_OUT_ONLY"
        | "INPUT_SNIPER_ZOOM_OUT_SECONDARY"
        | "INPUT_SELECT_PREV_WEAPON"
        | "INPUT_PREV_WEAPON" => b.sniper_zoom_out.label(),
        "INPUT_SNIPER_ZOOM" => {
            if b.sniper_zoom_in == Bind::WheelUp && b.sniper_zoom_out == Bind::WheelDown {
                Some("Scroll")
            } else {
                b.sniper_zoom_in.label()
            }
        }

        // --- On-foot / Swimming / Parachute ---
        "INPUT_MOVE_UP_ONLY" => b.move_forward.label(),
        "INPUT_MOVE_DOWN_ONLY" => b.move_back.label(),
        "INPUT_MOVE_LEFT_ONLY" => b.move_left.label(),
        "INPUT_MOVE_RIGHT_ONLY" => b.move_right.label(),
        "INPUT_JUMP" | "INPUT_CLIMB" => b.jump.label(),
        "INPUT_SPRINT" => b.sprint.label(),
        "INPUT_DUCK" => b.crouch.label(),
        "INPUT_DIVE" => b.dive.label(),
        "INPUT_COVER" => b.cover.label(),
        "INPUT_OPEN_WHEEL_MENU" | "INPUT_SELECT_WEAPON" | "INPUT_WEAPON_WHEEL_NEXT" => {
            b.weapon_wheel.label()
        }
        "INPUT_LOOK_BEHIND" => b.look_behind.label(),
        "INPUT_CONTEXT" | "INPUT_CONTEXT_SECONDARY" | "INPUT_TALK" => b.interact.label(),
        "INPUT_PICKUP" => b.interact.label(),
        "INPUT_PICKUP_CARRIABLE"
        | "INPUT_PICKUP_CARRIABLE2"
        | "INPUT_PICKUP_CARRIABLE_FROM_PARENT" => b.phone_open.label(),
        "INPUT_ENTER" | "INPUT_PARACHUTE_DETACH" => b.enter_vehicle.label(),
        "INPUT_CONTEXT_A" => b.jump.label(),
        "INPUT_CONTEXT_B" => b.crouch.label(),
        "INPUT_CONTEXT_X" => b.reload.label(),
        "INPUT_CONTEXT_Y" => b.enter_vehicle.label(),
        "INPUT_CONTEXT_LT" => b.aim.label(),
        "INPUT_CONTEXT_RT" => b.shoot.label(),
        "INPUT_PARACHUTE_DEPLOY" => b.jump.label(),
        "INPUT_PARACHUTE_BRAKE_LEFT" => {
            if b.layout == Layout::LeftHanded {
                Some("Num4")
            } else {
                b.cover.label()
            }
        }
        "INPUT_PARACHUTE_BRAKE_RIGHT" => {
            if b.layout == Layout::LeftHanded {
                Some("Num6")
            } else {
                b.interact.label()
            }
        }
        "INPUT_DETONATE" => b.special.label(),
        "INPUT_NEXT_CAMERA" => b.camera_switch.label(),

        // --- Vehicle / Bicycle ---
        "INPUT_VEH_ACCELERATE" | "INPUT_VEH_MOVE_UP_ONLY" => b.veh_accel.label(),
        "INPUT_VEH_BRAKE" | "INPUT_VEH_MOVE_DOWN_ONLY" => b.veh_brake.label(),
        "INPUT_VEH_MOVE_LEFT_ONLY" => b.veh_steer_left.label(),
        "INPUT_VEH_MOVE_RIGHT_ONLY" => b.veh_steer_right.label(),
        "INPUT_VEH_HANDBRAKE" => b.veh_handbrake.label(),
        "INPUT_VEH_EXIT" => b.enter_vehicle.label(),
        "INPUT_VEH_AIM" | "INPUT_VEH_PASSENGER_AIM" => b.veh_aim.label(),
        "INPUT_VEH_ATTACK"
        | "INPUT_VEH_ATTACK2"
        | "INPUT_VEH_PASSENGER_ATTACK"
        | "INPUT_VEH_GUN_TRIGGER" => b.veh_shoot.label(),
        "INPUT_VEH_SELECT_NEXT_WEAPON" | "INPUT_VEH_SELECT_PREV_WEAPON" => {
            b.veh_weapon_cycle.label()
        }
        "INPUT_VEH_HORN" => b.veh_horn.label(),
        "INPUT_VEH_HEADLIGHT" => b.veh_headlights.label(),
        "INPUT_VEH_DUCK" => b.veh_melee.label(),
        "INPUT_VEH_LOOK_BEHIND" => b.veh_look_behind.label(),
        "INPUT_VEH_INDICATOR_LEFT" => b.veh_indicator_left.label(),
        "INPUT_VEH_INDICATOR_RIGHT" => b.veh_indicator_right.label(),
        "INPUT_VEH_PUSHBIKE_SPRINT" | "INPUT_VEH_PUSHBIKE_PEDAL" => b.sprint.label(),
        "INPUT_VEH_PUSHBIKE_FRONT_BRAKE" => {
            if b.layout == Layout::Classic {
                b.veh_aim.label()
            } else {
                b.veh_handbrake.label()
            }
        }
        "INPUT_VEH_RADIO_WHEEL" | "INPUT_VEH_NEXT_RADIO" => b.veh_radio_next.label(),
        "INPUT_VEH_PREV_RADIO" => b.veh_radio_prev.label().or_else(|| b.veh_radio_next.label()),

        // --- Global / Phone / Menus ---
        "INPUT_MAP" | "INPUT_HUD_SPECIAL" | "INPUT_MULTIPLAYER_INFO" => b.map.label(),
        "INPUT_PHONE" => phone_open_label,
        "INPUT_PHONE_SELECT" | "INPUT_CELLPHONE_SELECT" => {
            b.phone_accept.label().or_else(|| b.menu_select.label())
        }
        "INPUT_PHONE_CANCEL" | "INPUT_CELLPHONE_CANCEL" => b
            .pause
            .label()
            .or_else(|| b.phone_back.label())
            .or_else(|| b.menu_back.label()),
        "INPUT_PHONE_UP" | "INPUT_CELLPHONE_UP" => b.phone_up.label().or(Some("Up")),
        "INPUT_PHONE_DOWN" | "INPUT_CELLPHONE_DOWN" => b.phone_down.label().or(Some("Down")),
        "INPUT_PHONE_LEFT" | "INPUT_CELLPHONE_LEFT" => b.phone_left.label().or(Some("Left")),
        "INPUT_PHONE_RIGHT" | "INPUT_CELLPHONE_RIGHT" => b.phone_right.label().or(Some("Right")),
        "INPUT_CHARACTER_WHEEL" | "INPUT_SELECT_CHARACTER_MICHAEL" => b.character_wheel.label(),
        "INPUT_FRONTEND_PAUSE" | "INPUT_FRONTEND_PAUSE_ALTERNATE" => b.pause.label(),
        "INPUT_GAME_MENU_ACCEPT" if in_world => {
            b.phone_accept.label().or_else(|| b.menu_select.label())
        }
        "INPUT_FRONTEND_ACCEPT" | "INPUT_GAME_MENU_ACCEPT" | "INPUT_SKIP_CUTSCENE" => {
            b.menu_select.label()
        }
        "INPUT_FRONTEND_CANCEL" | "INPUT_GAME_MENU_CANCEL" if phone_exit => {
            b.pause.label().or_else(|| b.menu_back.label())
        }
        "INPUT_FRONTEND_CANCEL" | "INPUT_GAME_MENU_CANCEL" => b.menu_back.label(),
        "INPUT_FRONTEND_UP" | "INPUT_GAME_MENU_UP" => b.phone_up.label().or(Some("Up")),
        "INPUT_FRONTEND_DOWN" | "INPUT_GAME_MENU_DOWN" => b.phone_down.label().or(Some("Down")),
        "INPUT_FRONTEND_LEFT" | "INPUT_GAME_MENU_LEFT" => b.phone_left.label().or(Some("Left")),
        "INPUT_FRONTEND_RIGHT" | "INPUT_GAME_MENU_RIGHT" => b.phone_right.label().or(Some("Right")),
        // Front-end menus (pause footer, map, profile): the menu-only keys of `evaluate_with`.
        "INPUT_FRONTEND_X" | "INPUT_GAME_MENU_OPTION" if menu => b.menu_x.label(),
        "INPUT_FRONTEND_Y" | "INPUT_GAME_MENU_EXTRA_OPTION" if menu => b.menu_y.label(),
        "INPUT_FRONTEND_LB" if menu => b.menu_tab_left.label(),
        "INPUT_FRONTEND_RB" if menu => b.menu_tab_right.label(),
        "INPUT_FRONTEND_LS" if menu => b.menu_lstick.label(),
        "INPUT_FRONTEND_RS" if menu => b.menu_rstick.label(),
        "INPUT_FRONTEND_SELECT" => b.map.label(),
        "INPUT_FRONTEND_X" | "INPUT_GAME_MENU_OPTION" => b.reload.label(),
        "INPUT_FRONTEND_Y" | "INPUT_GAME_MENU_EXTRA_OPTION" if pickup_body => b.phone_open.label(),
        "INPUT_FRONTEND_Y" | "INPUT_GAME_MENU_EXTRA_OPTION" => b.enter_vehicle.label(),
        "INPUT_FRONTEND_LB" if pickup_weapon => b.interact.label(),
        "INPUT_FRONTEND_LB" => b.weapon_wheel.label(),
        "INPUT_FRONTEND_RB" => b.cover.label(),
        "INPUT_FRONTEND_LS" => b.sprint.label(),
        "INPUT_FRONTEND_RS" => b.look_behind.label(),

        // --- Script pad aliases & raw Xbox PAD_* tokens (context-sensitive!) ---
        "PAD_A" | "PAD_A_BUTTON" | "INPUT_SCRIPT_RDOWN" => match ctx {
            PlayContext::Menu => b.menu_select.label(),
            PlayContext::OnFoot { .. } => b.jump.label(),
            PlayContext::Vehicle { .. } => b.veh_handbrake.label(),
        },
        "PAD_B" | "PAD_B_BUTTON" | "INPUT_SCRIPT_RRIGHT" if phone_exit => {
            b.pause.label().or_else(|| b.phone_back.label())
        }
        "PAD_B" | "PAD_B_BUTTON" | "INPUT_SCRIPT_RRIGHT" => match ctx {
            PlayContext::Menu => b.menu_back.label(),
            PlayContext::OnFoot { .. } => b.crouch.label(),
            PlayContext::Vehicle { .. } => b.menu_back.label(),
        },
        "PAD_X" | "PAD_X_BUTTON" | "INPUT_SCRIPT_RLEFT" => match ctx {
            PlayContext::Menu => b.menu_x.label(),
            PlayContext::OnFoot { armed: true, .. } => b.reload.label(),
            PlayContext::OnFoot { armed: false, .. } => b.aim.label(),
            PlayContext::Vehicle { .. } => b.veh_weapon_cycle.label(),
        },
        "PAD_Y" | "PAD_Y_BUTTON" | "INPUT_SCRIPT_RUP" if pickup_body => b.phone_open.label(),
        "PAD_Y" | "PAD_Y_BUTTON" | "INPUT_SCRIPT_RUP" if menu => b.menu_y.label(),
        "PAD_Y" | "PAD_Y_BUTTON" | "INPUT_SCRIPT_RUP" => b.enter_vehicle.label(),
        "PAD_LB" | "PAD_L1" | "INPUT_SCRIPT_LB" if pickup_weapon => b.interact.label(),
        "PAD_LB" | "PAD_L1" | "INPUT_SCRIPT_LB" => match ctx {
            PlayContext::Vehicle { .. } => b.veh_aim.label(),
            PlayContext::Menu => b.menu_tab_left.label(),
            PlayContext::OnFoot { .. } => b.weapon_wheel.label(),
        },
        "PAD_RB" | "PAD_R1" | "INPUT_SCRIPT_RB" => match ctx {
            PlayContext::Vehicle { .. } => b.veh_shoot.label(),
            PlayContext::Menu => b.menu_tab_right.label(),
            PlayContext::OnFoot { .. } => b.cover.label(),
        },
        "PAD_LT" | "PAD_L2" | "INPUT_SCRIPT_LT" => match ctx {
            PlayContext::Vehicle { .. } => b.veh_brake.label(),
            PlayContext::Menu | PlayContext::OnFoot { .. } => b.aim.label(),
        },
        "PAD_RT" | "PAD_R2" | "INPUT_SCRIPT_RT" => match ctx {
            PlayContext::Vehicle { .. } => b.veh_accel.label(),
            PlayContext::Menu | PlayContext::OnFoot { .. } => b.shoot.label(),
        },
        "PAD_LS" | "PAD_L3" | "PAD_LSTICK" | "INPUT_SCRIPT_LS" => match ctx {
            PlayContext::Vehicle { .. } => b.veh_horn.label(),
            PlayContext::Menu => b.menu_lstick.label(),
            PlayContext::OnFoot { .. } => b.sprint.label(),
        },
        "PAD_RS" | "PAD_R3" | "PAD_RSTICK" | "INPUT_SCRIPT_RS" => match ctx {
            PlayContext::Vehicle { .. } => b.veh_look_behind.label(),
            PlayContext::Menu => b.menu_rstick.label(),
            PlayContext::OnFoot { .. } => b.look_behind.label(),
        },
        "PAD_DPAD_UP" | "PAD_UP" | "INPUT_SCRIPT_PAD_UP" => match ctx {
            PlayContext::Menu => b.phone_up.label().or(Some("Up")),
            PlayContext::OnFoot { .. } | PlayContext::Vehicle { .. } => phone_open_label,
        },
        "PAD_DPAD_DOWN" | "PAD_DOWN" | "INPUT_SCRIPT_PAD_DOWN" => match ctx {
            PlayContext::Menu => b.phone_down.label().or(Some("Down")),
            PlayContext::OnFoot { .. } | PlayContext::Vehicle { .. } => b.character_wheel.label(),
        },
        "PAD_DPAD_LEFT" | "PAD_LEFT" | "INPUT_SCRIPT_PAD_LEFT" => match ctx {
            PlayContext::Menu => b.phone_left.label().or(Some("Left")),
            PlayContext::OnFoot { .. } | PlayContext::Vehicle { .. } => b.special.label(),
        },
        "PAD_DPAD_RIGHT" | "PAD_RIGHT" | "INPUT_SCRIPT_PAD_RIGHT" => match ctx {
            PlayContext::Menu => b.phone_right.label().or(Some("Right")),
            PlayContext::OnFoot { .. } => b.interact.label(),
            PlayContext::Vehicle { .. } => b.veh_headlights.label(),
        },
        "PAD_START" | "PAD_MENU" => b.pause.label(),
        "PAD_BACK" | "PAD_SELECT" | "PAD_VIEW" => b.map.label(),

        _ => None,
    }
}

/// Resolves a `~...~` inner token (which may contain `|` fallback alternatives like
/// `INPUT_ENTER|INPUT_VEH_EXIT`) to a key label if any candidate is recognized.
fn label_for_token(
    raw_token: &str,
    bindings: &KeyBindings,
    ctx: PlayContext,
    prompts: PromptState,
) -> Option<&'static str> {
    if !(raw_token.starts_with("INPUT_")
        || raw_token.starts_with("PAD_")
        || raw_token.starts_with("INPUTGROUP_"))
    {
        return None;
    }
    for part in raw_token.split('|') {
        if let Some(label) = label_for_single_token(part.trim(), bindings, ctx, prompts) {
            return Some(label);
        }
    }
    None
}

/// Rewrites any recognized `~INPUT_*~` / `~PAD_*~` / `~INPUTGROUP_*~` tokens in `input`
/// into `[Key]` labels. Returns `None` if no token was rewritten (avoiding allocation).
#[allow(dead_code)]
fn rewrite_prompt(input: &str, bindings: &KeyBindings, ctx: PlayContext) -> Option<String> {
    rewrite_prompt_with(input, bindings, ctx, PromptState::default())
}

/// As [`rewrite_prompt`], with the current HUD prompt state (phone up, pickup prompts).
fn rewrite_prompt_with(
    input: &str,
    bindings: &KeyBindings,
    ctx: PlayContext,
    prompts: PromptState,
) -> Option<String> {
    let bytes = input.as_bytes();
    let mut i = 0;
    let mut out: Option<String> = None;

    while i < bytes.len() {
        if bytes[i] == b'~' {
            if let Some(rel_end) = bytes[i + 1..].iter().position(|&b| b == b'~') {
                let end = i + 1 + rel_end;
                let token = &input[i + 1..end];
                if let Some(label) = label_for_token(token, bindings, ctx, prompts) {
                    let buf = out.get_or_insert_with(|| {
                        let mut s = String::with_capacity(input.len());
                        s.push_str(&input[..i]);
                        s
                    });
                    buf.push('[');
                    buf.push_str(label);
                    buf.push(']');
                    i = end + 1;
                    continue;
                }
                if let Some(buf) = out.as_mut() {
                    buf.push_str(&input[i..=end]);
                }
                i = end + 1;
                continue;
            }
        }
        if let Some(buf) = out.as_mut() {
            let ch = input[i..].chars().next().unwrap();
            buf.push(ch);
            i += ch.len_utf8();
        } else {
            i += 1;
        }
    }

    out
}

/// Every `INPUT_*` token name [`label_for_single_token`] knows, for looking up HUD prompt actions
/// (which carry only the action's `joaat` name hash).
const ACTION_TOKENS: &[&str] = &[
    "INPUT_ATTACK", "INPUT_ATTACK2", "INPUT_AIM", "INPUT_ACCURATE_AIM", "INPUT_RELOAD",
    "INPUT_MELEE_ATTACK", "INPUT_MELEE_ATTACK_LIGHT", "INPUT_MELEE_ATTACK_HEAVY",
    "INPUT_MELEE_ATTACK1", "INPUT_MELEE_ATTACK2", "INPUT_MELEE_BLOCK", "INPUT_MELEE_GRAPPLE",
    "INPUT_MELEE_ATTACK_ALTERNATE", "INPUT_INTERACT_LOCKON", "INPUT_AIM_SWITCH_SHOULDER",
    "INPUT_SWITCH_SHOULDER", "INPUT_QUICK_SWAP_WEAPON", "INPUT_SNIPER_ZOOM_IN",
    "INPUT_SNIPER_ZOOM_IN_ONLY", "INPUT_SNIPER_ZOOM_IN_SECONDARY", "INPUT_SELECT_NEXT_WEAPON",
    "INPUT_NEXT_WEAPON", "INPUT_SNIPER_ZOOM_OUT", "INPUT_SNIPER_ZOOM_OUT_ONLY",
    "INPUT_SNIPER_ZOOM_OUT_SECONDARY", "INPUT_SELECT_PREV_WEAPON", "INPUT_PREV_WEAPON",
    "INPUT_SNIPER_ZOOM", "INPUT_MOVE_UP_ONLY", "INPUT_MOVE_DOWN_ONLY", "INPUT_MOVE_LEFT_ONLY",
    "INPUT_MOVE_RIGHT_ONLY", "INPUT_JUMP", "INPUT_CLIMB", "INPUT_SPRINT", "INPUT_DUCK",
    "INPUT_DIVE", "INPUT_COVER", "INPUT_OPEN_WHEEL_MENU", "INPUT_SELECT_WEAPON",
    "INPUT_WEAPON_WHEEL_NEXT", "INPUT_LOOK_BEHIND", "INPUT_CONTEXT", "INPUT_CONTEXT_SECONDARY",
    "INPUT_TALK", "INPUT_PICKUP", "INPUT_PICKUP_CARRIABLE", "INPUT_PICKUP_CARRIABLE2",
    "INPUT_PICKUP_CARRIABLE_FROM_PARENT", "INPUT_ENTER", "INPUT_PARACHUTE_DETACH",
    "INPUT_CONTEXT_A", "INPUT_CONTEXT_B", "INPUT_CONTEXT_X", "INPUT_CONTEXT_Y",
    "INPUT_CONTEXT_LT", "INPUT_CONTEXT_RT", "INPUT_PARACHUTE_DEPLOY",
    "INPUT_PARACHUTE_BRAKE_LEFT", "INPUT_PARACHUTE_BRAKE_RIGHT", "INPUT_DETONATE",
    "INPUT_NEXT_CAMERA", "INPUT_VEH_ACCELERATE", "INPUT_VEH_MOVE_UP_ONLY", "INPUT_VEH_BRAKE",
    "INPUT_VEH_MOVE_DOWN_ONLY", "INPUT_VEH_MOVE_LEFT_ONLY", "INPUT_VEH_MOVE_RIGHT_ONLY",
    "INPUT_VEH_HANDBRAKE", "INPUT_VEH_EXIT", "INPUT_VEH_AIM", "INPUT_VEH_PASSENGER_AIM",
    "INPUT_VEH_ATTACK", "INPUT_VEH_ATTACK2", "INPUT_VEH_PASSENGER_ATTACK",
    "INPUT_VEH_GUN_TRIGGER", "INPUT_VEH_SELECT_NEXT_WEAPON", "INPUT_VEH_SELECT_PREV_WEAPON",
    "INPUT_VEH_HORN", "INPUT_VEH_HEADLIGHT", "INPUT_VEH_DUCK", "INPUT_VEH_LOOK_BEHIND",
    "INPUT_VEH_INDICATOR_LEFT", "INPUT_VEH_INDICATOR_RIGHT", "INPUT_VEH_PUSHBIKE_SPRINT",
    "INPUT_VEH_PUSHBIKE_PEDAL", "INPUT_VEH_PUSHBIKE_FRONT_BRAKE", "INPUT_VEH_RADIO_WHEEL",
    "INPUT_VEH_NEXT_RADIO", "INPUT_VEH_PREV_RADIO", "INPUT_MAP", "INPUT_HUD_SPECIAL",
    "INPUT_MULTIPLAYER_INFO", "INPUT_PHONE", "INPUT_PHONE_SELECT", "INPUT_CELLPHONE_SELECT",
    "INPUT_PHONE_CANCEL", "INPUT_CELLPHONE_CANCEL", "INPUT_PHONE_UP", "INPUT_CELLPHONE_UP",
    "INPUT_PHONE_DOWN", "INPUT_CELLPHONE_DOWN", "INPUT_PHONE_LEFT", "INPUT_CELLPHONE_LEFT",
    "INPUT_PHONE_RIGHT", "INPUT_CELLPHONE_RIGHT", "INPUT_CHARACTER_WHEEL",
    "INPUT_SELECT_CHARACTER_MICHAEL", "INPUT_FRONTEND_PAUSE", "INPUT_FRONTEND_PAUSE_ALTERNATE",
    "INPUT_FRONTEND_ACCEPT", "INPUT_GAME_MENU_ACCEPT", "INPUT_SKIP_CUTSCENE",
    "INPUT_FRONTEND_CANCEL", "INPUT_GAME_MENU_CANCEL", "INPUT_FRONTEND_UP",
    "INPUT_GAME_MENU_UP", "INPUT_FRONTEND_DOWN", "INPUT_GAME_MENU_DOWN", "INPUT_FRONTEND_LEFT",
    "INPUT_GAME_MENU_LEFT", "INPUT_FRONTEND_RIGHT", "INPUT_GAME_MENU_RIGHT", "INPUT_FRONTEND_X",
    "INPUT_GAME_MENU_OPTION", "INPUT_FRONTEND_Y", "INPUT_GAME_MENU_EXTRA_OPTION",
    "INPUT_FRONTEND_LB", "INPUT_FRONTEND_RB", "INPUT_FRONTEND_LS", "INPUT_FRONTEND_RS",
    "INPUT_FRONTEND_SELECT",
];

/// The K&M key label for a HUD prompt action, given its `joaat("INPUT_...")` name hash.
#[allow(dead_code)]
fn label_for_action_hash(
    hash: u32,
    b: &KeyBindings,
    ctx: PlayContext,
    prompts: PromptState,
) -> Option<&'static str> {
    if hash == 0 {
        return None;
    }
    ACTION_TOKENS
        .iter()
        .find(|name| viper::hash::joaat(name) == hash)
        .and_then(|name| label_for_single_token(name, b, ctx, prompts))
}

/// The keycap for a glyph token as the game's icon resolver sees it (`sub_145B6C900`): an action
/// name such as `INPUT_JUMP` or `INPUTHC_0x<joaat hash>`, optionally inside `~`s, with `,`
/// separated alternatives and `|`-separated arguments (`|Hold`, `|PromptStyle=n`, ...), which never
/// resolve. Prompts are matched by the action they stand for, so the keycap is the key bound to
/// that action in the current context, not a guess from the Xbox button.
pub fn keycap_for_prompt_token(
    token: &str,
    b: &KeyBindings,
    ctx: PlayContext,
    prompts: PromptState,
) -> Option<KeycapId> {
    let token = token.trim_matches('~');
    for part in token.split('|').flat_map(|p| p.split(',')) {
        let part = part.trim();
        let label = match part
            .strip_prefix("INPUTHC_0x")
            .or_else(|| part.strip_prefix("INPUTHC_0X"))
        {
            Some(hex) => u32::from_str_radix(hex, 16)
                .ok()
                .and_then(|h| label_for_action_hash(h, b, ctx, prompts)),
            None => label_for_single_token(part, b, ctx, prompts),
        };
        if let Some(k) = label.and_then(KeycapId::from_label) {
            return Some(k);
        }
    }
    None
}

/// `"[label] " + text`, unless `text` already starts with it; `None` when nothing changes.
#[allow(dead_code)]
fn prefixed_prompt_label(text: &str, label: &str) -> Option<String> {
    let mut prefix = String::with_capacity(label.len() + 3);
    prefix.push('[');
    prefix.push_str(label);
    prefix.push_str("] ");
    if text.starts_with(prefix.as_str()) {
        return None;
    }
    prefix.push_str(text);
    Some(prefix)
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod runtime {
    use super::*;
    use alloc::vec::Vec;
    use core::ffi::c_void;
    use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

    use crate::kbm;
    use crate::kbm::hud;
    use crate::kbm::runtime::{action_id_for, action_name_hash, prompt_actions};
    use viper::hooks::{detour_prologue, redirect_with_tail_jumps, CallSite, HookStatus};
    use viper::host::Mutex;

    /// `sub_140B1E8D0(entry, def, id) -> char`: refreshes a live HUD prompt entry from its
    /// definition (label copy, then `HUD_BUILD_GLYPHS`, then the prompt id).
    const HUD_UPDATE_RVA: u32 = 0x00B1_E8D0;
    /// `sub_1456ED780(entry, def, id) -> entry`: constructs a new HUD prompt entry.
    const HUD_CREATE_RVA: u32 = 0x056E_D780;
    /// `sub_140B1EA80(entry, def, force) -> char`: builds the entry's glyph string
    /// (`INPUTHC_0x<action hash>,...|PromptStyle=n`) from its action list.
    const HUD_BUILD_GLYPHS_RVA: usize = 0x00B1_EA80;
    /// The two update call sites in `sub_140B1E7D0` and the create call site in `sub_1456ED700`.
    const HUD_UPDATE_CALLS: [u32; 2] = [0x00B1_E84A, 0x00B1_E862];
    const HUD_CREATE_CALL: u32 = 0x056E_D734;
    /// `0x01A3_00B0`: `call 0x01A3_0100` inside Scaleform `URLBuilder::BuildURL` (resolves movie
    /// names such as `input_icons.gfx` to `memory:$<addr>,<len>,...` URLs).
    const URL_LOOKUP_CALL: u32 = 0x01A3_00B0;
    const URL_LOOKUP_RVA: u32 = 0x01A3_0100;
    /// `0x02A5_2F7D`: `call 0x00BB_7840` (`sprintf(buf, "platform_xbsx.input_icons.Main_Button_%d", id)`).
    const MAIN_BUTTON_FMT_CALL: u32 = 0x02A5_2F7D;
    const MAIN_BUTTON_FMT_RVA: u32 = 0x00BB_7840;

    static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
    static HUD_TRACE_LOGGED: AtomicU32 = AtomicU32::new(0);
    static BTN_TRACE_LOGGED: AtomicU32 = AtomicU32::new(0);
    /// Set once the merged icon movie (with the keycaps) has been handed to the game.
    static ICONS_PATCHED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
    static LAST_KBM_MODE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
    static UNKNOWN_ICON_MASK: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

    /// NUL-terminated `memory:$<addr>,<len>,0:input_icons.gfx` URL of the keycap movie.
    static ICONS_URL_OURS: Mutex<Vec<u8>> = Mutex::new(Vec::new());

    fn c_str<'a>(p: *const u8, max: usize) -> Option<&'a str> {
        if p.is_null() {
            return None;
        }
        // SAFETY: the caller passes a NUL-terminated string; the scan stops at `max`.
        unsafe {
            let mut n = 0usize;
            while n < max && *p.add(n) != 0 {
                n += 1;
            }
            core::str::from_utf8(core::slice::from_raw_parts(p, n)).ok()
        }
    }

    unsafe extern "system" fn hook_url_lookup(mgr: *mut c_void, name: *const u8) -> *const u8 {
        let base = IMAGE_BASE.load(Ordering::Acquire);
        let orig: unsafe extern "system" fn(*mut c_void, *const u8) -> *const u8 =
            core::mem::transmute(base + URL_LOOKUP_RVA as usize);
        if let Some(n) = c_str(name, 4096) {
            if n.starts_with("viperdiag") {
                viper::log!("kbm icons      AS3 says {n:?}");
            }
        }
        // Our movie's root loads the game's own one under this name (see `movie/build.sh`).
        if c_str(name, 256) == Some("input_icons_game.gfx") {
            return orig(mgr, b"input_icons.gfx\0".as_ptr());
        }
        let res = orig(mgr, name);
        if c_str(name, 256) == Some("input_icons.gfx") {
            static TRACE: AtomicU32 = AtomicU32::new(0);
            if kbm::trace_enabled() && TRACE.fetch_add(1, Ordering::Relaxed) < 16 {
                viper::log!("kbm icons      serving embedded input_icons.gfx");
            }
            let ours = ICONS_URL_OURS.lock();
            if !ours.is_empty() {
                return ours.as_ptr();
            }
        }
        res
    }

    /// `sub_145B6C900(resolver, token, out) -> bool`: turns a glyph token (`~INPUT_JUMP~`,
    /// `INPUTHC_0x<hash>|PromptStyle=1`, `BLIP_...`) into the icon ids to draw: `out+0` holds up to
    /// six u32 Xbox icon ids, `out+24` their count, `out+28` the kind (5 = input icons). Here the
    /// action is still known, so under K&M the ids become the keycap of the key bound to it.
    const TOKEN_ICONS_RVA: u32 = 0x05B6_C900;
    /// The calls in `sub_141BE3DA0` (prompt widgets) and `sub_141BE4230`.
    const TOKEN_ICONS_CALLS: [u32; 2] = [0x01BE_3E06, 0x01BE_4755];
    static TOKENS_SEEN: Mutex<Vec<u32>> = Mutex::new(Vec::new());

    unsafe extern "system" fn hook_token_icons(resolver: *mut c_void, token: *const u8, out: *mut u8) -> u8 {
        let base = IMAGE_BASE.load(Ordering::Acquire);
        let orig: unsafe extern "system" fn(*mut c_void, *const u8, *mut u8) -> u8 =
            core::mem::transmute(base + TOKEN_ICONS_RVA as usize);
        let ok = orig(resolver, token, out);
        if ok == 0 || out.is_null() {
            return ok;
        }
        let Some(name) = c_str(token, 512) else {
            return ok;
        };
        let kind = out.add(28).cast::<i32>().read_unaligned();
        let count = out.add(24).cast::<i32>().read_unaligned();
        if kind != 5 || !(1..=6).contains(&count) {
            return ok;
        }
        let kc = if remap_enabled() {
            keycap_for_prompt_token(name, &kbm::active_bindings(), kbm::current_context(), kbm::current_prompts())
        } else {
            None
        };
        let ids = out.cast::<u32>();
        let h = viper::hash::joaat(name) ^ kc.map_or(0, |k| k.button_id());
        let mut seen = TOKENS_SEEN.lock();
        if seen.len() < 512 && !seen.contains(&h) {
            seen.push(h);
            let first = ids.read_unaligned();
            viper::log!("kbm icons      token {name:?} -> ids[{count}] first={first} keycap={kc:?}");
        }
        drop(seen);
        if let Some(k) = kc {
            ids.write_unaligned(k.button_id());
            out.add(24).cast::<i32>().write_unaligned(1);
        }
        ok
    }

    fn remap_enabled() -> bool {
        viper::host::env_var("VIPER_KBM_NOREMAP").is_none()
            && ICONS_PATCHED.load(Ordering::Acquire)
            && kbm::is_kbm_active()
    }

    /// Maps a native Xbox icon id to the stylized keycap id under K&M (when our icon movie is in).
    unsafe fn remap_icon_id(icon_id: u32) -> u32 {
        if !remap_enabled() || icon_id >= KeycapId::A.button_id() {
            return icon_id;
        }
        let bindings = kbm::active_bindings();
        let ctx = kbm::current_context();
        let prompts = kbm::current_prompts();
        if let Some(kc) = keycap_for_icon(icon_id, &bindings, ctx, prompts) {
            return kc.button_id();
        }
        if icon_id < 64 {
            let bit = 1u64 << icon_id;
            if UNKNOWN_ICON_MASK.fetch_or(bit, Ordering::Relaxed) & bit == 0 {
                viper::log!("kbm icons      unmapped icon {icon_id} (ctx={ctx:?})");
            }
        }
        icon_id
    }

    /// `sub_145CDEBD0(icon, as3_value, reset)`: calls the AS3 `InputIconV2.initializePress/Hold/
    /// Mash/Rotate(iconID, ...)` with the icon id at `icon+0`. The AS3 side then instantiates
    /// `platform_xbsx.input_icons.Main_Button_<iconID>` from `input_icons.gfx`. The id is swapped
    /// only for the call so the game's own change detection keeps seeing the Xbox id.
    const ICON_INIT_RVA: u32 = 0x05CD_EBD0;
    const ICON_INIT_CALLS: [u32; 2] = [0x02A5_2D22, 0x02A5_332A];
    static ICON_TRACE_LOGGED: AtomicU32 = AtomicU32::new(0);

    unsafe extern "system" fn hook_icon_init(icon: *mut u8, value: *mut u8, reset: u8) -> f64 {
        let base = IMAGE_BASE.load(Ordering::Acquire);
        let orig: unsafe extern "system" fn(*mut u8, *mut u8, u8) -> f64 =
            core::mem::transmute(base + ICON_INIT_RVA as usize);
        if icon.is_null() || reset != 0 {
            return orig(icon, value, reset);
        }
        let id_ptr = icon.cast::<u32>();
        let id = id_ptr.read_unaligned();
        let new_id = remap_icon_id(id);
        if ICON_TRACE_LOGGED.fetch_add(1, Ordering::Relaxed) < 48 {
            viper::log!("kbm icons      initIcon {id} -> {new_id}");
        }
        if new_id == id {
            return orig(icon, value, reset);
        }
        id_ptr.write_unaligned(new_id);
        let r = orig(icon, value, reset);
        id_ptr.write_unaligned(id);
        r
    }

    unsafe extern "system" fn hook_main_button_fmt(
        dst: *mut u8,
        fmt: *const u8,
        icon_id: u32,
    ) -> i32 {
        let base = IMAGE_BASE.load(Ordering::Acquire);
        let orig: unsafe extern "C" fn(*mut u8, *const u8, u32) -> i32 =
            core::mem::transmute(base + MAIN_BUTTON_FMT_RVA as usize);
        let patched = ICONS_PATCHED.load(Ordering::Acquire);
        let kbm_on = kbm::is_kbm_active();
        let out_id = remap_icon_id(icon_id);
        if BTN_TRACE_LOGGED.fetch_add(1, Ordering::Relaxed) < 24 {
            viper::log!(
                "kbm icons      Main_Button_{icon_id} -> Main_Button_{out_id} (patched={patched} kbm={kbm_on})"
            );
        }
        orig(dst, fmt, out_id)
    }

    /// Under K&M: when stylized Scaleform keycap icons are active (`ICONS_PATCHED`), keeps the
    /// native glyph slot intact (so `hook_main_button_fmt` renders the stylized keycap graphic) and
    /// marks the glyph dirty whenever input mode flips between keyboard and controller.
    /// Falls back to `[Key] ` text prefix only if the icon movie wasn't patched.
    unsafe fn apply_hud_prompt(entry: *mut u8, def: *const u8) {
        let base = IMAGE_BASE.load(Ordering::Acquire);
        if base == 0 || entry.is_null() || def.is_null() {
            return;
        }
        let kbm_on = kbm::is_kbm_active();
        if ICONS_PATCHED.load(Ordering::Acquire) {
            let prev = LAST_KBM_MODE.swap(kbm_on, Ordering::Relaxed);
            if prev != kbm_on {
                let dirty = entry.add(hud::ENTRY_DIRTY);
                dirty.write(dirty.read() | 2);
            }
            return;
        }
        let glyphs = entry.add(hud::ENTRY_GLYPHS);
        let has_actions = prompt_actions(entry).next().is_some();
        if !kbm_on {
            if has_actions && glyphs.read() == 0 {
                let build: unsafe extern "system" fn(*mut u8, *const u8, u8) -> usize =
                    core::mem::transmute(base + HUD_BUILD_GLYPHS_RVA);
                build(entry, def, 1);
            }
            return;
        }
        let bindings = kbm::active_bindings();
        let ctx = kbm::current_context();
        let prompts = kbm::current_prompts();
        let Some(label) = prompt_actions(entry).find_map(|(index, scheme)| {
            let id = action_id_for(base, index, scheme)?;
            label_for_action_hash(action_name_hash(base, id), &bindings, ctx, prompts)
        }) else {
            return;
        };

        let dirty = entry.add(hud::ENTRY_DIRTY);
        if glyphs.read() != 0 {
            glyphs.write(0);
            dirty.write(dirty.read() | 2);
        }

        let text_ptr = entry.add(hud::ENTRY_LABEL);
        let mut len = 0usize;
        while len < hud::ENTRY_LABEL_CAP && text_ptr.add(len).read() != 0 {
            len += 1;
        }
        if len == hud::ENTRY_LABEL_CAP {
            return;
        }
        let Ok(text) = core::str::from_utf8(core::slice::from_raw_parts(text_ptr, len)) else {
            return;
        };
        let Some(new_text) = prefixed_prompt_label(text, label) else {
            return;
        };
        if kbm::trace_enabled() && HUD_TRACE_LOGGED.fetch_add(1, Ordering::Relaxed) < 64 {
            viper::log!("kbm prompts    hud {text:?} -> {new_text:?}");
        }
        // Truncate on a char boundary to fit the 512-byte buffer (with its NUL).
        let mut cut = new_text.len().min(hud::ENTRY_LABEL_CAP - 1);
        while !new_text.is_char_boundary(cut) {
            cut -= 1;
        }
        core::ptr::copy_nonoverlapping(new_text.as_ptr(), text_ptr, cut);
        text_ptr.add(cut).write(0);
        dirty.write(dirty.read() | 1);
    }

    unsafe extern "system" fn hud_update(entry: *mut u8, def: *const u8, id: u64) -> usize {
        let base = IMAGE_BASE.load(Ordering::Acquire);
        let orig: unsafe extern "system" fn(*mut u8, *const u8, u64) -> usize =
            core::mem::transmute(base + HUD_UPDATE_RVA as usize);
        let r = orig(entry, def, id);
        apply_hud_prompt(entry, def);
        r
    }

    unsafe extern "system" fn hud_create(entry: *mut u8, def: *const u8, id: u64) -> *mut u8 {
        let base = IMAGE_BASE.load(Ordering::Acquire);
        let orig: unsafe extern "system" fn(*mut u8, *const u8, u64) -> *mut u8 =
            core::mem::transmute(base + HUD_CREATE_RVA as usize);
        let r = orig(entry, def, id);
        apply_hud_prompt(entry, def);
        r
    }

    /// Verified Scarlett 1.0.2.1 RVA of `TEXT_GET_STRING(label: u32, empty_if_missing: u32) -> *const u8`.
    const TEXT_GET_STRING_RVA: u32 = 0x010F_BF80;

    /// Verified 14-byte position-independent prologue of `TEXT_GET_STRING`:
    ///   sub rsp, 0x28
    ///   mov r8d, edx
    ///   mov edx, ecx
    ///   lea rcx, [rsp + 0x20]
    const TEXT_GET_STRING_PROLOGUE: [u8; 14] = [
        0x48, 0x83, 0xEC, 0x28, 0x41, 0x89, 0xD0, 0x89, 0xCA, 0x48, 0x8D, 0x4C, 0x24, 0x20,
    ];

    const MAX_SCAN_BYTES: usize = 4096;
    const RING_SLOTS: usize = 32;

    static ORIG_TEXT_GET_STRING: AtomicUsize = AtomicUsize::new(0);
    static TRACE_LOGGED: AtomicU32 = AtomicU32::new(0);

    struct PromptRing {
        slots: [Vec<u8>; RING_SLOTS],
        next: usize,
    }

    impl PromptRing {
        const fn new() -> Self {
            Self {
                slots: [const { Vec::new() }; RING_SLOTS],
                next: 0,
            }
        }

        fn store(&mut self, text: &str) -> *const u8 {
            let slot = &mut self.slots[self.next];
            self.next = (self.next + 1) % RING_SLOTS;
            slot.clear();
            slot.reserve(text.len() + 1);
            slot.extend_from_slice(text.as_bytes());
            slot.push(0);
            slot.as_ptr()
        }
    }

    static RING: Mutex<PromptRing> = Mutex::new(PromptRing::new());

    unsafe extern "system" fn hook_text_get_string(label: u32, empty_if_missing: u32) -> *const u8 {
        let tramp = ORIG_TEXT_GET_STRING.load(Ordering::Acquire);
        if tramp == 0 {
            return core::ptr::null();
        }
        let orig: unsafe extern "system" fn(u32, u32) -> *const u8 = core::mem::transmute(tramp);
        let ptr = orig(label, empty_if_missing);
        // When stylized Scaleform keycap icons are active, leave `~INPUT_*~` / `~PAD_*~` tokens
        // intact so `PARSE_GLYPH` -> `hook_main_button_fmt` renders native keycap graphics inline.
        if ptr.is_null() || !kbm::is_kbm_active() || ICONS_PATCHED.load(Ordering::Acquire) {
            return ptr;
        }

        // Fast-path scan: find NUL within MAX_SCAN_BYTES and check for '~'.
        let mut len = 0usize;
        let mut has_tilde = false;
        while len < MAX_SCAN_BYTES {
            let b = *ptr.add(len);
            if b == 0 {
                break;
            }
            if b == b'~' {
                has_tilde = true;
            }
            len += 1;
        }
        if !has_tilde || len == 0 || len == MAX_SCAN_BYTES {
            return ptr;
        }

        let bytes = core::slice::from_raw_parts(ptr, len);
        let Ok(text) = core::str::from_utf8(bytes) else {
            return ptr;
        };

        let bindings = kbm::active_bindings();
        let ctx = kbm::current_context();
        let Some(rewritten) = rewrite_prompt_with(text, &bindings, ctx, kbm::current_prompts()) else {
            return ptr;
        };

        if kbm::trace_enabled() && TRACE_LOGGED.fetch_add(1, Ordering::Relaxed) < 64 {
            viper::log!("kbm prompts    {label:#010x}: {text:?} -> {rewritten:?}");
        }

        RING.lock().store(&rewritten)
    }

    pub unsafe fn install(image_base: usize, image_size: usize) -> Result<(), String> {
        let installed = detour_prologue(
            image_base,
            image_size,
            TEXT_GET_STRING_RVA,
            &TEXT_GET_STRING_PROLOGUE,
            hook_text_get_string as *const c_void,
            Some(&ORIG_TEXT_GET_STRING),
        )?;
        if installed.is_some() {
            viper::log!("kbm prompts    TEXT_GET_STRING hooked ({TEXT_GET_STRING_RVA:#x})");
        }

        IMAGE_BASE.store(image_base, Ordering::Release);
        let calls = [
            CallSite {
                call_rva: HUD_UPDATE_CALLS[0],
                original_rva: HUD_UPDATE_RVA,
                replacement: hud_update as *const c_void,
            },
            CallSite {
                call_rva: HUD_UPDATE_CALLS[1],
                original_rva: HUD_UPDATE_RVA,
                replacement: hud_update as *const c_void,
            },
            CallSite {
                call_rva: HUD_CREATE_CALL,
                original_rva: HUD_CREATE_RVA,
                replacement: hud_create as *const c_void,
            },
            CallSite {
                call_rva: URL_LOOKUP_CALL,
                original_rva: URL_LOOKUP_RVA,
                replacement: hook_url_lookup as *const c_void,
            },
            CallSite {
                call_rva: ICON_INIT_CALLS[0],
                original_rva: ICON_INIT_RVA,
                replacement: hook_icon_init as *const c_void,
            },
            CallSite {
                call_rva: ICON_INIT_CALLS[1],
                original_rva: ICON_INIT_RVA,
                replacement: hook_icon_init as *const c_void,
            },
            CallSite {
                call_rva: TOKEN_ICONS_CALLS[0],
                original_rva: TOKEN_ICONS_RVA,
                replacement: hook_token_icons as *const c_void,
            },
            CallSite {
                call_rva: TOKEN_ICONS_CALLS[1],
                original_rva: TOKEN_ICONS_RVA,
                replacement: hook_token_icons as *const c_void,
            },
            CallSite {
                call_rva: MAIN_BUTTON_FMT_CALL,
                original_rva: MAIN_BUTTON_FMT_RVA,
                replacement: hook_main_button_fmt as *const c_void,
            },
        ];
        match redirect_with_tail_jumps(image_base, image_size, &calls, &[]) {
            Ok(HookStatus::Installed) => viper::log!("kbm prompts    HUD prompt glyphs hooked"),
            Ok(HookStatus::AlreadyPatched) => {}
            Err(e) => viper::log!("kbm prompts    HUD prompt glyphs not hooked: {e}"),
        }

        let gfx = crate::icon_movie::KEYCAPS_GFX;
        let mut url = alloc::format!("memory:${:016X},{},0:input_icons.gfx", gfx.as_ptr() as usize, gfx.len()).into_bytes();
        url.push(0);
        if viper::host::env_var("VIPER_KBM_NOICONS").is_none() {
            *ICONS_URL_OURS.lock() = url;
        }
        ICONS_PATCHED.store(true, Ordering::Release);
        viper::log!("kbm icons      keycap icon movie: {} bytes", gfx.len());
        Ok(())
    }
}

/// Installs the `TEXT_GET_STRING` detour for on-screen Keyboard & Mouse prompt substitution.
///
/// # Safety
/// `image_base..image_base + image_size` must be the mapped Scarlett 1.0.2.1 game image.
pub unsafe fn install(image_base: usize, image_size: usize) -> Result<(), String> {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        runtime::install(image_base, image_size)
    }
    #[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
    {
        let _ = (image_base, image_size);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_on_foot_and_vehicle_prompts_by_context() {
        let def = KeyBindings::for_layout(Layout::Default);
        let foot = PlayContext::OnFoot {
            armed: true,
            scoped: false,
        };
        let unarmed = PlayContext::OnFoot {
            armed: false,
            scoped: false,
        };
        let veh = PlayContext::Vehicle {
            is_driver: true,
            vehicle_kind: 0,
        };

        assert_eq!(
            rewrite_prompt("Press ~INPUT_ENTER~ to enter", &def, foot).as_deref(),
            Some("Press [F] to enter")
        );
        assert_eq!(
            rewrite_prompt("~r~Hold ~INPUT_OPEN_WHEEL_MENU~ for Loadout~s~", &def, foot).as_deref(),
            Some("~r~Hold [Tab] for Loadout~s~")
        );
        assert_eq!(
            rewrite_prompt("Tap ~PAD_X~ to break free", &def, unarmed).as_deref(),
            Some("Tap [RMB] to break free")
        );
        assert_eq!(
            rewrite_prompt("Press ~PAD_X~ to reload", &def, foot).as_deref(),
            Some("Press [R] to reload")
        );
        assert_eq!(
            rewrite_prompt(
                "~PAD_RT~ Accelerate  ~PAD_LT~ Brake  ~PAD_RB~ Shoot  ~PAD_LB~ Aim",
                &def,
                veh
            )
            .as_deref(),
            Some("[W] Accelerate  [S] Brake  [LMB] Shoot  [RMB] Aim")
        );
    }

    #[test]
    fn preserves_non_input_tags_and_skips_plain_strings() {
        let def = KeyBindings::for_layout(Layout::Default);
        let foot = PlayContext::OnFoot {
            armed: false,
            scoped: false,
        };
        assert_eq!(rewrite_prompt("Plain subtitle text", &def, foot), None);
        assert_eq!(
            rewrite_prompt("~r~Wanted~s~ ~BLIP_POLICE~ ~n~Run!", &def, foot),
            None
        );
    }

    #[test]
    fn respects_left_handed_and_classic_layouts() {
        let lh = KeyBindings::for_layout(Layout::LeftHanded);
        let classic = KeyBindings::for_layout(Layout::Classic);
        let foot = PlayContext::OnFoot {
            armed: false,
            scoped: false,
        };
        assert_eq!(
            rewrite_prompt(
                "~INPUT_COVER~ Cover, ~INPUT_DUCK~ Crouch, ~INPUT_OPEN_WHEEL_MENU~ Wheel",
                &lh,
                foot
            )
            .as_deref(),
            Some("[RAlt] Cover, [RCtrl] Crouch, [Backspace] Wheel")
        );
        assert_eq!(
            rewrite_prompt("~INPUT_DUCK~ Crouch", &classic, foot).as_deref(),
            Some("[Ctrl] Crouch")
        );
    }

    #[test]
    fn reflects_custom_rebound_keys_in_prompts() {
        let mut custom = KeyBindings::for_layout(Layout::Default);
        custom.apply_settings(|k| match k {
            "bind_jump" => Some("G"),
            "bind_weapon_wheel" => Some("V"),
            "bind_reload" => Some("Mouse4"),
            _ => None,
        });
        let foot = PlayContext::OnFoot {
            armed: true,
            scoped: false,
        };
        assert_eq!(
            rewrite_prompt(
                "Press ~INPUT_JUMP~ to jump, ~INPUT_OPEN_WHEEL_MENU~ for wheel, ~INPUT_RELOAD~ to reload",
                &custom,
                foot
            )
            .as_deref(),
            Some("Press [G] to jump, [V] for wheel, [Mouse4] to reload")
        );
    }

    #[test]
    fn contextual_prompt_labels_follow_pickup_and_phone_state() {
        let def = KeyBindings::for_layout(Layout::Default);
        let foot = PlayContext::OnFoot {
            armed: false,
            scoped: false,
        };
        let none = PromptState::default();
        assert_eq!(
            rewrite_prompt_with("~INPUT_PICKUP~ Pick up", &def, foot, none).as_deref(),
            Some("[E] Pick up")
        );
        assert_eq!(
            rewrite_prompt_with("~INPUT_PICKUP_CARRIABLE~ Carry", &def, foot, none).as_deref(),
            Some("[T] Carry")
        );
        assert_eq!(
            rewrite_prompt_with("~INPUT_CELLPHONE_CANCEL~ Exit", &def, foot, none).as_deref(),
            Some("[Esc] Exit")
        );
        // Raw pad tokens follow the prompt state.
        let weapon = PromptState {
            pickup_weapon: true,
            ..none
        };
        let body = PromptState {
            pickup_body: true,
            ..none
        };
        let phone = PromptState {
            phone_open: true,
            ..none
        };
        assert_eq!(rewrite_prompt_with("~PAD_LB~", &def, foot, weapon).as_deref(), Some("[E]"));
        assert_eq!(rewrite_prompt_with("~PAD_LB~", &def, foot, none).as_deref(), Some("[Tab]"));
        assert_eq!(rewrite_prompt_with("~PAD_Y~", &def, foot, body).as_deref(), Some("[T]"));
        assert_eq!(rewrite_prompt_with("~PAD_Y~", &def, foot, none).as_deref(), Some("[F]"));
        assert_eq!(rewrite_prompt_with("~PAD_B~ Exit", &def, foot, phone).as_deref(), Some("[Esc] Exit"));
        assert_eq!(
            rewrite_prompt_with("~INPUT_FRONTEND_CANCEL~", &def, foot, phone).as_deref(),
            Some("[Esc]")
        );
        assert_eq!(
            rewrite_prompt_with("~INPUT_FRONTEND_CANCEL~", &def, PlayContext::Menu, phone).as_deref(),
            Some("[Backspace]")
        );
    }

    #[test]
    fn hud_prompt_labels_by_action_hash() {
        let def = KeyBindings::for_layout(Layout::Default);
        let foot = PlayContext::OnFoot {
            armed: true,
            scoped: false,
        };
        let none = PromptState::default();
        let h = viper::hash::joaat;
        assert_eq!(label_for_action_hash(h("INPUT_PICKUP"), &def, foot, none), Some("E"));
        assert_eq!(label_for_action_hash(h("INPUT_PICKUP_CARRIABLE2"), &def, foot, none), Some("T"));
        assert_eq!(label_for_action_hash(h("INPUT_CELLPHONE_CANCEL"), &def, foot, none), Some("Esc"));
        assert_eq!(label_for_action_hash(h("INPUT_RELOAD"), &def, foot, none), Some("R"));
        // Phone / game-menu HUD prompt hashes observed in GTA VI:
        // 0x43dbf61f (INPUT_GAME_MENU_ACCEPT), 0x308588e6 (INPUT_GAME_MENU_CANCEL), 0xfbd7b3e6 (INPUT_GAME_MENU_OPTION).
        let phone = PromptState {
            phone_open: true,
            ..none
        };
        assert_eq!(label_for_action_hash(0x43db_f61f, &def, foot, none), Some("Enter"));
        assert_eq!(label_for_action_hash(0x3085_88e6, &def, foot, none), Some("Backspace"));
        assert_eq!(label_for_action_hash(0x3085_88e6, &def, foot, phone), Some("Esc"));
        // The game's phone state alone (no exit prompt) labels the cancel key the same.
        let phone_up = PromptState {
            phone_up: true,
            ..none
        };
        assert_eq!(label_for_action_hash(0x3085_88e6, &def, foot, phone_up), Some("Esc"));
        assert_eq!(label_for_action_hash(0xfbd7_b3e6, &def, foot, none), Some("R"));
        assert_eq!(label_for_action_hash(h("INPUT_NOT_A_REAL_ACTION"), &def, foot, none), None);
        assert_eq!(label_for_action_hash(0, &def, foot, none), None);

        assert_eq!(prefixed_prompt_label("Pick Up", "E").as_deref(), Some("[E] Pick Up"));
        assert_eq!(prefixed_prompt_label("[E] Pick Up", "E"), None);
        assert_eq!(prefixed_prompt_label("", "Esc").as_deref(), Some("[Esc] "));
    }

    #[test]
    fn front_end_menu_tokens_use_menu_keys() {
        let def = KeyBindings::for_layout(Layout::Default);
        let menu = PlayContext::Menu;
        let none = PromptState::default();
        let rw = |s: &str, b: &KeyBindings, ctx: PlayContext| rewrite_prompt_with(s, b, ctx, none);

        // Pause menu footer: PHOTO STUDIO (X) / SELECT (A) / BACK (B).
        assert_eq!(
            rw(
                "~INPUT_FRONTEND_X~ Photo Studio  ~INPUT_FRONTEND_ACCEPT~ Select  ~INPUT_FRONTEND_CANCEL~ Back",
                &def,
                menu
            )
            .as_deref(),
            Some("[R] Photo Studio  [Enter] Select  [Backspace] Back")
        );
        // Map: recenter (L3), 2D view (R3), add marker (X), tabs (LB / RB).
        assert_eq!(
            rw("~PAD_LS~ ~PAD_RS~ ~PAD_X~ ~PAD_A~ ~PAD_B~", &def, menu).as_deref(),
            Some("[C] [V] [R] [Enter] [Backspace]")
        );
        assert_eq!(
            rw("~INPUT_FRONTEND_LB~ ~INPUT_FRONTEND_RB~", &def, menu).as_deref(),
            Some("[Q] [E]")
        );
        assert_eq!(rw("~INPUTGROUP_FRONTEND_BUMPERS~", &def, menu).as_deref(), Some("[Q/E]"));
        // Profile: ACCOUNT PICKER (Y).
        assert_eq!(rw("~INPUT_FRONTEND_Y~ Account Picker", &def, menu).as_deref(), Some("[F] Account Picker"));
        assert_eq!(rw("~PAD_Y~ ~PAD_LB~ ~PAD_RB~", &def, menu).as_deref(), Some("[F] [Q] [E]"));
        assert_eq!(rw("~INPUT_FRONTEND_SELECT~", &def, menu).as_deref(), Some("[M]"));

        // In the world the same tokens keep their gameplay keys.
        let foot = PlayContext::OnFoot {
            armed: true,
            scoped: false,
        };
        assert_eq!(rw("~INPUT_FRONTEND_LB~ ~INPUT_FRONTEND_RB~", &def, foot).as_deref(), Some("[Tab] [Q]"));
        assert_eq!(rw("~PAD_LS~ ~PAD_RS~", &def, foot).as_deref(), Some("[Shift] [MMB]"));
        assert_eq!(rw("~INPUTGROUP_FRONTEND_BUMPERS~", &def, foot), None);

        // Rebound menu keys show up in the labels.
        let mut custom = def;
        custom.apply_settings(|k| match k {
            "bind_menu_x" => Some("X"),
            "bind_menu_tab_left" => Some("PageUp"),
            "bind_menu_tab_right" => Some("PageDown"),
            _ => None,
        });
        assert_eq!(rw("~INPUT_FRONTEND_X~", &custom, menu).as_deref(), Some("[X]"));
        assert_eq!(rw("~INPUTGROUP_FRONTEND_BUMPERS~", &custom, menu).as_deref(), Some("[PageUp]"));
        assert_eq!(
            label_for_action_hash(viper::hash::joaat("INPUT_FRONTEND_RB"), &custom, menu, none),
            Some("PageDown")
        );
    }

    #[test]
    fn keycap_mapping_covers_all_five_gameplay_areas() {
        let def = KeyBindings::for_layout(Layout::Default);
        let armed = PlayContext::OnFoot { armed: true, scoped: false };
        let unarmed = PlayContext::OnFoot { armed: false, scoped: false };
        let menu = PlayContext::Menu;
        let none = PromptState::default();

        // 1. Weapon wheel (on foot)
        assert_eq!(keycap_for_icon(34, &def, armed, none), Some(KeycapId::Tab)); // LB -> Tab
        assert_eq!(keycap_for_icon(21, &def, armed, none), Some(KeycapId::Mouse)); // RS -> Mouse
        assert_eq!(keycap_for_icon(32, &def, armed, none), Some(KeycapId::R)); // X -> R

        // 2. Map / Pause menu
        // The map's hint bar: Recenter (L3), 2D View (R3), Add Marker (X), Set Destination (A), Exit (B).
        assert_eq!(keycap_for_icon(16, &def, menu, none), Some(KeycapId::C)); // L3 -> C
        assert_eq!(keycap_for_icon(25, &def, menu, none), Some(KeycapId::V)); // R3 -> V
        assert_eq!(keycap_for_icon(34, &def, menu, none), Some(KeycapId::Q)); // LB -> Q
        assert_eq!(keycap_for_icon(36, &def, menu, none), Some(KeycapId::E)); // RB -> E
        assert_eq!(keycap_for_icon(30, &def, menu, none), Some(KeycapId::Enter)); // A -> Enter
        assert_eq!(keycap_for_icon(31, &def, menu, none), Some(KeycapId::Backspace)); // B -> Backspace
        assert_eq!(keycap_for_icon(32, &def, menu, none), Some(KeycapId::R)); // X -> R
        assert_eq!(keycap_for_icon(33, &def, menu, none), Some(KeycapId::F)); // Y -> F

        // 3. Phone
        let phone = PromptState { phone_open: true, ..none };
        assert_eq!(keycap_for_icon(4, &def, armed, none), Some(KeycapId::T)); // DPadUp -> T
        assert_eq!(keycap_for_icon(30, &def, armed, phone), Some(KeycapId::Enter)); // A -> Enter
        assert_eq!(keycap_for_icon(31, &def, armed, phone), Some(KeycapId::Esc)); // B -> Esc

        // 4. Picking up weapons / bodies
        let weapon = PromptState { pickup_weapon: true, ..none };
        let body = PromptState { pickup_body: true, ..none };
        assert_eq!(keycap_for_icon(34, &def, armed, weapon), Some(KeycapId::E)); // LB -> E
        assert_eq!(keycap_for_icon(33, &def, armed, body), Some(KeycapId::T)); // Y -> T

        // 5. Melee combat (unarmed)
        assert_eq!(keycap_for_icon(37, &def, unarmed, none), Some(KeycapId::Lmb)); // RT -> LMB
        assert_eq!(keycap_for_icon(32, &def, unarmed, none), Some(KeycapId::Rmb)); // X -> RMB
        assert_eq!(keycap_for_icon(33, &def, unarmed, none), Some(KeycapId::F)); // Y -> F
        assert_eq!(keycap_for_icon(30, &def, unarmed, none), Some(KeycapId::Space)); // A -> Space
        assert_eq!(keycap_for_icon(31, &def, unarmed, none), Some(KeycapId::C)); // B -> C
    }

    #[test]
    fn prompt_tokens_resolve_by_action() {
        let def = KeyBindings::for_layout(Layout::Default);
        let armed = PlayContext::OnFoot { armed: true, scoped: false };
        let none = PromptState::default();
        assert_eq!(keycap_for_prompt_token("~INPUT_FRONTEND_LB~", &def, PlayContext::Menu, none), Some(KeycapId::Q));
        assert_eq!(keycap_for_prompt_token("INPUT_JUMP|Hold", &def, armed, none), Some(KeycapId::Space));
        let hc = alloc::format!("INPUTHC_0x{:08x}|PromptStyle=1", viper::hash::joaat("INPUT_ATTACK"));
        assert_eq!(keycap_for_prompt_token(&hc, &def, armed, none), Some(KeycapId::Lmb));
        // Unknown actions and non-input tokens fall through to the icon id.
        assert_eq!(keycap_for_prompt_token("INPUTHC_0x8dddc16e", &def, armed, none), None);
        assert_eq!(keycap_for_prompt_token("BLIP_12", &def, armed, none), None);
    }

    #[test]
    fn pause_menu_and_photo_studio_footer_keycaps() {
        // The pause menu footer as the icon resolver sees it: SELECT is INPUTHC_0xc7b5340a
        // (INPUT_FRONTEND_ACCEPT), BACK is INPUTHC_0x156f7119 (INPUT_FRONTEND_CANCEL), and Photo
        // Studio is the X icon (32). Under K&M these are the keys that press A / B / X there.
        assert_eq!(viper::hash::joaat("INPUT_FRONTEND_ACCEPT"), 0xc7b5_340a);
        assert_eq!(viper::hash::joaat("INPUT_FRONTEND_CANCEL"), 0x156f_7119);
        let def = KeyBindings::for_layout(Layout::Default);
        let menu = PlayContext::Menu;
        let none = PromptState::default();
        let select = keycap_for_prompt_token("INPUTHC_0xc7b5340a|PromptStyle=1", &def, menu, none);
        let back = keycap_for_prompt_token("INPUTHC_0x156f7119", &def, menu, none);
        assert_eq!(select, Some(KeycapId::Enter));
        assert_eq!(select.map(KeycapId::button_id), Some(142));
        assert_eq!(back, Some(KeycapId::Backspace));
        assert_eq!(back.map(KeycapId::button_id), Some(143));
        let photo = keycap_for_icon(32, &def, menu, none);
        assert_eq!(photo, Some(KeycapId::R));
        assert_eq!(photo.map(KeycapId::button_id), Some(117));
        // Each of those keys really drives that button in menus.
        assert_eq!(bind_for_pad(&def, menu, none, PadSource::A), Some(Bind::Enter));
        assert_eq!(bind_for_pad(&def, menu, none, PadSource::B), Some(Bind::Backspace));
        assert_eq!(bind_for_pad(&def, menu, none, PadSource::X), Some(Bind::R));
        // Rebound menu keys follow.
        let mut b = def;
        b.menu_select = Bind::F;
        b.menu_back = Bind::Q;
        b.menu_x = Bind::X;
        assert_eq!(keycap_for_prompt_token("INPUTHC_0xc7b5340a", &b, menu, none), Some(KeycapId::F));
        assert_eq!(keycap_for_prompt_token("INPUTHC_0x156f7119", &b, menu, none), Some(KeycapId::Q));
        assert_eq!(keycap_for_icon(32, &b, menu, none), Some(KeycapId::X));
    }

    #[test]
    fn icon_keys_follow_rebinding_and_the_input_layer() {
        // L3 in menus follows the rebound key; the map key (which drives View there) could never
        // stand for L3.
        let mut b = KeyBindings::for_layout(Layout::Default);
        b.menu_lstick = Bind::G;
        let menu = PlayContext::Menu;
        let none = PromptState::default();
        assert_eq!(keycap_for_icon(16, &b, menu, none), Some(KeycapId::G));
        assert!(bind_contradicts(&b, menu, none, Bind::M, PadSource::LS));
        assert!(!bind_contradicts(&b, menu, none, Bind::G, PadSource::LS));
        assert_eq!(bind_for_pad(&b, menu, none, PadSource::A), Some(Bind::Enter));
    }

    #[test]
    fn handles_pipe_fallback_tokens() {
        let def = KeyBindings::for_layout(Layout::Default);
        let foot = PlayContext::OnFoot {
            armed: false,
            scoped: false,
        };
        assert_eq!(
            rewrite_prompt("Press ~INPUT_UNKNOWN|INPUT_ENTER~", &def, foot).as_deref(),
            Some("Press [F]")
        );
    }
}
