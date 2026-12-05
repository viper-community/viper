# Wanted features

Listed by the project owner on 2026-12-04. Not started; the design should keep them possible.

1. **Custom models fully separate from the game's assets**, for example packed into their own archive that the mod loads. Blockers found so far: archives have a signed, protected table of contents; clothing items live in streamed wardrobe resources; nobody serves new streamed resources yet. Details at the end of `research-notes.md`.
2. **Finish the Blender add-on** (`tools/blender`).
3. **A rigged model (for example from Mixamo) as a whole character or an NPC.** As a "suit": cut the model into the body's piece slots, move the weights onto the game skeleton's bones in Blender, and hide the body under it (the mod can already hide body regions). As a new kind of NPC it needs a new ped model registered, which runs into the same blocker as point 1.
