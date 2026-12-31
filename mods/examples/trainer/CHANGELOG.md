# Changelog

## v0.3.7-beta.9

- **Auto-Drive: Mission Marker Support (`Vehicles → Auto-Drive: Mission Markers` & `Vehicles → Auto Drive`)**:
  - Added persisted `Auto-Drive: Mission Markers` toggle (default `ON`, also exposed in the launcher settings UI `viper_trainer.ui.html` as `auto_drive_mission_markers`).
  - When enabled and no manual purple waypoint is set, both native RAGE Auto-Drive and Experimental Custom Smart Auto-Drive automatically resolve the active Mission Objective marker from GTA VI's live `BLIP_POOL` (supporting both point and radius/area mission markers, prioritizing GPS/radar-edge and primary mission objectives while filtering out static map POIs such as shops, safehouses, garages, and activities, as well as hidden/locked/unavailable blips and the player waypoint).
  - Tracks dynamic mission-marker updates/advancements mid-drive and stops cleanly on arrival or when the objective completes/clears.
- **Double-Tap Auto-Drive Hotkey (`Home` within `450 ms`)**:
  - Single-tap `Home`: drives to the manual purple waypoint if set (or falls back to the active mission marker when `Auto-Drive: Mission Markers` is ON); stops if already auto-driving.
  - Double-tap `Home` within `450 ms` (from idle or even while driving to a manual waypoint): explicitly targets the active mission marker right away (also available as `Vehicles → Auto Drive → Drive to Mission Marker`).
  - Requested by Sean Diaz Tech.

## v0.3.7-beta.8

- **Menu Version Line (`Version: v0.3.7-beta.8`)**: added a clear read-only `Version` row (from
  `CARGO_PKG_VERSION`) to the trainer's main menu so players can immediately verify which build is
  loaded.
- **Explicit `Auto-Load on Startup`, `Unlock Experimental (EXP)` & `Save Settings Now`**:
  - Added `Auto-Load on Startup` (ON by default, persisted as `menu.auto_load`), `Unlock
    Experimental (EXP)` (persisted as `menu.experimental`), and `Save Settings Now` (flushes
    `store.txt` immediately and reports saved count) to the trainer's main menu.
  - **Fixed EXP & toggled settings not auto-loading on startup**:
    - Saved/migrated EXP toggles (`remember.<page>.<id>`) now automatically unlock EXP during
      startup replay even if `menu.experimental` wasn't previously written to `store.txt`.
    - Toggling `Weapons → Infinite Ammo` now syncs `remember.player.infinite_ammo` so it persists
      and restores on startup regardless of whether you toggled it in `Player` or `Weapons`.
    - Raised `MenuDriver`'s startup replay page cap (`MAX_PAGES`) from `32` to `128` (and
      prioritized pages with saved settings first) so deep submenus such as `Vehicles → Auto Drive`
      (`Custom Smart Auto-Drive`) are never truncated out of startup replay.
    - Flushes dirty `store.txt` entries on mod unload as well as menu close.
  - Requested by Sean Diaz Tech.

## v0.3.7-beta.7

- **Custom Smart Auto-Drive (Experimental) (`Vehicles → Auto Drive → Custom Smart Auto-Drive`).**
  New opt-in, persisted closed-loop steering/throttle/brake controller driven directly via GTA VI's
  `VehicleControlComponent` (`GetVehicleControlComponent` + `VehicleControl_SetChannel`) without
  placing `TASK_VEHICLE_DRIVE_TO_COORD` on the player ped:
  - **Full player freedom**: aim & shoot (drive-by), honk the horn, look around, and seamlessly
    override steering at any time without RAGE's AI task locking controls; brake/handbrake or press
    Home to disengage cleanly.
  - **Road-node lookahead & right-hand lane keeping** via `GET_CLOSEST_VEHICLE_NODE_WITH_HEADING`.
  - **Speed-adaptive cornering** (slows smoothly into sharp turns instead of overshooting) and
    **ahead traffic/pedestrian scanning** (progressive following/braking + gentle lateral avoidance
    around stopped cars).
  - Existing RAGE Auto Drive remains intact when the toggle is OFF.
  - Requested & green-lit by Sean Diaz Tech.

