# viper-npc-index

The NPC clothing index from the Appearance Menu (`mods/appearance_menu/src/npc_cache.bin`) as a
small `no_std` crate, so outfit mods in their own repositories can embed it without carrying a copy
of the file. It exposes the bytes as `viper_npc_index::NPC_CACHE`; the format is described in
`src/lib.rs`.

```toml
[dependencies]
viper-npc-index = { git = "https://github.com/viper-community/viper", rev = "<commit>" }
```

When the Appearance Menu's index changes, copy the new file here.
