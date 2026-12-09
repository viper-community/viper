//! Embedded Scaleform `ps_icons.gfx` icon movie containing PlayStation button glyphs
//! (`platform_xbsx.input_icons.Main_Button_200..223`), built by `movie/build.sh`.
//!
//! Served in response to `input_icons.gfx` requests; its root (`ViperPsIconsRoot`) chains onto
//! `input_icons_ps_next.gfx` (which resolves to either `viper_kbm`'s icon movie or the game's own
//! `input_icons.gfx`) in the same `ApplicationDomain`, so Xbox (`0..50`), K&M (`100..199`), and
//! PlayStation (`200..223`) glyphs all coexist without collision.

pub static PS_ICONS_GFX: &[u8] = include_bytes!("../movie/ps_icons.gfx");