## v0.3.7-beta.6

- **Auto Drive smoother turns & strict red-light stops.** Added GTA V's
  `DF_UseStringPullingAtJunctions` (`0x0200_0000`) to `STYLE_LAW` (`33_816_739`) for smoother
  steering arcs through intersections, lowered `AGGRESSIVENESS_LAW` from `0.5` to `0.25` (inside
  RAGE's `0.0-0.3` strict traffic-law band so red lights are never skipped and turns stay smooth),
  and tuned `ROAD_LIMIT_CAP_KMH` to `110 km/h` (~68 mph).
- **Speed & Engine HUD (`Vehicles → Speed & Engine HUD`).** New persisted toggle displaying live
  vehicle speed (`MPH | KM/H`) and engine state (`Engine: ON / OFF`) in subtle bottom-center HUD
  text while in a vehicle, automatically hiding when on foot.
- Thanks to Sean Diaz Tech for the feedback and screenshot.

## v0.3.7-beta.5

- **Toggles and the EXP unlock now save and restore reliably across restarts.**
  - Unlocking Experimental (EXP) rows in the menu is now persisted to the mod's `store.txt`
    (`menu.experimental = 1`) and reloaded before startup replay, so you no longer have to
    re-unlock EXP every session AND all saved EXP toggles (`Infinite Ammo`, `Infinite Stamina`,
    `Fast Run`, `Bulletproof`, `Everyone Ignores`, `Infinite Focus`, `Max Accuracy`, `Weather`,
    `Clock HUD`, etc.) now actually restore on startup instead of being skipped as locked.
  - Fixed a race in `MenuDriver` where toggling a row on a freshly opened submenu before the next
    frame's `observe()` pass saw `default = None` and silently dropped the save.
  - Flushes `store.txt` immediately when closing the menu if any setting changed.
  - Thanks to Sean Diaz Tech for the report.
- Includes `v0.3.7-beta.4` (Auto Drive strict lane-keeping, green-light & highway pace fixes).

## v0.3.7-beta.4

- **Auto Drive (Law-abiding) strict lane-keeping, no reversing at lights, and full highway pace.**
  Switched `STYLE_LAW` from `786603` (`DRIVINGMODE_STOPFORCARS`, which includes
  `DF_SteerAroundStationaryVehicles` `8` and `DF_ChangeLanesAroundObstructions` `524288` — the
  flags that make RAGE back up and pull around cars stopped at red lights) to GTA V's strict
  law-abiding bitmask `262307` (`DRIVINGMODE_STOPFORCARS_STRICT | DF_SteerAroundObjects`). Set
  `AGGRESSIVENESS_LAW` to RAGE's neutral `0.5` midpoint (avoiding both `0.65`'s hot-corner spinouts
  and `0.35`/`0.0`'s sluggish highway throttle) and raised `ROAD_LIMIT_CAP_KMH` to `130 km/h`
  (~80 mph) so highways aren't artificially throttled. Thanks to Sean Diaz Tech for the live tests.

## v0.3.7-beta.3

- **Auto Drive (Law-abiding) cornering & traffic-light stability fix.** `v0.3.7-beta.2`'s
  `AGGRESSIVENESS_LAW = 0.65` crossed RAGE's `0.5` aggressive-driver threshold, causing the AI to
  take corners too fast (spinning out/crashing) and become impatient behind stopped cars at traffic
  lights (backing up again). Lowered `AGGRESSIVENESS_LAW` to `0.35` (calm law-abiding band,
  strictly below `0.5`, while still improving pace and following distance over `0.0`) and tuned
  `ROAD_LIMIT_CAP_KMH` to `110 km/h` (~68 mph). Thanks to Sean Diaz Tech for the live test.
- Includes `v0.3.7-beta.1` (green-light reverse fix).

## v0.3.7-beta.2

- **Auto Drive (Law-abiding) now cruises at the road speed limit with a natural following distance.**
  `SET_DRIVER_AGGRESSIVENESS` was previously set to `0.0` (ultra-timid) in Law-abiding mode, which
  in RAGE scales `DF_AdjustCruiseSpeedBasedOnRoadSpeed` down (~10 mph below the posted limit) and
  uses the maximum following-distance buffer behind frontal traffic. Law-abiding mode now uses
  `0.65` aggressiveness (applied *before* `TASK_VEHICLE_DRIVE_TO_COORD` so the task initializes
  with it from frame 0) and raises the Road-limits cruise cap from `100 km/h` to `120 km/h`
  (~75 mph) while `STYLE_LAW` (`786603`) continues to enforce red lights, lane discipline, and
  stopping for cars/peds. Thanks to Sean Diaz Tech for the feedback.
- Includes `v0.3.7-beta.1` (green-light reverse fix).

## v0.3.7-beta.1

- **Auto Drive no longer backs up when a red light turns green.** While waiting at a red light in
  Law-abiding mode, Auto Drive previously triggered its 8 s stuck recovery (`STYLE_UNSTUCK`:
  swerve around all vehicles / go off-road) and its 20 s periodic `TASK_VEHICLE_DRIVE_TO_COORD`
  re-issue while the car was stopped at the intersection, resetting the junction path node and
  queuing an obstacle-avoidance reverse maneuver that fired the instant the light turned green.
  Auto Drive now never re-issues the driving task while stopped at a red light (periodic road-node
  refinement only runs while moving and only if the snapped road node shifted by > 5 m), raises
  Law-abiding stuck recovery to 60 s (clearing `STYLE_UNSTUCK` once moving freely again), and
  applies Driving Style / Speed changes immediately mid-trip. Thanks to Sean Diaz Tech for the
  report.

## v0.3.6

- **Prop, place, character, outfit, scenario and vehicle names show right.** The name tables are
  long strings split over many source lines, and a line that began with a space lost it, so every
  later name was shifted (by up to 94 characters in the prop list: "BoogieBoard 01AB", names cut
  mid-word, the last ones empty). Those spaces are now kept; a test checks known props
  ("Boogie Board 01A", "Buoy Dock 01A Norope", the last one "Wreck Sedan Stanierg2 01A") and that
  no table has a shifted name.
- Includes 0.3.5 (size-aware spawn placement) and 0.3.4 (Auto Drive key messages).

## v0.3.5

- **Big vehicles no longer spawn on top of you.** A Hauners P-996 LAZER (and other jets, big
  planes and boats) was placed at the usual few metres ahead, so its body overlapped the player
  and killed them (or knocked them back when invincible), with or without Warp Into Spawned. Every
  spawned vehicle is now placed by its size, as GTA V trainers do with the model's dimensions: far
  enough ahead that its tail stays 2.5 m clear of you (or of the nose of the car you drive), with
  its wheels on the ground; Warp Into Spawned seats you once it is placed. Thanks to timmyty for
  the report.
- Includes 0.3.4 (Auto Drive key messages and log lines).

## v0.3.4

- **Auto Drive tells you what happened.** Every press of the Auto Drive key now shows a message
  (started, stopped, or why not: no waypoint, not in the driver's seat, cheats off on a
  multiplayer server) and writes a line to `mods\viper-trainer.log`. If Home does nothing at all,
  the key isn't reaching the trainer: use Vehicles → Auto Drive → Drive to Waypoint, or put that
  row on a key or controller combination of your own (Insert, or hold Y, on the row).
- The log says which keyboard source hotkeys read (`hotkeys: reading the keyboard from async`
  when the game window has focus, `game_table` when another window does).

## v0.3.3

- **Auto Drive (Vehicles → Auto Drive, or Home).** In the driver's seat with a waypoint on the map,
  press Home (rebindable as `auto_drive`) and your character drives you there along the roads, the
  way GTA V's autopilot does. Driving Style: Law-abiding stops at red lights and for traffic and
  keeps its lane; Criminal ignores lights, weaves through traffic and overtakes in the oncoming
  lane. Speed: the roads' own limits, 50 / 80 / 120 / 160 km/h, or a custom speed (20 to 300
  km/h). Steering, braking, the handbrake or Home again hands the car back; it stops at the
  waypoint. Requested by Sean Diaz Tech.
