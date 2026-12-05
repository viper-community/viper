# How the game finds the model of a piece (static analysis, 2026-12-03)
- 0x3E4AB30 fills a 0x80-byte description of piece+style: out+0x10..0x28 = the four u64 from style+8..+0x20 (inherited from the parent when 0).
- Caller 0x2791FA0 -> 0x278F750 -> 0x278CFF0 turns it into five u32 names, then:
  - model: 0x2BC4950 looks in store 0x7BDF040, then store 0x7BDF118
  - four textures: 0x2BC4BF0 looks in store 0x875A080
- Store: map entries {u32 hash, u32 slot, u32 next} at +0x80, buckets +0x90, count +0x98; module id +8; same layout as asset_store.
- NOT known: how the u64s become the u32 names (in 0x278CFF0); how to add a slot (Scaleform's is vtable slot 28) and give it a file;
  how the loader gets bytes for a slot; the model file format. VIper's mount_folder only makes files readable, it does not add them to a store.
- Next, with the game running: read the three stores, map a worn T-shirt to its slot, read the streaming entry of that slot.

## Model file (2026-12-03, checked on one crop T-shirt, hash 9F9FC2DE)
- Exported .rsc = sys page (29,520 B) + gfx page (393,216 B). Mesh blob = buffer 2 (LOD0) and 3 (LOD1) at gfx+0 / +0x3C2D0.
- Vertex order equals model.glb's. Positions: section 0 at blob+128, 8 bytes per vertex:
  bits 16-31 axis0 (glb y), 32-47 axis1 (glb x), 48-63 axis2 (-glb z); bits 0-15 hold the low bytes of axis0 and axis1 (which is which: not checked).
  value*step+base; step/base are in model.json (drawable.buffers[].mesh_blob); axes 0,1 have 24 bits.
- Triangles are in meshlet buffers 0 and 1 (not decoded), so only same-topology edits are in reach first.
- Plan: wear the piece, find its drawable (store 0x7BDF040 by joaat of the name; slots probably as txd_store: +0x38/+0x40/+0x44),
  overwrite section 0 in memory, see if it shows. Tool: tools/research/probe.py NAME (read only), with the game running.

## Live check (2026-12-03, piece 4C56ADAE worn)
- style+8 (u64) is the model GUID. SixNG work/index/asset_drawables_v2.json by_guid maps it to the drawable name
  (4C56ADAE -> cc1875d364c93a8f -> tshirtcrop_fr1_010_regular_cc_un_short_full).
- Loaded drawables keep their .rsc sys page in memory (name string "<name>.#dr" inside); buffer struct +24 = pointer to its gfx data.
- All 3 copies (3167 / 2222+1113 / 599 vertices) compared: first 64 bytes of every buffer equal to the exported file.
- gfx pages are PAGE_READONLY mapped memory: probably write-tracked. So write from inside the process (the mod), not from outside.
- Copies move: addresses must be found again each time. Stores 7BDF040/7BDF118 are not the drawable store.

## Tools found (2026-12-03)
- OpenRage (github.com/ragetools/openrage, MIT): geometry_encode.rs writes positions, normals and meshlets for this model format; "no file written has been tried in the game"; its loader does not serve streamed models.
- geometry: blob header +0x60 origin(3f), +0x6C axis word, +0x70 step(3f). Position bytes: lane A = 3,2,1; B = 5,4,0; C = 7,6.
- Emulator (victory-gpu/src/watch.rs): pages it copied are read-only; the first in-process write faults, is noted, and the copy is refreshed.
- mod: src/mesh.rs = "Debug: test mesh" (piece 4C56ADAE only).

## Materials (2026-12-04)
- Shader record in the drawable's sys page: +0x00 hash (live: effect pointer), +0x08 parameter block (constants), +0x10 texture table, +0x20 parameter infos (header 8 bytes: +1 texture count, +4 parameter count; then {hash, word}; a texture's word is its place * 4).
- Texture table entry live: bit 63 set = handle of a streamed texture; clear = pointer to a texture object (as the tint palettes inside models). The mod writes the latter (runtime texture object from VIper's txd). NOT tested in game.
- Garments of ped_standard_muv family (d5ed50f4, ea8d09d0, 39ddb9ca...) have no diffusetex; 7574b09b, 76c45dd8, 84af5c61, 81153bcc, a9dfb1e7, 428b44d6 have. src/models.bin marks those models (bit 7 of the length).
- Next if the link works: material transplant = point a custom model's shader pointer at a shader record of a diffusetex garment (vertex streams must fit), so any base can show a picture.
- Risk: what the game does with our texture object when it unloads the drawable (reference count) is not known.
- the awesome reverse-engineering link list is only a list of links; nothing there swaps a model in game (checked 2026-12-04).
- 2026-12-04 fixes: shader+0x20 (infos) stays a file pointer in memory (0x50000000 + offset). An untagged texture entry points at texture+0x50 (link object, vtable 0x61ECDA0, +8 = the texture), checked on the hat's default entry and on the mod's own 1024x1024 picture.

## Per-character copies (2026-12-04)
- A worn piece has its own copy of each shader record (effect, block, texture table) on the heap, made when it is put on; color comes from the model's table. So the mod changes the model's link, then takes the piece off and puts it on (mesh.rs put_on_again).
- Seen: group copy {vtable, +0x10 array of shader copies, count u16}; pairs {model LOD pointer, group copy} in a part block; an array of part blocks. Path from the ped not found (4 pointer levels searched).
- Blender add-on: tools/blender/appearance_menu_tools.py, headless test in tools/research/bl_test.py.

## Body hiding and numbers (2026-12-04)
- Style record +0x60 -> list of {u32 layer, 256 bits}, u16 count at +0x68; bit n-1 hides region n. Layers: b4d9d470 upper, e0622b84 lower. +0x78 is a second list, not understood.
- Numbers: parameter word & 0xFF == 3: offset (word >> 8) & 0x3FFF, count word >> 22, in the buffer *(shader+8) points at. Checked: bumpiness, tintoverride, fresnel read right.
- Hat: the character's copies hold our picture (checked in memory); the fur is colored separately, so a hat with fur is no test. New tests: Bikini picture test, Mask picture test.
- blender/pieces.json: model -> piece IDs, picture, hidden parts (made from live memory by tools/research/mkpieces.py).

## Rows (2026-12-04)
- ped+0x28 -> D; D+0x300 and D+0x5C0 -> two lists of rows; first row at +0x68, 0x80 bytes each, begins with 8 bytes of 0xFF. Row: +0x18 color picture (streamed handle, or a texture object), +0x20 tint palette (texture object; plain = the engine's default), +0x28 bumps, +0x30 detail (7c0055b9), +0x38 shine 2 (739e3d0d).
- The row's color also goes into place 4 (cdb6a6b5) of the character's shader copies when they are made. Model place 0 is not what is seen on bikini and mask.
- The mod finds its row by two of the model's own bumps/detail/shine-2 handles and keeps writing the picture (mesh.rs fill_rows). Not tested in game yet.
- 2026-12-04: rows with a tint palette show palette[gray of the picture], so our picture with a plain palette came out white. Now: texture.png = gray indices (2k+1)*255/256, palette.png = 256x8, 128 colors two texels each, stored linear; the mod puts palette.png into the row's tint. Not tested in game yet. Which channel is the index, and sRGB handling, are guesses.

## Own pictures through GPU views (2026-12-04, works in game)
- Changing material tables or the character's copies after load changes nothing on screen: the GPU reads textures through views ("vVIE" records, 32 bytes, in the heap at 0x410000; slot = (record - 0x410000) / 32). A placed view's words: low 32 bits of the address, then kind 2 << 30 | shape << 8 | address bits 32-39.
- Each frame the game writes per-draw blocks of slot numbers (0x100 bytes, in a ring); position 0 is the row picture, position 4 is the picture the palette index comes from.
- A streamed handle (bit 63) points to 8 bytes whose bytes 6-7 are the texture's number; the game's list at RVA 0x09C3E108 holds 16-byte entries, entry n -> texture object. Texture object +0x30 -> {5, 64-bit name hash}; link at +0x50, link+0x18 -> its view.
- The row's original color handle (the mod's cell old for ROW_COLOR) names exactly the texture the piece is drawn with. Copying our picture's view (32 bytes) over that texture's view shows our picture (mask and bikini confirmed by the user, colored by the row palette).
- Don't point other links/objects at our view: freeing then breaks the slot list (crash). Copying view contents is safe; mesh.rs keep_pictures does it every frame and restores on take-off.
- The game rewrites the view when more mips stream in: brief flashes of the game's picture remain (rarer with the per-frame check). A full fix needs to catch that write.
- Runner source (Broadside-RT) helped: crates/victory-gpu/src/descriptor.rs (record format), draw.rs (bakes).

## Stand-alone assets: what stands in the way (2026-12-04, research only)
- The runner reads the game's files straight from the game folder (victory-hle files.rs only maps drive letters), so files we put there are seen.
- Archives are RPF9 ("9FPR"). SixNG reads them by carving zlib streams; it reaches the table of contents only by running the game executable's own code, so the table is protected. A new archive the game accepts would need that protection (we don't break it), unless the game also takes open archives (not checked).
- The game has a pack system: pack/<name>/<name>.rpf, strings "common:/data/levels/%s/dlclist.xml", "setup2.xml", "%s.rpf". The pack list lives inside common.rpf, so a new pack needs a hook that adds its name, plus an archive the game can read.
- No loose-file streaming names found in the executable (no RegisterRawStreamingFile-like string); the mod already makes textures through the game's own calls (tex_request, txd_store), which is the closest thing.
- Resources would also have to be written in the game's compiled formats (drawable, texture dictionary); only readers exist (SixNG).
- New catalog entries: catalog.rs reads the piece tables in memory; adding entries at run time is untested.

