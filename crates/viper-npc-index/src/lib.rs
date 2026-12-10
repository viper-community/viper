//! The NPC clothing index the Appearance Menu builds (`mods/appearance_menu/src/npc_cache.bin`),
//! as a crate, so other mods can use it without a copy of the file in their own repository.
//!
//! For each clothing piece only NPCs wear, it records the NPC model and clothing set it comes from
//! and the piece's kind, so a mod can classify the piece and stream its set back in before putting
//! it on the player. Format `NPC2`, little-endian:
//!
//! ```text
//! "NPC2"
//! u32 sources, u32 kinds, u32 styles, u32 looks, u32 pieces, u32 variant width
//! sources x { u64 model hash, u32 set }
//! kinds   x u32 kind hash
//! styles  x u32, looks x u32
//! pieces  x { u32 hash, u16 source, u16 kind index, u8 body,
//!             u16 n, n x <width> bytes of variants, u8 m, m x u16 looks }
//! ```

#![no_std]

/// The index (`NPC2` format, see the crate docs).
pub static NPC_CACHE: &[u8] = include_bytes!("npc_cache.bin");

#[cfg(test)]
mod tests {
    #[test]
    fn has_the_npc2_header() {
        assert!(super::NPC_CACHE.starts_with(b"NPC2"));
        assert!(super::NPC_CACHE.len() > 1024);
    }
}
