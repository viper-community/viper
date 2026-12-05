# Custom models: state of the work

This branch (`dev_custom-models`) holds everything found so far about putting your own 3D models and pictures on worn pieces. It is written so that a person, or an AI agent working for them, can pick the work up from here.

## Goal

Your own 3D model with its own UV layout, worn on a character like any piece (and the same for body parts). Later: models fully separate from the game's own assets, a finished Blender add-on, and a rigged model (for example from Mixamo) used as a whole character.

## What works (checked in game)

| Part | How | Code |
| --- | --- | --- |
| Own shape | The vertex and index buffers of a base piece are rewritten in memory, skinned to the base's bones | `mod/src/mesh.rs`, `mod/src/geo.rs` |
| Hiding the body under a piece | The style's list of hidden body regions is rewritten | `mesh.rs` (`hide`) |
| Material numbers | Shader parameters of the base (bumpiness, tint, ...) | `mesh.rs` (`numbers`) |
| Own picture | Gray values index a 256x8 palette. The picture and palette go into the character's row; the GPU view of the base's own picture gets a copy of our picture's view | `mesh.rs` (`fill_rows`, `keep_pictures`) |
| Menu | "Custom models" lists only folders that hold models. "Test pieces" in the main menu takes everything off and puts on models with `test = yes` | `mod/src/lib.rs`, `mod/src/custom.rs` |
| Separate model per custom piece | A copy of the base's model and of its related (closer) models under new ids, a new catalogue piece that names the copy; the shape goes into the copies in the frame they load, before anyone wears them. The player wears the custom piece, a second character the untouched base | `mod/src/copy.rs`, `mesh.rs` (`fresh_copies`) |
| Saves with custom pieces | The piece lookup is hooked: a custom hash not made yet is looked up as its base (`pieces.txt` in the mod folder) | `mod/src/guard.rs` |

## Known problems

- A picture can flash back to the game's for a moment while the base's texture streams in more detail (seen on a mask, not on a bikini top). The mod puts the view back on every frame; wrapping the runner's device methods that write views (CreateShaderResourceView, CopyDescriptors, CopyDescriptorsSimple) and copying our view back through them did not help either, and was taken out again.
- Without a copy (the older path) the picture and shape change for everyone wearing the same base piece. With a copy the shape is separate, but its texture is not yet: textures are bound when a model loads, from texture pools on disk (see below).
- Colours only through the palette (up to 128).

## Where to read next

1. [research-notes.md](research-notes.md): every finding, with memory layouts, addresses (RVAs of the supported executable) and dead ends. Newest sections are at the end.
2. [guide-ru.md](guide-ru.md): the user guide (Russian): getting a base piece out, editing in Blender, files a custom model needs.
3. [future.md](future.md): the wanted features and what stands in their way.
4. `tools/blender/appearance_menu_tools.py`: the Blender add-on (search a base, fit a model, hide body parts, export to the mod). `pieces.json` is its table of bases.
5. `tools/research/`: the Python scripts used to read (and in two cases write) the running game's memory. See its README.
6. [agent-memory.md](agent-memory.md): what the AI agent keeps between sessions (goals, rules, lessons), for whoever continues.

## How the picture swap works (short)

- Rows: `ped+0x28 -> D`, `D+0x300` and `D+0x5C0` list rows of 0x80 bytes. Row `+0x18` is the colour picture, `+0x20` the palette. The mod finds its row by the base's own texture handles.
- A streamed handle (bit 63 set) points to 8 bytes; bytes 6-7 are a number into the game's streamed texture list (RVA `0x09C3E108`, 16-byte entries, entry -> texture object).
- A texture object has its link at `+0x50`; `link+0x18` is its view: a 32-byte record in the descriptor heap at `0x410000` (`vVIE` tag; the runner's format is documented in its source, `descriptor.rs`).
- The row's original colour handle names the texture the piece is drawn with. Copying our picture's 32-byte view over that texture's view shows our picture. Pointing objects at our view instead breaks the slot list and crashes.


## Newer findings (own model ids and the loading path)

- **A piece can be worn under a model id the game never shipped.** Put the new id into the **model registry** (hash table at `*(RVA 0x9DC62C8)`: groups of 0x290 bytes, 16 control bytes then 16 slots of 0x28 bytes `{key, key, related model 1, related model 2, u32 0, u32 id}`, control = key & 0x7F, group = (low 32 bits >> 7) & (groups - 1)) and into the clothing store's key map (`DwdStore`, RVA 0xA92E700), and point the piece's style at it. Checked in game with a mask (its fur, a groom, was missing: grooms are found elsewhere).
- **How it was found:** guard-page traps from inside the mod (`tools/research/mod_trace/trace.rs`), reading the addresses to watch from `trace.txt`; the trap logs the reading instruction, code addresses on the stack and the callee-saved registers.
- **Loading path:** the style's model id is copied into a short-lived info entry (RVA 0x3E4AB30), looked up in the registry (RVA 0x2790680 -> 0x257FE90), and the streaming engine (RVA 0x258BE00) puts the loaded model into the store slot (RVA 0x1F6DD11). Request records live in 503 buckets of the engine object; each record holds the global index, the object's **file number** (a global numbering over the archives) and the module id.
- **An independent copy of a model under a new id works** (checked in game with a mask): take a free store slot, give it the original model's file through the object -> file table (`*(RVA 0xABCC598)`, u32 per global index, and its bitmap `*(RVA 0xABCC5B0)`), register the new id in the store's key map and the model registry, and point the style at it. The game streams a second object into the new slot while the original slot stays unloaded. The recipe is at the end of `research-notes.md` and in `tools/research/alias7.py`. Still missing: the fur (groom) of the new id; building this into the mod (register on wear, remove before take-off, keep it out of the autosave).

## Newest findings (2026-12-05/06)

- **Own catalogue pieces work** and keep the copy loaded; close up the game draws the related models, which must be copied too. Changes to a copy must land before it is first drawn.
- **Save guard**: the first version hung loading (registers clobbered around the call); the rewritten one keeps the registers and works.
- **Textures** are bound when a model loads and come from texture pools on disk, `data/ttdb/*.ttpf` (plain `RDS5`/`ETPF` format, textures keyed by the hash of their name). Changing a loaded copy's material, names or handles changes nothing; an entry of the game's texture list pointing at our own texture crashed the game. The way chosen: an own texture pool that the mod gets the game to mount, and the copy naming its keys while it loads. No donor textures or models (the piece must affect nothing else).
- A downloaded model (a free plague mask) was fitted onto a mask base with `tools/research/fitmask.py` and worn as a separate model.

## Next steps that were planned

- Own assets: the crux is registering new streamed resources (drawable, texture dictionary, wardrobe meta) whose bytes come from us. Clothing items live in streamed wardrobe meta resources, not in path-named files, and archives carry a signed table of contents. See the end of `research-notes.md`.
- Blender add-on: bring it in line with what works now (palette pictures), test it on real pieces.

## Rules this project keeps

- Texts in the repository talk about the VIper launcher only, not about the game or its version.
- No files of the framework's developers go into the repository; framework changes are a patch (`framework/`).
- No breaking of archive encryption.