## Other tools (looked at 2026-12-04)
- forge9 (nineforge0/forge9): RPF9 decrypt/list/extract and repack with the TOC enciphered again; patch mods (mod.toml). Says no signature check was found in the game's loader, but no in-game load was tried.
- OpenRage (ragetools/openrage): says the game checks a signature over the TOC when it mounts an archive, so rebuilt archives (add/build/dlc create) are refused; only same-size patched copies keep the signed table (also not tried in game). Its or_loader.dll (victory mods folder) serves loose files: data/<device>/<path> through the fiPackfile vtable at RVA 0x62FD480 (meta/xml/ymt/zmt: peds, outfits, tables), stream/*.gfx UI movies, and files/<path> through CreateFileW/DirectStorage (e.g. ttpf texture pools). Models and textures through the streaming store are not served yet ("waits on a streaming-store seam"). Writers: ttpf replace (texture pack with one texture replaced), in-place geometry replace in a drawable.
- OpenSix (cyberpulse2077/OpenSix): browser/exporter; makes unsigned RPF9 archives (likely refused by the game) and converts to formats of older games on the same engine.
- RageForge (nullbrik), openRAGE (Two-Play): read-only for this game. rage9-re: script data (PSO) and animation (crAnimation) decoders, read-only.
- Way to own assets these point to: new catalog entries as loose data files (loader seam known), a copy of a base drawable/texture with our geometry and pixels (writers exist in OpenRage), served to the streaming store under a new name (the missing piece for everyone).
- Catalogue: SixNG says clothing items live in streamed wardrobe meta resources in packs.rpf (struct f795e8ba, one per ped model), not in path-named data files, so the data/ file seam doesn't reach them. A piece's style names its drawable by model GUID; a new catalogue entry that names an existing drawable still shares (and conflicts with) that drawable. So the crux for own assets is the streaming store: registering new resources (drawable, texture dictionary, wardrobe meta) whose bytes come from us.

## Streaming store (2026-12-04, live research)
- Asset modules are objects in the game image's data. Layout (offsets from the object): +0x00 vtable, +0x08 u32 base index of the module in the global streaming list, +0x10 u32 capacity, +0x18 inline name (small string, e.g. "DwdStore"), +0x30 u32 type id, +0x38 pointer to slot objects (element size = low u32 of +0x40, 8 = one pointer per slot; high u32 of +0x40 = capacity), +0x48/+0x58 used count, +0x60 per-slot u64 array, +0x70 file extension (u32, e.g. "zdd"), +0x80 hash map entries {u64 key, u32 slot, u32 next}, +0x88 their count, +0x90 bucket heads (u32), +0xB0 another per-slot array.
- Generic modules are built by RVA 0x19CA0B0 (this, name, type id, ...); the drawable family and TxdStore are built elsewhere.
- Modules (RVA of object: name, ext, type, base, capacity): 0xA92E700 DwdStore zdd 4 base 0x36E5 cap 0xCDDC; 0xA92E7D0 DrawableStore zdr 2 base 0x104C1 cap 0x29FE0; 0xAB42E88 TxdStore ztd 5 base 0x3A4A1 cap 0x2328; 0xA92E8A0 FragmentStore zft 3; 0xABCC4B8 MetaDataStore zmt 0xB; 0x98D49E0 KitMetaDataStore zkit 0x71; 0x7C21AC8 MapTypesStore ztyp 0x4A; others in tools/research/modscan.py output. ModelInfo is the last (base 0x12AD14, cap 0xEA60): the global list has 0x139774 entries.
- Worn clothing models are in DwdStore, keyed by the 64-bit model id the style holds (style+8, the GUID SixNG lists). Checked: the mask (7E77F1F152779F09) is Dwd slot 0xA187, the bikini top (19DA708AD8608B63) slot 0x5BE7; the slot object is the loaded dictionary. Global streaming index = module base + slot.
- Not found yet: the global streaming info array (what archive entry each index loads from), and the function that registers a new slot (adds a key to the map and an entry to the list).
- Global streaming list: not found by static search yet (module base indices are assigned outside the generic constructor; archive names in the image are obfuscated strings). Archive names exist as plain strings only for the base set ("common.rpf ... textures.rpf") and appdata0.rpf/credits.rpf.
- A loaded drawable dictionary (Dwd slot object) starts with vtable RVA 0x619BB68; +0x08 points to its page map, which sits inside the resource right before the name string "<model>.#dr": u64 zero, u64 counts (0x0201 = 1 virtual, 2 physical chunks?), then u64 chunk words: low 40 bits address, high bits size/flags (mask: 0x150FBF000 itself, 0x1A938000x, 0x51BE30000). This makes a generic copy of a loaded resource possible: copy every chunk, move pointers that fall inside old chunks into the new ones.
- Idea (not tried): register a new Dwd slot (new 64-bit key in the map, objs[slot] = a copy of the base's loaded dictionary) and point a catalogue piece's style at the new key. The copy is then ours alone: no archive, no file writer, no conflict with the base.
- Key map of a store: bucket = key % u32(+0x98); buckets at +0x90 hold entry indices (u32, -1 = none); entries at +0x80 are {u64 key, u32 slot, u32 next}; the entry index equals the slot for normal entries. Lookup method (DwdStore vtable slot 2, RVA 0x2226C30) returns a handle = (u32(+0x0C) & 0x3F) << 22 | slot. +0x60 is a bitmap of slots in use; slot objects at +0x38 (RVA 0x3B530 = get slot object).
- Module registry: RVA 0xABCD200 -> 48 entries {module pointer, u32 base, u32 module id}, count u16 at 0xABCD208; global index -> module by binary search (RVA 0x4DA24E0).
- Catalogue variant record (0xB8 bytes) holds the model key at +8 (mask: parent piece 45C56B41).
- Test (failed): an alias entry (new key -> the mask's slot) plus the mask variant's key changed to it. After Test pieces the mask was gone and its slot object was released. So something besides the key map stands between a variant's key and loading (per-character requests, kit meta data, or the streaming list). Restored.
- Per-model dependency records (seen at 0x55C1119C0 in one run, 0x20-byte pairs): {key, 1, 0, 0} then {key, k2, k3, flags (0x1 or 0x17)}. For the mask: 7E77F1F152779F09 -> 62708774B16C1EBC, E2F7D8ACF1F65F49, 1. The variant record holds other keys too (+0x10 764733E0AB30B836, +0x18 2B292D91A057F571 = the bump texture's hash, +0x20 580578397F068EE9). A new key has no such record, which may be why the alias test loaded nothing. Owner of these records not found.
- No pointer from the character to the loaded dictionary object, and no stored handle (module << 22 | slot) found: the per-character link to a loaded model goes another way.
- OpenRage's loader doc lists no streaming-store seam either (as of 2026-12-04).
- Second alias test (map entry + style + the mask's relation record switched to the new key): the mod log said "not worn: 6EE43AA6 style 44E21C90", so the game refused to put the piece on at all, before any loading. Restored.
- Candidate gate: an object at 0x54F880000 in that run (vtable RVA 0x65C3408, not a store slot, built at start) holds a Swiss-style hash table: +0x10 u32 0x100, +0x14 u32 0xB50, +0x18 groups. A group is 16 control bytes then 16 slots of 0x20 bytes {u64 key, 0, 0, pointer}; the mask's slot points to 0x54F8AD7F0 (hashes inside, unknown meaning). Keys are model ids (mask and bikini found). Inserting a key needs the table's hash function (control byte and group), not found yet.
- The relation records live in a loaded PSIN (binary XML) data file, not a store slot (block starts with "PSIN", then section table: {u16 type, u16 ?, u32 size, pointer}).
- Warning (2026-12-04): the game's autosave kept the test pieces from the memory experiments, and loading that save hung the GPU at start ("device removed 0x887A0006") until another save was loaded. Before memory experiments, avoid autosaves or take the test pieces off before the game saves.
- Traces (2026-12-04, mod trace.rs, kept in backups/src-with-trace and the current build): the store's virtual key lookup (DwdStore vtable +0x10) is not called while dressing. A detour on the slot getter (RVA 0x3B530) with the caller's address showed the worn models' slots read from RVA 0x2C899 (module method: slot object), 0x1F6DD0D/0x1F6DD30 (module methods), and 0x469645 etc. inside RVA 0x469440: a per-character function that walks records of 0x110 bytes (+0x20 array, count at +0x1C) holding three store handles at +0x28, +0x2C, +0x30 (a model and its two related models, as in the relation records), and writes the slot objects' +0x30 -> [0] into a 0x50-byte array. Non-virtual "has key" copies of the map lookup exist (e.g. RVA 0x1D5A300, 0x1D5A3F0).
- The new key is known only to DwdStore among stores; no BVH or other store holds model ids.
- Trace of RVA 0x469440's objects: {+0x1C count, +0x20 records of 0x110 bytes, +0x30 output}; records hold store handles as u32 0x0080xxxx (module 2 = DwdStore, slot in the low 22 bits) at +0x28/+0x2C/+0x30. The traced objects held hair/face-range slots, not the mask; no u32 handle 0x0080A187 (mask) or 0x00805BE7 (bikini) exists in memory while they are worn, so worn pieces reach their models some other way. The earlier "Swiss table with 0x110 groups" lead (RVA 0x2B74B60) is a generic hash-table rehash, not character data.
- Trace of all six key-map lookups (DwdStore vtable +0x10 and non-virtual copies at RVA 0x1D5A310, 0x1D5A3E0, 0x23C4F60, 0x23C50C0, 0x55AADA0), watching the mask, bikini and new key: none of them saw any of these keys during Test pieces, even for the bikini that dressed fine. So dressing does not resolve a style's model id through the stores' key maps at all; the link from a worn piece to its model is made some other way (not found). The variant record's +0xA8 points to tag lists (hash sets with counts), not model references. Trace sources: backups/src-with-trace3.
- Guard-page trace (trace.rs in the current build; addresses to watch come from mods/viper_appearance_menu/trace.txt): while dressing, the style's model id (+8) is read only at RVA 0x3E4AC3E, in RVA 0x3E4AB30, which copies the style's four keys (+8, +0x10, +0x18, +0x20) into a 0x80-byte info entry (+0x10.. +0x28), walking up parent pieces; its only caller is RVA 0x2791FA0 (info entries in an array at +0x200, count +0x1FC of its object), which then calls RVA 0x278F750. The relation records were not read at all. The "check table" (vtable RVA 0x65C3408) is a SecMotionAssetMapStore resource (secondary motion), looked up at RVA 0x694704 by model id; not the dressing gate.
- The first trap version crashed the game on a single-step exception: several threads stepped at once. Fixed: every single step is taken as ours and all watched pages are guarded again.

## Own model id accepted (2026-12-04, works in game)
- The guard trap on the gathered piece info showed RVA 0x2790680 reading the model id (info+0x10) and calling RVA 0x257FE90 with the table at *(RVA 0x9DC62C8): the **model registry**. {u32 groups, u32 count, pointer groups}; a group is 0x290 bytes: 16 control bytes, then 16 slots of 0x28 bytes {u64 key, u64 key again, u64 related model 1, u64 related model 2, u32 0, u32 id}. Hash: control = key & 0x7F, group = (low 32 bits >> 7) & (groups - 1), next group on a miss. Mask: {7E77F1F152779F09 x2, 62708774B16C1EBC, E2F7D8ACF1F65F49, 0, 0x139EC}. The next u32/pointer pair at +0x10 is a second table of the same kind (used by RVA 0x257FF60 for the style's second key).
- Test that worked: a new key 7E77F1F152779F0A inserted in the registry (copy of the mask's slot, key fields changed, count + 1) and in DwdStore's key map (pointing at the mask's slot), and the mask style's model id switched to it: Test pieces put the mask on under the new id. The fur (groom) was missing: grooms are found by the model id somewhere else.
- So a piece can use a model id the game never shipped. Next: point the new key at a slot holding a copy of the model, and register the groom.
- Loading a store slot (trap on an empty Dwd slot while a mask was put on): the slot object is written at RVA 0x1F6DD11 (module method) from RVA 0x258BD70; RVA 0x258BE00 (r13 = streaming engine, r14 = global index, rsi = request) checks the slot first (module vtable +0x68 at RVA 0x258C664). Engine object in that run: 0x7016B0B00; +0x14 selects one of two record lists per bucket; bucket = index % 503, at engine + bucket*0xA0: +0x20 {u32 capacity, u32 count, pointer} list 0, +0x30 the same for list 1, +0x98 a bitmap pointer. Records (0x1C bytes) exist only for requested objects: {u32 index (low 28 bits), u32 location? (0x0004C494 for one mask), u32 0x80000000, 0, ..., +0x16 module id (2 = DwdStore), +0x17, +0x18 flags, +0x1A u16 state}. RVA 0x4E4F4F0 finds a record by index; RVA 0x258B030/0x258B1F6/0x258B904 copy records between the two lists each frame.
- Not found yet: the permanent place the location field comes from when a request is made (needed to have the game load a second copy into a new slot).
- Correction: a request record's second u32 is not an archive location but another global index (0x0FFFFFFF = none), most likely a dependency; so the records don't say where an object is read from, and that place is still unknown.
- Idea (not tried): "donor" models. Give the new model id the slot of a rarely worn model of the same kind (the alias test showed a new id can point at any slot), let the game stream that donor itself, and let the mod put the custom shape and picture on the donor instead of on the base the user chose. The custom piece then has its own model id and its own GPU data, and conflicts only with whoever wears the donor.
- Correction of the correction: the second u32 of a request record is the object's file number after all. Caught by polling the buckets while mask 047 loaded: mask 047 (index 0xD86C) 0x4C604, its related models 0x4C5B0 and 0x4C60F, mask 027 0x4C494 (records with 0x0FFFFFFF are objects not read from an archive). In packs.rpf (SixNG toc) mask 047 is nested table 46, row 115, so the number is a global file numbering, not archive << 16 | row.
- No flat or per-slot table from index or slot to this number exists (searched strides 4..64). A list {0x5004C60F, 0x5004C604, 0x5004C5B0} (the mask with its related models) was seen at 0x8189EC588 in that run. New records seem to be made in a pending list first (engine +0x16838 count, +0x16840 entries of 16 bytes; RVA 0x9DAFB0 works on them) and copied into the buckets by RVA 0x258B030.

## Copy test (alias6) — crash, and what it shows (2026-12-04)

- Setup: new DwdStore slot S = cap-1 (0xCDDB, global index 0x36E5+0xCDDB = 0x104C0) with its own pool entry key = original mask id (not chained), bitmap bit set, objs[S] = 0; alias K -> S; registry entry for K; mask style -> K.
- Result: crash when dressing. RVA 0x2593927: `rcx = *(RVA 0x98D4B30)` (file device table), `edx = record+4` (file number), call 0x4EFC9F0 -> 0x4EFCA30.
- 0x4EFCA30 decodes the file number: device = number >> 16 (>= 0x3E8 goes to a second list at +0x20, else list at +0x10), entry = low 16 bits; returns `list[device]`, then `->vtable+0x78` gives the archive entry. Mask 0x4C604 = device 4, entry 0xC604.
- For S the record's file number was 0xFFFFFFFF (rdx), so the device lookup read garbage. So **the game does not take the file from the pool entry key**: the request record gets its file number from some table keyed by global index (or store slot), where an unused slot holds -1.
- Next: find that table. Candidates: store extension at +0x70, or a u32 array where [0xD86C] (or [0xA187]) = 0x4C604 and [0x104C0] (or [0xCDDB]) = 0xFFFFFFFF. Writing the original file number into S's entry there should make the game load a second, independent copy.

## Where a request's file number comes from (2026-12-05)

- No table "slot -> file number" exists in plain form (searched u32/u16, strides 2..64, with the mask and two related models; none). No pointer to the per-file entry either.
- Per-file array of archive 4: 32-byte entries, +0x10 = own number (0x4C604 at 0xD9C060); indexed by entry, not by slot.
- Free store slots: objs[slot] is the free list (next free slot; 0xFFFFFFFE ends it). alias6 broke this list (objs[0xCDDA] still pointed at S).
- Records are made by RVA 0x9DAFB0 (called from 0x5441DC0, per frame) from **request batches**: engine+0x16710 -> 8 batches of 0x2CA8 bytes {u32 cap, u32 count, ptr entries, ...}; entries 16 bytes {u32 global index (0xFFFFFFF = empty), u16 module, u16, u32 FILE NUMBER, u16 flags}. 0x9DB3E3: record+4 = entry+8. So the file number is supplied by whoever queues the request.
- Engine object this run: 0xD016B0B00 (find with engfind.py: bucket lists at +b*0xA0+0x20/0x30, +0x14 selects).
- Next: trap the batch arrays with the reader instructions (0x9DB00C, 0x9DB11B, 0x9DB0F6, 0x9DB128, 0x9DB0A3, 0x9DB0AD, 0x9DB0D5) ignored, to find the code that queues requests and where it takes the file number. trace.txt now takes lines "- rva" to ignore.

### Correction: record+4 is the PARENT, not a file number

- Batch writers (trap with readers ignored): 0x258C0CD..0x258C118 and 0x258C2F6..0x258C345 expand a record's dependencies: `module(rec+0x16)->vtable+0xA0(slot)` lists dependency indices, and each gets a batch entry {dep index, +4 u16 module of parent, **+8 = parent record's index**, +0xC refcount}. 0x258B4B1..0x258B4E1 adds entries with +8 = 0xFFFFFFF (no parent).
- So record+4 = index of the object that asked for this one. Mask 0xD86C has parent 0x4C604; related models 0x4C5B0, 0x4C60F.
- Module registry entries are {module, END index, id}: module i spans [end of i-1, end of i). 0x4C421..0x4D3C1 is **fwDummyStore** (cap 0xFA0): the parents are dummy slots 0x1E3 / 0x18F / 0x1EE. Most likely these stand for the nested archives that hold the files (to be confirmed).
- The crash with the copy: S was requested with no parent (record+4 = 0xFFFFFFFF); code at 0x2593927 resolves the parent through *(RVA 0x98D4B30) (0x4EFCA30: list[index >> 16], vtable+0x78) and read garbage.
- The u32 search for (0x1E3 << 16) at strides found only a dense sorted array (0xEF00931D4, copy at 0x6A33E31D4): likely a coincidence.
- Next: find where a root request (dressing) gets its parent: make S a dependency of the same dummy parent, or request S with parent 0x4C604 (write the batch entry +8 ourselves).

## SUCCESS: an independent copy of a model under a new id (2026-12-05, alias7.py)

- Object -> file table: `*(RVA 0xABCC598)` = u32 per global index (file handle, e.g. mask 0x0F070093; -1 for unused), bitmap `*(RVA 0xABCC5B0)` (bit per global index, set = has a file). Read by RVA 0x4EFC970 / checked by 0x4EFC8E0. Handle: device = handle >> 16 (>= 0x3E8 uses the second list), entry = low 16 bits; device list `*(RVA 0x98D4B30)`.
- Record+4 is NOT the file: it is the requester (varies per run, e.g. 0x4C4E5). Roots without a requester go through the bitmap check; with bit 0 they take the requester path and crash on -1 (the alias6 crash).
- Recipe (DwdStore, slot S free, G = 0x36E5 + S): pool[S] = {original id, S, 0xFFFFFFFF} (unchained); bitmap bit S set; objs[S] = 0; cut S out of the free list (objs[S-1] pointed at S); alias entry {new id K, S} chained into bucket K % nb; registry entry for K (copy of the original's, keys = K); file table[G] = table[original G]; file bitmap bit G set; style -> K.
- Result: the mask is worn, objs[S] got its own loaded object (0x65B08F000) while the original slot stayed unloaded. A separate copy, which can be changed without touching the original.
- Undo order: style back first, re-dress, then the rest (alias7.py restore); or just close the game.
- Still missing: the fur (groom) for the new id; textures come with the copy's own dependencies.

## Copies in the mod: first test (2026-12-05)

- `copy.rs` makes the copy (two free slots taken out of the free list: S and an alias slot), Test pieces puts the style on the copy's id while the player is dressed, then back, and dresses a second character (player's model) in the bases.
- The copy loads and the custom shape goes only to it (`Copy::holds`: the model name is ~0xC58 above the object start). But ~3 s after the style went back, the copy's object pointer became 0: the game gathers the style again later and dropped the copy, so the player ends up on the original.
- Textures are shared anyway: the row's colour handle is a block outside the model (`0x8000000D0EE9C6B8`, number 0x38B / 0x4731 in the streamed texture list), the same for copy and original. The view copy paints every wearer; the second character shows our gray picture with its own palette.
- Needed for real separation: (1) the new id per character, not per style (detour where the piece info is gathered, RVA 0x3E4AB30 / 0x278F750, and swap the id only for the player's ped); (2) own texture entries for the copy (a free streamed-list entry pointing at our texture, and the copy's material handle pointed at it), which also ends the flicker.

## Per-character swap (2026-12-05, swap.rs)

- Detour of RVA 0x278F750 (rcx = gathering object, 11th arg = info). The gathering objects are 0x480-byte pool elements (vtable RVA 0x62EAD78 at -0x78); no pointer to the ped or its drawable in them, one level deep, or in the ped's first 0x3000 bytes.
- The u64 at gathering+0x100 (e.g. 0x28664154_A9B35519) differs per gathering, high half constant: a request id, not a character id. Binding swaps to it worked for the first dressing only: both copies loaded (mask, bikini) and the player wore them, but ~13 s later both copies were unloaded again: the game gathers again later under another id (or through the other caller of RVA 0x3E4AB30, 0x2795D53 / 0x2795DB0, which may not go through 0x278F750).
- The mesh scan is slow: the bikini copy's name was found only after the copy was gone.
- Textures stay shared (row colour handle outside the model, streamed list number 0x518F), so the NPC's mask still shows our gray picture with its own palette.
- Ways on: find a stable per-character key (what the ped's own data holds when it asks to be dressed), or hook 0x3E4AB30 / both callers; or patch the ped's own piece entry to the copy's object after dressing. For pictures: own streamed-list entries for the copy.

## Own catalogue pieces (2026-12-05, works in game)

- `copy::add_piece`: a new piece in the catalogue (`*(RVA 0xAB566C0)`: +0x08 capacity 35000, +0x0C count, +0x10 records of 0x58, +0x18 groups (2048), +0x1C keys count, +0x20 groups of 0xD0 = 16 control bytes + 16 keys {u32 hash, u32 record, u32 1}; control = hash & 0x7F, group = (hash >> 7) & (n - 1), linear probing). The record is the base's with its own hash, the base as parent, and one own variant (0xB8, copy of the base's style with the model id of the copy). The hash comes from the custom model's name (FNV-1a), the same in every game.
- The player wears the new piece, the second character the base: separate models, and the copy stays loaded (no swap hook needed; swap.rs was dropped).
- Pictures: with the shared-texture view swap off for copies, the second character shows the clean original. The copy's material gets our picture (colour and also 0xCDB6A6B5), and the piece is put on again, but on screen the palette index still comes from the original texture: the per-character texture lists (built at dressing, e.g. at 0xD387B4BF8, holding the shared streamed handle) are made by texture name, not from the material values; changing those lists after the fact does nothing either.
- Next for pictures: give the copy's material its own texture name (a name the streamed texture table resolves to our texture), or catch where the lists are built.
- Saves: the new piece hash ends up in saves; the mod must register it before a save loads (not done yet).

## Crash on start after wearing own catalogue pieces (2026-12-05)

- The player wore the new pieces (Plague mask A859C9A9, bikini 7A0D0ABD), the game saved, and the next start crashed with a breakpoint (an assert) at RVA 0x31F50 from 0x4E319DB while loading. Most likely the save names pieces the catalogue doesn't have yet: the mod makes them only on Test pieces, and its start hooks run after the save is loaded.
- Needed: the pieces must exist before a save loads (register from a thread once the catalogue is filled, or detour the catalogue lookup so an unknown custom hash falls back to its base), and/or keep custom hashes out of saves.
- Related models: the mask has two related models (registry +0x10/+0x18, DwdStore slots 0xA167 / 0xA20B, same model name) that are drawn close up. A copy must copy them too and name them in its registry entry, or close up it shows the original shape (copy.rs make() does this now).

## SUCCESS: a downloaded model on a separate copy (2026-12-05)

- A free textured plague mask (Sketchfab, 1466 vertices) fitted onto the monkey mask base with `tools/research/fitmask.py` (world transform applied, turned half round, scaled to the base's width, top and back aligned; 128-colour palette pair). Test pieces: the player wears it close up and far away (model + both related models copied and changed in the frame they load), the second character wears the untouched base.
- Close-up shape needed the related models copied too; the change has to land before the copy is first drawn (fresh_copies, and Test pieces loads the copies before dressing).
- The hangs on start that day came from saves holding the new pieces: a clean manual save loads fine with the same build.
- Still to do: protect saves (register pieces before a save loads, or fall back to the base); the fit (the mask sits tilted, beak down); check colours.

## Save guard and a crash while wearing (2026-12-05)

- guard.rs: the piece lookup wrapper (RVA 0x65FB0: `cl` table number, `edx` hash; tables at *(RVA 0xAB566C0), 0x30 bytes each, 0 = pieces; the lookup itself RVA 0x3E24460, Swiss table) is replaced by the same code plus a check: a custom hash from `pieces.txt` (mod folder, `hash base` per line, written when a piece is made, read when the mod loads) that isn't in the catalogue yet is looked up as its base. Not tested yet.
- A crash after some minutes wearing the plague mask copy: access to reserved memory at RVA 0xB0E3626 (outside the executable's own sections, i.e. code the runner added), scanning a block at 0x66E8B0000. Cause unknown; maybe related to the changed copies (geometry counts, BVH) or unrelated.
- Hot reload doesn't work under this runner (2026-12-05): with a `hotreload` folder the launcher (VIper 0.2.22) links the host and leaves out `mods\<name>.dll`, but the runner's loader refuses the copied DLL ("the game's loader refused ...vcruntime140_viper_hot_..."), so the mod isn't loaded at all. Folder removed again.

## State at the end of 2026-12-05

- Works in game: own catalogue pieces (copy.rs add_piece) that name copies of the base's model and its two related models; the custom shape goes into the copies in the frame they load; Test pieces loads the copies first, then dresses the player, and a second character (player's model) wears the bases. The save guard (guard.rs, pieces.txt) let a save holding a custom piece load with its base.
- Textures: the material's real texture is the parameter 0xCDB6A6B5 (the colour slot 0xC8E8C282 holds a placeholder). A direct texture pointer written there before dressing is ignored. Built but NOT tested: the copy gets streamed handles of its own (mesh.rs own_handle: a free entry of the streamed texture list, RVA 0x09C3E108, points at our texture; an 8-byte block like the game's names it).
- Open: an unexplained crash after minutes in the mask (RVA 0xB0E3626, code the runner adds); random GPU hangs while loading (1 of 8 starts on 2026-12-05); hot reload refused by the runner's loader; Store.at and catalog::style_record unused (warnings).
- Keep a clean manual save; after tests prefer it over the autosave.
- 2026-12-06: the save guard made loading hang (the same build with guard::start() off loaded). Rewritten (keeps r8-r11 and xmm0-5 around the Rust call, skips it with no custom pieces known, no memory reads per lookup). TO CHECK on the next game start: does a save load with the new guard?
- 2026-12-06: own streamed handles for copies (an entry of the streamed texture list pointing at our texture, number 0xAE9E) crashed the game soon after (RVA 0x50E2153 reads through a page table: `lea rdx,[rip+..]; mov rax,[rdx+rax*8]; sub rcx,[rax]; mov rdx,[rax+0x10]; and rax,0x7FFFFFFF8; mov rax,[rdx+rax]`): the list's textures must live in the streaming pool. Turned off (OWN_HANDLES_OFF). Texture still wrong on the copy.
- Next idea for copy textures: make the copy's texture come from a copy of the base's texture dictionary (TxdStore slot copy, same trick as DwdStore) so the game itself streams a separate texture into its own pool, and then the view copy (keep_pictures) on that separate texture only touches the copy.
- 2026-12-06: the rewritten guard loads saves fine. In a test the plague mask came off the player some time after Test pieces; the mod had "put the piece on again" three times (the last 26 s after dressing). For copies this step is now skipped (they are changed before they are worn). One related model of the mask has room for only 587 vertices (835 of 1705 triangles left out there).
- Pressing Test pieces again in the same game: the mask stayed on (texture still wrong), so the loss came from the re-dress step, not from the copy itself.
- After a restart with re-dress skipped for copies: the save loaded (guard ok), Test pieces put the plague mask on and it stayed on. Texture still wrong (next: copy the base's texture dictionary).
- Where the mask's texture lives (2026-12-06): the streamed handle block (8 bytes, number at +6, here 0x5AB) -> streamed list entry -> texture object on the heap (not inside a TxdStore resource: no store's object is near it). Texture object +0x30 -> {5, name hash 0xDF3615ADFB1F4787}. The name hash is also inside each model resource (original and our copies, e.g. copy at 0x6DFF13F68), in a global table near the handle blocks (0xD0F7B6EF8) and at 0xD190B4458.., so textures are a separate streaming system keyed by name hash; a TxdStore slot copy is probably not the way. Idea: give the copy's texture reference a new name hash and register that name in the global table, pointing at a texture of the game's own streaming pool (a pool entry of our own crashed the game).
- Name swap test (2026-12-06): before dressing, the copy's main texture name hash was replaced with its bumps texture's name (3 + 6 places in the copies); nothing changed on screen. Texture names are resolved when the model loads, not when someone is dressed. So a copy's own texture needs its names changed while it loads (hook the load/fixup, e.g. around the store's placing method RVA 0x1F6DD11), or the texture must be resolved some other way. Test turned off (NAME_SWAP_TEST).
- Texture handles (trap on the name table, 2026-12-06): a handle points at an 8-byte descriptor {u32 (low 12 bits: pool, index into 0x38-byte records at RVA 0x9C3E1D0), byte +4: page of the translation table, u16 +6: number in the streamed list, 0 = not yet}. RVA 0xE9BE0(descriptor, count) takes/releases a texture: with number 0 it calls 0x55CC180 to get a number, reads the texture's name through 0x50E2130 (the descriptor's address is translated through a page table at RVA 0x92A0F20-ish into the parallel name table: that is the read that crashed with our own entry), makes the texture object with 0x501F1A0(name, pool) and puts it in the streamed list. So the descriptors and the name table are parallel paged arrays.
- Next test built: a copy's picture place gets the game's own bumps handle before dressing (HANDLE_SWAP_TEST), to see whether material handles are read at dressing. If yes: a "donor" texture of the game (rare one) whose view gets our picture can serve the copy alone.
- Handle swap test (2026-12-06): the bumps handle in the copy's material (written before dressing) changed nothing; nor did writing it into three more holders of the mask's handle found in the 0xF... heap (lists next to the other handles of the same material, likely made at load), even after dressing again twice. Textures of a model are bound when it loads, somewhere not found yet (possibly in the runner). Ways left: change the copy's texture references during its load (hook the load), or donor textures: give the copy (at load) handles of rarely used game textures and paint our picture over the donor's view.
- Afterwards those three holders read the original handle again (the game rebuilt them when dressing), although the copy's material held the bumps handle: they are rebuilt from a source made at load, not from the material we change.
- Decision (2026-12-06): no donor textures or models except for tests; the way for textures is changing the copy while it loads (own texture names registered with own textures in the game's own texture system). The installed build still has HANDLE_SWAP_TEST = true: turn it off first next time.
- Why a self-standing texture is hard (2026-12-06): when the copy loaded under the trap, the name table entry of its texture was read once, by "take texture" (RVA 0xE9BE0 via 0x50E2130), not by a name search; the model's handles seem to be fixed up from pool + index, and the descriptors and the name table are paged arrays built from the archives. The texture object is made from the name by reading the texture's data from the archive. So an own texture needs an own descriptor in a pool whose data the game can read: in effect an own archive (the "own .rpf" feature) or a hook where the game reads texture data. HANDLE_SWAP_TEST is off again (build installed).
- Decision (2026-12-06): next work starts with an own archive for custom pieces (models and textures the game reads like its own files), not the read hook. Known blockers from earlier: archives carry a signed table of contents, no breaking of encryption; see "Stand-alone assets" above. First step: study how the runner/game mounts archives and whether an unencrypted/unsigned archive (or an extra device) can be registered.

## Own archive: first look (2026-12-06)

- Textures don't live in the .rpf archives: they are in texture pools on disk, `data/ttdb/<group>/*.ttpf` (graphics, interiors, lighting, maps, peds, props, terrain, ui, vehicles, vfx, weapons; peds: ttdb_peds_0_3..3_3, decorations_0_3..3_3, peds_loose). Loose files in the game folder.
- A .ttpf starts with magic "RDS5", then u32 12957 (0x329D, likely entry count), u32 409600000, u32 369098752, then a table of u32 pairs (e.g. 0x195, 0, 0xA0000875, 0x0F50001B, ...). The header is plain, not enciphered (the .rpf tables of contents are).
- The game knows them by path: strings "platform:/ttdb/peds/peds_loose" etc. in memory (list around 0xD0E358810.., from data in an archive, not from the executable). A record with a hash before the path at 0xD248B2E78 (`a1caf6f1 10626dbf` then the path).
- The descriptor's low 12 bits index 0x38-byte texture format records at RVA 0x9C3E1D0 (BC formats and sizes; 3075 in use), not pools.
- So own textures may be possible as an own .ttpf pool: write a pool file in the same format and get the game to register it (find the pool list and how a pool's names become name-table pages and descriptors). OpenRage has a ttpf writer ("ttpf replace").
- .ttpf format (OpenRage, its ttpf reader in or-io, read on GitHub): `RDS5` header (0x10) + a table of 8-byte rows whose bodies (stored or zlib; BC textures may use the BCPack coder) decode into one memory image; row 0 is the `ETPF` directory (version 2, platform letter), 16-byte entries per texture plus an 8-byte key each = 64-bit hash of the texture's lower-cased name (the sorted hashes seen at file offset ~0x329E0). A bare `ETPF` file (no row table) is also a pack. OpenRage can write packs (replace a texture, relayout; or-cli ttpf.rs, ttpf_author.rs).
- So the game's paged name table and descriptors very likely come straight from the packs' key lists. An own pack (data/ttdb/<ours>/<ours>.ttpf with our textures under new keys) would give own textures, if the game mounts it: the pack list ("platform:/ttdb/..." strings) comes from data in an archive, so the mod must add its pack path before the packs are mounted (the save guard shows a hook at DLL load runs early enough for save loading; to check for pack mounting). Then a copy's material names our key at load (by changing the copy's file data while it loads, or the name it carries).
- Next: find the code that mounts the ttdb packs (who reads the "platform:/ttdb/..." list) and whether it runs after the mod is loaded; try writing a minimal bare-ETPF pack with one texture.