- **Weapons → Repair Weapon Wheel.** For throwables the wheel won't select (grenades, sticky
  bombs) or that drop again when picked up: removes every throwable you carry and gives back the
  ones with rounds left, as fresh items with those rounds. Pick a throwable on the page to get it
  back with a full supply even if you don't have it. Other weapons stay as they are. Requested by
  Sean Diaz Tech.

## v0.3.2

- **Every spawned vehicle can be entered.** With 0.3.1 some vehicles (the Bison and Bison 3800)
  refused entry and the player shook his head: 0.3.1 gave spawned vehicles a variation but not the
  data the game builds from it. The game now builds spawned vehicles itself, the way its own
  scripts and the vehicle cheat do (a fraction of a second after the request), so they have their
  full variation, working lights and can be entered. Thanks to A.M for the report.
- The log says whether a spawned vehicle got its lights component ("built ... lights component
  yes").

## v0.3.1

- **Spawned vehicles have working lights.** Cars from the menu had no headlights, brake lights or
  indicators, and the headlight box on the vehicle controls (hold D-Pad Left) was empty: VIper
  created them without a variation, so the game never gave them the parts component that holds the
  light state, and every light command did nothing. They are now created with a variation picked
  the way the game picks one for traffic, so the lights work and come on at night like on any other
  car. Spawned cars may now show the model's other paint and part variations. Thanks to A.M for the
  report.

## v0.3.0

- **The menu remembers your settings.** Every toggle and value you change is kept and comes back
  after a restart, a few seconds after you have control. The old Settings page (Save Current
  Settings / Auto-Load / Clear) is gone; settings saved with it, and the Pocket Cash Cap you chose,
  are moved over once on the first start of this version.
- **Any row on a key.** In the open menu, press Insert (or hold Y) on a row and press a key
  combination (or a controller combination such as LB + A). The row then works with the menu closed.
- **Values change with Left / Right.** Wanted level (new), time of day, weather, game speed (slow
  motion from 0.1x to normal, in place of the on/off row), clock speed, relationship status,
  criminal profile and the pocket cash cap are value rows now, so their extra pages are gone.
- **Every row shows how far it is known to work.** Rows that couldn't be checked yet are marked EXP
  and stay locked until experimental options are on (`experimental = true` under `[viper]`, or
  select a locked row twice). Rows with no working mechanism are greyed out. README.md lists every
  row's status and what it was measured with.
- **Max All Stats raises your stats to the real maximum** (rank 100: max health 200). Before, it
  wrote values below a normal save's own and lowered them (max health 150 to 50).
- **Spawn Prop and World → Props work.** They used to wait for a model request that never loads a
  prop; they now place a copy of a prop whose model is loaded nearby, and the list shows only those
  props, nearest first, with their distance.
- **Character → Spawn Companion / Spawn Prop** now spawn, the same as their hotkeys.
- **Auto-Fill fills the wallet only.** The bank part never landed: on our test save every bank slot
  refused the deposit.
- **No Ragdoll is unavailable** for now: a blast still knocks the player down with it on.
- **Clock speed follows real time** (the framework's clock speed now moves the clock on from real
  time), and Very Fast is 0.5 s per game minute as shown.
- Vehicle Invincible covers whatever vehicle you're in, More Power holds on every vehicle you drive,
  teleports land on the ground (or take you back when it doesn't load), spawned vehicles are
  unlocked, and Control Nearby Character takes only ambient people.
