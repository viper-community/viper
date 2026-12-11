import { useEffect, useMemo, useRef, useState } from "react";
import viperLogo from "./assets/viper-logo.jpg";
import { DownloadIcon, MyMods, type DevAccount } from "./MyMods";
import { KeyBindings, isDefaultTrainer, parseKeysSection } from "./KeyBindings";
import { Changelog } from "./Changelog";

export type StepState = "todo" | "now" | "waiting" | "done" | "skipped" | "failed";
export type TabId = "play" | "marketplace" | "installed" | "keybinds" | "changelog" | "mymods" | "create" | "upload";

const REPO_URL = "https://gitlab.com/viper-mods-group/viper";
const DISCORD_URL = "https://discord.gg/4hbkVNgXy";
const SITE_URL = "https://viper-mods.com";
const MODS_SITE_URL = "https://bit.ly/viper-mods";
const CREATE_MOD_PROMPT = `Read the VIper repo (${REPO_URL}) and mod development skill (.agents/skills/viper-modding/SKILL.md) and build a mod that ...`;

export interface StepItem {
  name: string;
  state: StepState;
}

export interface SwitchOffer {
  prefix: string;
  link: string;
}

export interface AuthorInfo {
  name: string;
  socials?: Record<string, string>;
}

export interface StoreModItem {
  id: string;
  name: string;
  version: string;
  author: AuthorInfo | string;
  description: string;
  file: string;
  size: number;
  url?: string;
  sha256?: string;
  uiUrl?: string | null;
  thumbnailUrl?: string | null;
  source: string;
  license: string;
  minViperVersion?: string | null;
  downloads?: number;
  tags?: string[];
  installed: string | null;
  compatible: boolean;
  status?: string | null;
  maintenanceNotes?: string | null;
  warning?: string | null;
  /** The id of the mod that replaces this one; such mods are hidden from the marketplace. */
  supersededBy?: string | null;
  /** A newer test build for players who opted into beta versions of this mod. */
  beta?: { version: string } | null;
  /** The beta build stands in for the stable release (version, download are the beta's). */
  onBeta?: boolean;
}

/** A kept earlier build of an installed mod (rollback). */
export interface ModBackup {
  version: string;
  sha256: string;
  /** Milliseconds since 1970. */
  saved: number;
}

/** A kept build of a mod the store merged into this one. */
export interface RetiredBackup {
  file: string;
  name: string;
  version: string;
  sha256: string;
}

export interface ModReplacement {
  id: string;
  name: string;
  version: string;
}

export interface InstalledModItem {
  name: string;
  displayName: string;
  file: string;
  size: number;
  enabled: boolean;
  storeId: string | null;
  storeVersion: string | null;
  latestVersion: string | null;
  hasUpdate: boolean;
  /** Set when the catalog replaced this mod with another one: updating migrates to it. */
  replacedBy?: ModReplacement | null;
  /** Not a VIper mod (a LARP mod, an ASI host): the patcher leaves it out of the game. */
  native?: boolean;
  configText: string;
  customUiHtml: string | null;
  /** The version the player rolled back to: no updates until unpinned or Update is picked. */
  pinned?: string | null;
  /** Earlier builds it can roll back to, newest first. */
  rollback?: ModBackup[];
  /** The player gets beta versions of this mod. */
  betaOptIn?: boolean;
  /** The store's beta version, when one newer than the stable release is listed. */
  betaVersion?: string | null;
  /** Kept builds of mods merged into this one, which can be put back. */
  retired?: RetiredBackup[];
}

export interface RuntimeItem {
  id: string;
  name: string;
  kind: "victory" | "custom";
  value: string;
  version?: string | null;
}

export interface VictoryRelease {
  tag: string;
  publishedAt: string;
}

const VICTORY_RELEASE_PREFIX = "victory-release:";

export interface UpdateAvailable {
  version: string;
  notes: string;
}

export type ManagedRuntimeId =
  | "darner"
  | "larp"
  | "larp-amd"
  | "victory-nvidia"
  | "revictory"
  | "victory-xmem"
  | "foxhound";

export interface ManagedRuntimeInfo {
  id: ManagedRuntimeId;
  name: string;
  description: string;
  legacy?: boolean;
  experimental?: boolean;
  installedVersion?: string | null;
  releases: VictoryRelease[];
  supportsShaderTools: boolean;
}

export interface RuntimeRecommendation {
  runtime: ManagedRuntimeId;
  reason: string;
  hint?: string | null;
  confidence: "high" | "fallback";
  detectedGpu?: string | null;
  detectedVendor?: string | null;
  detectedVramGb?: number | null;
  isWineOrProton: boolean;
}

export interface DetectedSaveSource {
  label: string;
  path: string;
  fileCount: number;
  totalBytes: number;
  modifiedEpoch: number;
  isActive: boolean;
}

const MANAGED_RUNTIME_PREFIX = "managed:";

export interface LauncherState {
  version: string;
  steps: StepItem[];
  progress: number;
  status: string;
  choosing: boolean;
  waitingForGame?: boolean;
  failed: boolean;
  updateAvailable: UpdateAvailable | null;
  selectedRuntime: string | null;
  defaultVictoryVersion?: string | null;
  victoryReleases?: VictoryRelease[];
  managedRuntimes?: ManagedRuntimeInfo[];
  runtimeRecommendation?: RuntimeRecommendation | null;
  runtimes: RuntimeItem[];
  betaEnabled: boolean;
  betaVisible: boolean;
  showConsole?: boolean;
  offlineMode?: boolean;
  performanceMode?: boolean;
  /** Marketplace favorites saved by the launcher (store mod ids). */
  favoriteMods?: string[];
  /** Beta versions for every mod without its own choice. */
  betaModsDefault?: boolean;
  preloadJobs?: number;
  ramGb?: number | null;
  vramGb?: number | null;
  perfRecommended?: boolean;
  perfRecommendedJobs?: number;
  hasSettingsBackup?: boolean;
  customEnvVars?: string;
  customLaunchArgs?: string;
  shareSaves?: boolean;
  activeSavesPath?: string | null;
  detectedSaves?: DetectedSaveSource[];
  switchOffer: SwitchOffer | null;
  gameDir: string | null;
  storeMods: StoreModItem[];
  storeLoading: boolean;
  storeError: string | null;
  storeBusyId: string | null;
  installedMods: InstalledModItem[];
  suggestionSubmitting?: boolean;
  suggestionResult?: string | null;
  suggestionError?: string | null;
  devSignedIn?: boolean;
  devLoading?: boolean;
  devBusy?: boolean;
  devError?: string | null;
  devAccount?: DevAccount | null;
  devTokenShown?: string | null;
  toast: string | null;
}

declare global {
  interface Window {
    ipc?: { postMessage: (msg: string) => void };
    __viperUpdate?: (state: LauncherState) => void;
    __viperFilePicked?: (target: string, path: string) => void;
    __VIPER_STATE__?: LauncherState;
  }
}

const DEMO_CUSTOM_UI = `<!doctype html>
<html>
<head>
<style>
  body { margin: 0; font-family: "Segoe UI", system-ui, sans-serif; background: transparent; color: #f4f6fb; font-size: 13px; }
  .grid { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
  .box { background: rgba(255,255,255,0.04); border: 1px solid rgba(255,255,255,0.09); border-radius: 10px; padding: 12px; }
  .label { font-size: 11px; text-transform: uppercase; letter-spacing: 0.06em; color: #8c96b3; margin-bottom: 6px; }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  select, input[type=text] { background: rgba(10,12,19,0.8); border: 1px solid rgba(255,255,255,0.14); color: #fff; border-radius: 7px; padding: 6px 8px; width: 100%; font-size: 12.5px; }
  button { margin-top: 10px; background: linear-gradient(135deg, #ff3e8a, #ff9a44); color: #fff; border: none; border-radius: 8px; padding: 7px 14px; font-weight: 600; cursor: pointer; }
  .hint { color: #9aa4bf; font-size: 12px; margin-top: 8px; }
</style>
</head>
<body>
  <div class="grid">
    <div class="box">
      <div class="label">Menu Hotkey</div>
      <input type="text" id="hk" value="F4" />
    </div>
    <div class="box">
      <div class="label">Default Spawn Vehicle</div>
      <select id="veh">
        <option value="">Nearest vehicle</option>
        <option value="Banshee">Bravado Banshee</option>
        <option value="Infernus">Pegassi Infernus</option>
        <option value="Comet">Pfister Comet</option>
      </select>
    </div>
  </div>
  <div class="hint">Mods can ship a <code>&lt;mod&gt;.ui.html</code> file to render their own custom settings interface here and save directly to <code>mods/&lt;mod&gt;.toml</code>.</div>
  <button onclick="window.parent.postMessage({type:'viper_mod_save', config:'[keys]\\nmenu = \\"' + document.getElementById('hk').value + '\\"\\n[mod]\\nvehicle = \\"' + document.getElementById('veh').value + '\\"\\n'}, '*')">Apply Trainer Settings</button>
</body>
</html>`;

export const DEMO_STATE: LauncherState = {
  version: "0.2.0",
  steps: [
    { name: "Checking for updates", state: "done" },
    { name: "Finding your game", state: "done" },
    { name: "Adding your mods", state: "todo" },
    { name: "Downloading default emulator", state: "todo" },
    { name: "Preparing shaders (first start only)", state: "todo" },
    { name: "Starting the game", state: "todo" },
  ],
  progress: 40,
  status: "Ready: game_scarlett_master.exe\nController connected. Press Play when ready.",
  choosing: true,
  failed: false,
  updateAvailable: {
    version: "0.2.1",
    notes: "Launcher UI refresh, custom VIctory runtimes, and performance fixes.",
  },
  selectedRuntime: null,
  defaultVictoryVersion: "v2026.11.28.03",
  victoryReleases: [
    { tag: "v2026.11.29.04", publishedAt: "2026-11-29" },
    { tag: "v2026.11.28.03", publishedAt: "2026-11-28" },
  ],
  managedRuntimes: [
    {
      id: "darner",
      name: "Darner",
      description: "Best for NVIDIA RTX GPUs (supersedes VIctory-NVIDIA)",
      legacy: false,
      installedVersion: "v2026.12.01.02",
      releases: [{ tag: "v2026.12.01.02", publishedAt: "2026-12-03" }],
      supportsShaderTools: true,
    },
    {
      id: "larp",
      name: "LARP",
      description: "Community enhanced fork with DLSS, FSR, DualSense & F10 menu",
      legacy: false,
      installedVersion: null,
      releases: [{ tag: "v1.2.3", publishedAt: "2026-12-07" }],
      supportsShaderTools: false,
    },
    {
      id: "larp-amd",
      name: "LARP (AMD)",
      description: "AMD Radeon fork with RX 6000/9000 crash fixes, FSR & XeSS FG",
      legacy: false,
      installedVersion: null,
      releases: [{ tag: "v2026.12.06-amd-4.5.1", publishedAt: "2026-12-06" }],
      supportsShaderTools: false,
    },
    {
      id: "revictory",
      name: "ReVIctory (AMD)",
      description: "Best for AMD Radeon GPUs (native Wave64 & FSR)",
      legacy: false,
      installedVersion: null,
      releases: [{ tag: "v0.2.0", publishedAt: "2026-12-03" }],
      supportsShaderTools: true,
    },
    {
      id: "foxhound",
      name: "FoxHound",
      description: "Alternative runtime with automatic profile.toml adaptation",
      legacy: false,
      experimental: false,
      installedVersion: null,
      releases: [{ tag: "v0.8.3", publishedAt: "2026-12-02" }],
      supportsShaderTools: false,
    },
    {
      id: "victory-xmem",
      name: "VIctory-xmem",
      description: "Experimental AMD unified-memory build (best on Linux + RADV)",
      legacy: false,
      experimental: true,
      installedVersion: null,
      releases: [{ tag: "v0.1.0-exp", publishedAt: "2026-12-01" }],
      supportsShaderTools: true,
    },
    {
      id: "victory-nvidia",
      name: "VIctory-NVIDIA (Legacy)",
      description: "Legacy NVIDIA runtime (superseded by Darner)",
      legacy: true,
      installedVersion: "v2026.12.01.01-test",
      releases: [{ tag: "v2026.12.01.01-test", publishedAt: "2026-12-01" }],
      supportsShaderTools: true,
    },
  ],
  runtimeRecommendation: {
    runtime: "darner",
    reason: "NVIDIA GeForce RTX 4070 detected — Darner supersedes VIctory-NVIDIA with RTX & DLSS tuning",
    hint: null,
    confidence: "high",
    detectedGpu: "NVIDIA GeForce RTX 4070",
    detectedVendor: "NVIDIA",
    detectedVramGb: 12,
    isWineOrProton: false,
  },
  runtimes: [],
  betaEnabled: false,
  betaVisible: true,
  showConsole: false,
  offlineMode: false,
  performanceMode: false,
  preloadJobs: 0,
  ramGb: 16,
  vramGb: 8,
  perfRecommended: true,
  perfRecommendedJobs: 2,
  hasSettingsBackup: false,
  customEnvVars: "",
  customLaunchArgs: "",
  shareSaves: true,
  activeSavesPath: "%LOCALAPPDATA%\\victory\\data",
  detectedSaves: [
    {
      label: "VIctory / Shared",
      path: "%LOCALAPPDATA%\\victory\\data",
      fileCount: 4,
      totalBytes: 262144,
      modifiedEpoch: 1796600000,
      isActive: true,
    },
    {
      label: "Darner",
      path: "%LOCALAPPDATA%\\darner\\data",
      fileCount: 2,
      totalBytes: 131072,
      modifiedEpoch: 1796510000,
      isActive: false,
    },
  ],
  switchOffer: null,
  gameDir: null,
  storeLoading: false,
  storeError: null,
  storeBusyId: null,
  toast: null,
  storeMods: [
    {
      id: "default-mod",
      name: "Default Mod",
      version: "0.2.0",
      author: {
        name: "VIper",
        socials: {
          github: "https://gitlab.com/viper-mods-group/viper",
          discord: "https://discord.gg/4hbkVNgXy",
        },
      },
      description: "In-game F4 trainer menu: spawn vehicles, weapons, teleport, weather, time, and World toggles.",
      file: "viper_trainer.dll",
      size: 365568,
      thumbnailUrl: viperLogo,
      source: "https://gitlab.com/viper-mods-group/viper/-/tree/main/mods/examples/trainer",
      license: "GPL-3.0-or-later",
      tags: ["gameplay", "qol", "trainer"],
      installed: "0.2.0",
      compatible: true,
    },
    {
      id: "everyone-is-mandy",
      name: "Everyone Is Mandy",
      version: "0.1.0",
      author: {
        name: "MandyWave",
        socials: { discord: "https://discord.gg/4hbkVNgXy" },
      },
      description: "Turns every pedestrian in the world into Mandy.",
      file: "viper_everyone_is_mandy.dll",
      size: 327680,
      thumbnailUrl: "https://viper-mods.com/thumbnails/everyone-is-mandy.jpg",
      source: "https://gitlab.com/viper-mods-group/viper",
      license: "GPL-3.0-or-later",
      tags: ["appearance", "fun"],
      installed: null,
      compatible: true,
    },
    {
      id: "spotify-fm",
      name: "Spotify FM",
      version: "0.1.0",
      author: {
        name: "deidarazika",
        socials: { discord: "https://discord.gg/4hbkVNgXy" },
      },
      description: "Stream your Spotify playlists directly through the in-game car radio wheel.",
      file: "viper_spotify_radio.dll",
      size: 279040,
      thumbnailUrl: "https://viper-mods.com/thumbnails/spotify-fm.jpeg",
      source: "https://gitlab.com/viper-mods-group/viper/-/tree/main/mods/examples/spotify-radio",
      license: "GPL-3.0-or-later",
      tags: ["audio", "qol"],
      installed: null,
      compatible: true,
    },
    {
      id: "first-person-toggle",
      name: "First Person Toggle",
      version: "0.1.0",
      author: {
        name: "ViceDrift99",
        socials: { discord: "https://discord.gg/4hbkVNgXy" },
      },
      description: "Switch seamlessly between third-person and true first-person camera on foot and in vehicles.",
      file: "viper_first_person_toggle.dll",
      size: 285184,
      thumbnailUrl: "https://viper-mods.com/thumbnails/first-person-toggle.jpeg",
      source: "https://gitlab.com/viper-mods-group/viper/-/tree/main/mods/examples/first-person-toggle",
      license: "GPL-3.0-or-later",
      tags: ["camera", "gameplay"],
      installed: null,
      compatible: true,
    },
    {
      id: "criminal-profile-selector",
      name: "Criminal Profile Selector",
      version: "0.1.0",
      author: {
        name: "NeonHeist",
        socials: { discord: "https://discord.gg/4hbkVNgXy" },
      },
      description: "Choose and customize your criminal reputation profile and behavior presets.",
      file: "viper_criminal_profile_selector.dll",
      size: 287232,
      thumbnailUrl: "https://viper-mods.com/thumbnails/criminal-profile-selector.jpeg",
      source: "https://gitlab.com/viper-mods-group/viper/-/tree/main/mods/examples/criminal-profile-selector",
      license: "GPL-3.0-or-later",
      tags: ["crime", "gameplay"],
      installed: null,
      compatible: true,
    },
    {
      id: "unlimited-weapons",
      name: "Unlimited Weapons",
      version: "0.1.0",
      author: {
        name: "AmmoBandit",
        socials: { discord: "https://discord.gg/4hbkVNgXy" },
      },
      description: "Carry every weapon in the wheel with unlimited ammo and instant loadout switching.",
      file: "viper_unlimited_weapons.dll",
      size: 300544,
      thumbnailUrl: "https://viper-mods.com/thumbnails/unlimited-weapons.jpeg",
      source: "https://gitlab.com/viper-mods-group/viper/-/tree/main/mods/examples/unlimited-weapons",
      license: "GPL-3.0-or-later",
      tags: ["gameplay", "weapons"],
      installed: null,
      compatible: true,
    },
    {
      id: "unlock-map",
      name: "Unlock Map",
      version: "0.1.0",
      author: {
        name: "LeonidaScout",
        socials: { discord: "https://discord.gg/4hbkVNgXy" },
      },
      description: "Reveal and unlock the entire State of Leonida map with all regions and landmarks visible.",
      file: "viper_unlock_map.dll",
      size: 304128,
      thumbnailUrl: "https://viper-mods.com/thumbnails/unlock-map.jpeg",
      source: "https://gitlab.com/viper-mods-group/viper/-/tree/main/mods/examples/unlock-map",
      license: "GPL-3.0-or-later",
      tags: ["qol", "map"],
      installed: null,
      compatible: true,
    },
    {
      id: "model-replacement",
      name: "Model Replacement (GLB / VRM)",
      version: "0.2.3",
      author: { name: "VIper Community" },
      description: "Replace your character or NPCs with other game characters or custom .glb / .vrm 3D models.",
      file: "viper_model_replacement.dll",
      size: 1097728,
      source: "",
      license: "",
      tags: ["appearance"],
      installed: null,
      compatible: true,
    },
    {
      id: "character-swap",
      name: "Character Swap",
      version: "0.2.11",
      author: { name: "PixelViper" },
      description: "Replace any character model everywhere in the game (now part of Model Replacement).",
      file: "viper_character_swap.dll",
      size: 399872,
      source: "https://github.com/viper-community/viper/tree/main/mods/examples/character-swap",
      license: "LGPL-2.1-or-later",
      tags: ["appearance"],
      installed: "0.1.0",
      compatible: true,
      supersededBy: "model-replacement",
    },
  ],
  installedMods: [
    {
      name: "viper_trainer",
      displayName: "Default Mod",
      file: "viper_trainer.dll",
      size: 365568,
      enabled: true,
      storeId: "default-mod",
      storeVersion: "0.2.0",
      latestVersion: "0.2.0",
      hasUpdate: false,
      configText: "[keys]\nmenu = \"F4, M\"\n\n[mod]\nammo = 250\n",
      customUiHtml: DEMO_CUSTOM_UI,
    },
    {
      name: "viper_character_swap",
      displayName: "Character Swap",
      file: "viper_character_swap.dll",
      size: 327680,
      enabled: true,
      storeId: "character-swap",
      storeVersion: "0.1.0",
      latestVersion: "0.2.3",
      hasUpdate: true,
      replacedBy: { id: "model-replacement", name: "Model Replacement (GLB / VRM)", version: "0.2.3" },
      configText: "[keys]\nmenu = \"F5\"\n\n[mod]\nenabled = false\nfrom = \"*-jason\"\nto = \"mandy\"\nmodel_outfit = \"default\"\n",
      customUiHtml: null,
    },
  ],
};

export function send(payload: Record<string, unknown>) {
  window.ipc?.postMessage(JSON.stringify(payload));
}

export type CreatorFilter = "all" | "official" | "community";
export type MarketplaceStatusFilter = "all" | "favorites" | "installed" | "updates" | "not_installed";
export type MarketplaceSort = "default" | "favorites" | "name" | "installed";

const FAVORITE_MODS_STORAGE_KEY = "viper_favorite_mods";

function loadFavoriteMods(): Set<string> {
  try {
    if (typeof window === "undefined" || !window.localStorage) return new Set();
    const raw = window.localStorage.getItem(FAVORITE_MODS_STORAGE_KEY);
    if (!raw) return new Set();
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return new Set();
    return new Set(parsed.filter((v): v is string => typeof v === "string" && v.trim().length > 0));
  } catch {
    return new Set();
  }
}

function saveFavoriteMods(ids: Set<string>) {
  try {
    if (typeof window === "undefined" || !window.localStorage) return;
    window.localStorage.setItem(FAVORITE_MODS_STORAGE_KEY, JSON.stringify(Array.from(ids)));
  } catch {
    // Ignore storage quota / privacy mode errors.
  }
}

function normalizeModTags(tags?: string[]): string[] {
  if (!Array.isArray(tags) || tags.length === 0) return [];
  const seen = new Set<string>();
  const out: string[] = [];
  for (const raw of tags) {
    if (typeof raw !== "string") continue;
    const key = raw.trim().toLowerCase();
    if (!key || seen.has(key)) continue;
    seen.add(key);
    out.push(key);
  }
  return out;
}

const TAG_DISPLAY_OVERRIDES: Record<string, string> = {
  qol: "QoL",
  vr: "VR",
  ui: "UI",
  hud: "HUD",
  fps: "FPS",
  ai: "AI",
  npc: "NPC",
  npcs: "NPCs",
  coop: "Co-op",
  "co-op": "Co-op",
  pvp: "PvP",
  rp: "RP",
  sdk: "SDK",
};

function formatTagLabel(tag: string): string {
  const key = tag.trim().toLowerCase();
  if (TAG_DISPLAY_OVERRIDES[key]) return TAG_DISPLAY_OVERRIDES[key];
  return key
    .split(/[-_\s]+/)
    .filter(Boolean)
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
    .join(" ");
}

/** SemVer precedence of `a` against `b` (-1, 0, 1), or null when either isn't SemVer. */
export function semverCompare(a: string, b: string): number | null {
  const re = /^v?(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?$/;
  const ma = re.exec(a.trim());
  const mb = re.exec(b.trim());
  if (!ma || !mb) return null;
  for (let i = 1; i <= 3; i++) {
    const d = Number(ma[i]) - Number(mb[i]);
    if (d !== 0) return d < 0 ? -1 : 1;
  }
  const pa = ma[4];
  const pb = mb[4];
  if (!pa && !pb) return 0;
  if (!pa) return 1; // a release is newer than its pre-releases
  if (!pb) return -1;
  const xa = pa.split(".");
  const xb = pb.split(".");
  for (let i = 0; i < Math.max(xa.length, xb.length); i++) {
    if (xa[i] === undefined) return -1;
    if (xb[i] === undefined) return 1;
    const na = /^\d+$/.test(xa[i]);
    const nb = /^\d+$/.test(xb[i]);
    if (na && nb) {
      const d = Number(xa[i]) - Number(xb[i]);
      if (d !== 0) return d < 0 ? -1 : 1;
    } else if (na !== nb) {
      return na ? -1 : 1;
    } else if (xa[i] !== xb[i]) {
      return xa[i] < xb[i] ? -1 : 1;
    }
  }
  return 0;
}

/**
 * Whether the catalog's `version` is an update for an installed copy at `installed`: strictly newer
 * when both are SemVer (a copy ahead of the store, like a launcher's bundled build, is never offered
 * a "downgrade update"); any difference for a label that isn't SemVer ("outdated").
 */
export function wantsUpdate(installed: string, version: string): boolean {
  const c = semverCompare(version, installed);
  return c === null ? installed !== version : c > 0;
}

function isModUpdateAvailable(m: Pick<StoreModItem, "installed" | "version" | "compatible">): boolean {
  return Boolean(m.installed && m.compatible && wantsUpdate(m.installed, m.version));
}

/**
 * Old names and ids of catalog mods merged into another one, keyed by the id that absorbed them, so
 * searching for a retired mod's name finds the mod that carries it now.
 */
function retiredNamesBySuccessor(catalog: StoreModItem[]): Map<string, string[]> {
  const out = new Map<string, string[]>();
  for (const m of catalog) {
    const to = m.supersededBy?.trim();
    if (!to || to === m.id) continue;
    const list = out.get(to) ?? [];
    list.push(m.name, m.id);
    out.set(to, list);
  }
  return out;
}

/** Whether any of `fields` contains the lower-cased query `q`. */
function anyFieldMatches(q: string, fields: (string | null | undefined)[]): boolean {
  return fields.some((f) => Boolean(f) && (f as string).toLowerCase().includes(q));
}

/** The searchable text of a store mod: name, id, author, description, tags and retired names. */
function storeModSearchFields(m: StoreModItem, retired: Map<string, string[]>): string[] {
  const tags = normalizeModTags(m.tags);
  return [
    m.name,
    m.id,
    normalizeAuthor(m.author).name,
    m.description,
    ...tags,
    ...tags.map(formatTagLabel),
    ...(retired.get(m.id) ?? []),
  ];
}

export type ModStatusKind = "installed" | "update" | "disabled" | "pinned" | "beta" | "replaced" | "skipped" | "maintenance";

export interface ModStatus {
  kind: ModStatusKind;
  label: string;
  title: string;
}

const MOD_STATUS_ICON: Record<ModStatusKind, string> = {
  installed: "✓",
  update: "↑",
  disabled: "–",
  pinned: "⏷",
  beta: "β",
  replaced: "⇄",
  skipped: "!",
  maintenance: "⚠",
};

/**
 * The status pills of a mod in the mods folder, most important first. `hasUpdate` overrides the
 * installed copy's own flag (the marketplace works it out from the catalog version).
 */
function installedModStatuses(m: InstalledModItem, hasUpdate = m.hasUpdate): ModStatus[] {
  if (m.native) return [{ kind: "skipped", label: "Skipped", title: "Not a VIper mod: left out of the game" }];
  const out: ModStatus[] = [];
  if (m.replacedBy) {
    out.push({ kind: "replaced", label: "Replaced", title: `Replaced by ${m.replacedBy.name}` });
  } else if (hasUpdate) {
    const v = m.latestVersion ? ` v${m.latestVersion}` : "";
    out.push({ kind: "update", label: "Update", title: `Update available${v}` });
  } else if (m.pinned) {
    out.push({ kind: "pinned", label: `Pinned v${m.pinned}`, title: "Rolled back: gets no updates until unpinned" });
  } else if (m.enabled) {
    const v = m.storeVersion ? ` v${m.storeVersion}` : "";
    out.push({ kind: "installed", label: "Installed", title: `Installed and enabled${v}` });
  }
  if (!m.enabled) out.push({ kind: "disabled", label: "Disabled", title: "Installed but turned off: not loaded into the game" });
  if (m.betaOptIn) out.push({ kind: "beta", label: "Beta", title: "Gets beta versions of this mod" });
  return out;
}

export function ModStatusPills({ statuses }: { statuses: ModStatus[] }) {
  return (
    <>
      {statuses.map((s) => (
        <span key={s.kind} className={`mod-status-pill status-${s.kind}`} title={s.title}>
          <span className="mod-status-icon" aria-hidden="true">
            {MOD_STATUS_ICON[s.kind]}
          </span>
          {s.label}
        </span>
      ))}
    </>
  );
}

/** Shown on a DLL in the mods folder that isn't a VIper mod (see viper-patch `native`). */
const NATIVE_NOTE =
  "Not a VIper mod: left out of the game. LARP/LARPcity mods go in the LARP mods folder (Larp\\mods).";

/** The public repo where mods are developed and pull requests go. */
const GITHUB_REPO_URL = "https://github.com/viper-community/viper";
const GITLAB_REPO_RE = /^https?:\/\/(?:www\.)?gitlab\.com\/viper-mods-group\/viper(?=$|[/?#])/i;

/**
 * Where to read a mod's source and send pull requests: its `source` when that is on GitHub, the
 * same path on the GitHub mirror for the old GitLab repo, otherwise the VIper repo itself.
 */
export function modGithubUrl(source: string | null | undefined): string {
  const src = (source || "").trim();
  if (/^https:\/\/(?:www\.)?github\.com\//i.test(src)) return src;
  if (GITLAB_REPO_RE.test(src)) {
    const rest = src
      .replace(GITLAB_REPO_RE, "")
      .replace(/\.git$/i, "")
      .replace(/^\/-\//, "/");
    return GITHUB_REPO_URL + rest;
  }
  return GITHUB_REPO_URL;
}

function GithubIcon({ size = 16 }: { size?: number }) {
  return (
    <svg viewBox="0 0 16 16" width={size} height={size} fill="currentColor" aria-hidden="true">
      <path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.013 8.013 0 0016 8c0-4.42-3.58-8-8-8z" />
    </svg>
  );
}

/** The "Source & PRs on GitHub" button for a mod. */
function GithubContributeButton({
  source,
  variant = "full",
  modName,
}: {
  source: string | null | undefined;
  variant?: "full" | "compact";
  modName?: string;
}) {
  const url = modGithubUrl(source);
  const label = modName ? `Open the source of ${modName} on GitHub` : "Open the source on GitHub";
  return (
    <button
      type="button"
      className={`github-contribute ${variant === "compact" ? "github-contribute-compact" : ""}`}
      title={url}
      aria-label={label}
      onClick={(e) => {
        e.stopPropagation();
        send({ type: "open_url", url });
      }}
    >
      <GithubIcon size={variant === "compact" ? 13 : 18} />
      {variant === "compact" ? (
        <span>Source &amp; PRs</span>
      ) : (
        <span className="github-contribute-text">
          <strong>Source &amp; PRs on GitHub</strong>
          <small>Read the code, report issues and send pull requests</small>
        </span>
      )}
      {variant === "full" && <span className="github-contribute-arrow" aria-hidden="true">↗</span>}
    </button>
  );
}

const OFFICIAL_VIPER_AUTHORS = new Set([
  "viper",
  "viper team",
  "viper community",
  "official viper",
  "viper official",
]);

function normalizeAuthor(author: AuthorInfo | string): { name: string; socials: [string, string][] } {
  if (typeof author === "string") {
    return { name: author, socials: [] };
  }
  const socials = Object.entries(author.socials ?? {}).filter(
    ([, url]) => typeof url === "string" && url.trim().length > 0
  );
  return { name: author.name || "Unknown", socials };
}

export function isOfficialViperMod(mod: Pick<StoreModItem, "author">): boolean {
  const normalized = normalizeAuthor(mod.author).name.trim().toLowerCase().replace(/\s+/g, " ");
  return OFFICIAL_VIPER_AUTHORS.has(normalized);
}

function formatSocialLabel(key: string): string {
  const map: Record<string, string> = {
    github: "GitHub",
    discord: "Discord",
    x: "X",
    twitter: "X",
    youtube: "YouTube",
    twitch: "Twitch",
    website: "Website",
  };
  return map[key.toLowerCase()] ?? key;
}

function formatSize(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${Math.max(1, Math.ceil(bytes / 1024))} KB`;
}

function isComingSoon(m: StoreModItem): boolean {
  return /-soon$/i.test(m.version || "") || (m.license || "").trim().toLowerCase() === "coming soon";
}

function isMaintenanceRequired(m: StoreModItem): boolean {
  return (m.status || "").trim().toLowerCase() === "maintenance_required";
}

interface ParsedEntry {
  section: string;
  key: string;
  value: string;
  kind: "bool" | "string";
}

function parseSimpleToml(text: string): ParsedEntry[] {
  const out: ParsedEntry[] = [];
  let section = "mod";
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    if (line.startsWith("[") && line.endsWith("]")) {
      section = line.slice(1, -1).trim();
      continue;
    }
    const eq = line.indexOf("=");
    if (eq <= 0) continue;
    const key = line.slice(0, eq).trim();
    let val = line.slice(eq + 1).trim();
    if (val === "true" || val === "false") {
      out.push({ section, key, value: val, kind: "bool" });
    } else {
      if ((val.startsWith('"') && val.endsWith('"')) || (val.startsWith("'") && val.endsWith("'"))) {
        val = val.slice(1, -1);
      }
      out.push({ section, key, value: val, kind: "string" });
    }
  }
  return out;
}

function serializeSimpleToml(entries: ParsedEntry[]): string {
  const bySection = new Map<string, ParsedEntry[]>();
  for (const e of entries) {
    const list = bySection.get(e.section) ?? [];
    list.push(e);
    bySection.set(e.section, list);
  }
  const lines: string[] = [];
  for (const [sec, items] of bySection) {
    lines.push(`[${sec}]`);
    for (const it of items) {
      if (it.kind === "bool" || /^-?\d+(\.\d+)?$/.test(it.value)) {
        lines.push(`${it.key} = ${it.value}`);
      } else {
        const escaped = it.value.replace(/\\/g, "\\\\").replace(/"/g, '\\"');
        lines.push(`${it.key} = "${escaped}"`);
      }
    }
    lines.push("");
  }
  return lines.join("\n");
}

/// 1234 -> "1.2k", 15300 -> "15k".
export function formatCount(n: number | undefined): string {
  const v = Number(n) || 0;
  if (v >= 1e6) return (v / 1e6).toFixed(v >= 1e7 ? 0 : 1).replace(/\.0$/, "") + "M";
  if (v >= 1e3) return (v / 1e3).toFixed(v >= 1e4 ? 0 : 1).replace(/\.0$/, "") + "k";
  return String(v);
}

export function modMonogram(name: string): string {
  const words = name.trim().split(/[\s_-]+/).filter(Boolean);
  if (words.length >= 2) return (words[0][0] + words[1][0]).toUpperCase();
  return name.slice(0, 2).toUpperCase() || "VM";
}

function injectViperModApi(html: string, modName: string): string {
  const safeName = JSON.stringify(modName).replace(/</g, "\\u003c");
  const shim = `<script>(function(){
  if (window.viperMod) return;
  let currentConfig = null;
  const listeners = [];
  const waiters = [];
  const rpcWaiters = {};
  let rpcSeq = 1;
  function callRpc(kind, payload) {
    return new Promise(function(resolve, reject) {
      const reqId = "rpc_" + (rpcSeq++) + "_" + Date.now();
      rpcWaiters[reqId] = { resolve: resolve, reject: reject };
      window.parent.postMessage({ type: "viper_mod_rpc", kind: kind, reqId: reqId, payload: payload || {} }, "*");
    });
  }
  function b64ToBytes(b64) {
    const bin = atob(b64 || "");
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out;
  }
  function parseToml(text) {
    const out = {};
    let sec = "mod";
    for (const raw of String(text || "").split(/\\r?\\n/)) {
      const line = raw.trim();
      if (!line || line.startsWith("#")) continue;
      if (line.startsWith("[") && line.endsWith("]")) {
        sec = line.slice(1, -1).trim();
        if (!out[sec]) out[sec] = {};
        continue;
      }
      const eq = line.indexOf("=");
      if (eq <= 0) continue;
      const k = line.slice(0, eq).trim();
      let v = line.slice(eq + 1).trim();
      if (!out[sec]) out[sec] = {};
      if (v === "true" || v === "false") {
        out[sec][k] = v === "true";
      } else if (/^-?\\d+(\\.\\d+)?$/.test(v)) {
        out[sec][k] = Number(v);
      } else {
        if ((v.startsWith('"') && v.endsWith('"')) || (v.startsWith("'") && v.endsWith("'"))) {
          v = v.slice(1, -1).replace(/\\\\"/g, '"').replace(/\\\\\\\\/g, "\\\\");
        }
        out[sec][k] = v;
      }
    }
    return out;
  }
  function serializeToml(obj) {
    const lines = [];
    for (const [sec, entries] of Object.entries(obj || {})) {
      if (!entries || typeof entries !== "object") continue;
      const keys = Object.keys(entries).filter((k) => entries[k] !== undefined && entries[k] !== null);
      if (keys.length === 0) continue;
      lines.push("[" + sec + "]");
      for (const k of keys) {
        const val = entries[k];
        if (typeof val === "boolean" || typeof val === "number") {
          lines.push(k + " = " + String(val));
        } else {
          const esc = String(val).replace(/\\\\/g, "\\\\\\\\").replace(/"/g, '\\\\"');
          lines.push(k + ' = "' + esc + '"');
        }
      }
      lines.push("");
    }
    return lines.join("\\n");
  }
  window.addEventListener("message", function(e) {
    if (e.data && e.data.type === "viper_mod_reply" && e.data.reqId && rpcWaiters[e.data.reqId]) {
      const w = rpcWaiters[e.data.reqId];
      delete rpcWaiters[e.data.reqId];
      if (e.data.ok) w.resolve(e.data.payload);
      else w.reject(new Error(String(e.data.payload || "RPC failed")));
      return;
    }
    if (e.data && e.data.type === "viper_mod_config" && typeof e.data.config === "string") {
      currentConfig = e.data.config;
      const parsed = parseToml(currentConfig);
      while (waiters.length) {
        const resolve = waiters.shift();
        try { resolve(currentConfig); } catch (_) {}
      }
      for (const fn of listeners) {
        try { fn(currentConfig, parsed); } catch (_) {}
      }
    }
  });
  window.viperMod = {
    name: ${safeName},
    getConfig: function() {
      if (currentConfig !== null) return Promise.resolve(currentConfig);
      return new Promise(function(resolve) {
        waiters.push(resolve);
        window.parent.postMessage({ type: "viper_mod_get_config" }, "*");
      });
    },
    getParsed: function() {
      return window.viperMod.getConfig().then(parseToml);
    },
    save: function(tomlString) {
      currentConfig = String(tomlString || "");
      window.parent.postMessage({ type: "viper_mod_save", config: currentConfig }, "*");
    },
    saveParsed: function(obj) {
      window.viperMod.save(serializeToml(obj));
    },
    onConfig: function(fn) {
      if (typeof fn !== "function") return;
      listeners.push(fn);
      if (currentConfig !== null) {
        try { fn(currentConfig, parseToml(currentConfig)); } catch (_) {}
      } else {
        window.parent.postMessage({ type: "viper_mod_get_config" }, "*");
      }
    },
    listFiles: function(subdir) {
      return callRpc("list_files", { subdir: String(subdir || "") });
    },
    readFile: function(relPath) {
      return callRpc("read_file", { path: String(relPath || "") }).then(b64ToBytes);
    },
    importFile: function(subdir) {
      return callRpc("import_file", { subdir: String(subdir || "") });
    }
  };
})();</script>`;
  if (/<head[^>]*>/i.test(html)) {
    return html.replace(/<head[^>]*>/i, (m) => `${m}\n${shim}`);
  }
  return `${shim}\n${html}`;
}

function StepIcon({ state }: { state: StepState }) {
  if (state === "done") {
    return (
      <span className="step-icon done" aria-label="Done">
        <svg viewBox="0 0 16 16" width="12" height="12" fill="none">
          <path d="M3.2 8.4L6.4 11.6L12.8 4.8" stroke="currentColor" strokeWidth="2.1" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      </span>
    );
  }
  if (state === "now") {
    return (
      <span className="step-icon now" aria-label="In progress">
        <span className="pulse-dot" />
      </span>
    );
  }
  if (state === "waiting") {
    return (
      <span className="step-icon waiting" aria-label="Action needed">
        <span className="waiting-dot" />
      </span>
    );
  }
  if (state === "failed") {
    return (
      <span className="step-icon failed" aria-label="Failed">
        <svg viewBox="0 0 16 16" width="11" height="11" fill="none">
          <path d="M4 4L12 12M12 4L4 12" stroke="currentColor" strokeWidth="2.1" strokeLinecap="round" />
        </svg>
      </span>
    );
  }
  if (state === "skipped") {
    return (
      <span className="step-icon skipped" aria-label="Skipped">
        <span className="skip-dash" />
      </span>
    );
  }
  return <span className="step-icon todo" aria-label="Pending" />;
}

function baseFileName(filePath: string): string {
  const parts = filePath.split(/[\\/]/);
  return parts[parts.length - 1] || filePath;
}

interface FilePickerFieldProps {
  label: string;
  target: string;
  accept: string;
  emptyLabel: string;
  hint: string;
  value: string;
  isNative: boolean;
  onChange: (value: string) => void;
}

/// Discord usernames: trimmed, no leading "@", lowercased unless it is a legacy `name#1234`.
export function normalizeDiscordUsername(raw: string): string {
  let v = raw.trim().replace(/^@+/, "");
  if (!v.includes("#")) v = v.toLowerCase();
  return v;
}

/// Why a Discord username is not acceptable, or null when it is. Mirrors the server check.
export function discordUsernameError(raw: string): string | null {
  const v = normalizeDiscordUsername(raw);
  if (!v) return "Discord username is required.";
  if (/^(?!.*\.\.)[a-z0-9_.]{2,32}$/.test(v) || /^[^@#:`]{2,32}#\d{4}$/.test(v)) return null;
  return "Use your Discord username: 2-32 lowercase letters, digits, _ or . (or a legacy name#1234).";
}

export const GITHUB_SOURCE_HINT = "Public GitHub repo with the mod's source; players use it to send PRs";

/// Why a mod's GitHub source link is not acceptable, or null when it is. Mirrors the server check:
/// https only, host exactly github.com, at least an owner and a repo.
export function githubSourceError(raw: string): string | null {
  const s = raw.trim();
  if (!s) return "A GitHub source link is required.";
  let u: URL | null = null;
  try {
    u = new URL(s);
  } catch {
    u = null;
  }
  if (!u || s.length > 300 || /\s/.test(s) || !/^https:\/\/github\.com\//i.test(s) || u.host !== "github.com" || u.username || u.password) {
    return "Use an https://github.com/owner/repo link.";
  }
  const [owner, repo] = u.pathname.split("/").filter(Boolean);
  if (!owner || !repo || !/^[A-Za-z0-9][A-Za-z0-9-]{0,38}$/.test(owner) || !/^[A-Za-z0-9._-]{1,100}$/.test(repo) || repo === "." || repo === "..") {
    return "Include the owner and the repo: https://github.com/owner/repo.";
  }
  return null;
}

/// The GitHub profile URL of a source link's owner (https://github.com/owner), or null when the
/// link has no valid owner yet. Used to fill the Author GitHub field from the source repo.
export function githubOwnerUrl(raw: string): string | null {
  let u: URL;
  try {
    u = new URL(raw.trim());
  } catch {
    return null;
  }
  if (u.protocol !== "https:" || u.host !== "github.com") return null;
  const [owner] = u.pathname.split("/").filter(Boolean);
  return owner && /^[A-Za-z0-9][A-Za-z0-9-]{0,38}$/.test(owner) ? `https://github.com/${owner}` : null;
}

export function FilePickerField({
  label,
  target,
  accept,
  emptyLabel,
  hint,
  value,
  isNative,
  onChange,
}: FilePickerFieldProps) {
  const inputRef = useRef<HTMLInputElement | null>(null);
  const triggerPick = () => {
    if (isNative) {
      send({ type: "pick_file", target });
    } else {
      inputRef.current?.click();
    }
  };

  return (
    <div className="modal-field">
      <label>{label}</label>
      {!isNative && (
        <input
          ref={inputRef}
          type="file"
          accept={accept}
          style={{ display: "none" }}
          onChange={(e) => {
            const file = e.target.files?.[0];
            if (file) onChange(file.name);
            e.target.value = "";
          }}
        />
      )}
      <div
        className={`file-picker ${value ? "has-file" : ""}`}
        role="button"
        tabIndex={0}
        title={value || emptyLabel}
        onClick={triggerPick}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            triggerPick();
          }
        }}
      >
        <span className="file-picker-icon" aria-hidden="true">
          <svg viewBox="0 0 16 16" width="16" height="16" fill="none">
            <path
              d="M8 10.5V3M8 3L5.2 5.8M8 3L10.8 5.8M3 11.5V12.5C3 13 3.4 13.5 4 13.5H12C12.6 13.5 13 13 13 12.5V11.5"
              stroke="currentColor"
              strokeWidth="1.5"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
        </span>
        <div className="file-picker-text">
          <span className="file-picker-name">
            {value ? baseFileName(value) : emptyLabel}
          </span>
          <span className="file-picker-sub">{value ? "Click to replace" : hint}</span>
        </div>
        <div className="file-picker-actions" onClick={(e) => e.stopPropagation()}>
          <button type="button" className="btn-ghost btn-xs" onClick={triggerPick}>
            {value ? "Change" : "Browse"}
          </button>
          {value && (
            <button
              type="button"
              className="file-picker-clear"
              aria-label={`Clear ${label}`}
              onClick={() => onChange("")}
            >
              ×
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

export default function App() {
  const isNative = typeof window !== "undefined" && Boolean(window.ipc);
  const [state, setState] = useState<LauncherState>(() => window.__VIPER_STATE__ ?? DEMO_STATE);
  const [tab, setTab] = useState<TabId>("play");
  const [changelogFocus, setChangelogFocus] = useState<string | null>(null);
  const [drawerOpen, setDrawerOpen] = useState(true);
  const [search, setSearch] = useState("");
  const [installedSearch, setInstalledSearch] = useState("");
  // The search bar gets its backdrop only once it is pinned to the top while scrolling.
  const searchSentinelRef = useRef<HTMLDivElement | null>(null);
  const [searchStuck, setSearchStuck] = useState(false);
  useEffect(() => {
    const sentinel = searchSentinelRef.current;
    if (!sentinel || typeof IntersectionObserver === "undefined") {
      setSearchStuck(false);
      return;
    }
    const root = sentinel.closest(".content");
    const observer = new IntersectionObserver(
      ([entry]) => setSearchStuck(!entry.isIntersecting),
      // The bar sticks at top: -24px, so treat the sentinel as visible 24px above the edge.
      { root, rootMargin: "24px 0px 0px 0px", threshold: 0 },
    );
    observer.observe(sentinel);
    return () => observer.disconnect();
  }, [tab]);
  const [creatorFilter, setCreatorFilter] = useState<CreatorFilter>("all");
  const [statusFilter, setStatusFilter] = useState<MarketplaceStatusFilter>("all");
  const [selectedTag, setSelectedTag] = useState<string | null>(null);
  const [sortBy, setSortBy] = useState<MarketplaceSort>("default");
  const [favoriteMods, setFavoriteMods] = useState<Set<string>>(() => loadFavoriteMods());
  const toggleFavoriteMod = (id: string) => {
    setFavoriteMods((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      saveFavoriteMods(next);
      // The launcher keeps them (its page is about:blank, where localStorage throws).
      send({ type: "set_favorite_mods", ids: Array.from(next) });
      return next;
    });
  };
  const hostFavorites = state.favoriteMods;
  useEffect(() => {
    if (Array.isArray(hostFavorites)) setFavoriteMods(new Set(hostFavorites));
  }, [hostFavorites ? hostFavorites.join("\u0000") : null]);
  const clearMarketplaceFilters = () => {
    setSearch("");
    setCreatorFilter("all");
    setStatusFilter("all");
    setSelectedTag(null);
  };
  const [inspectStoreId, setInspectStoreId] = useState<string | null>(null);
  // The mod details scroll inside the dialog: focus its body on open so the wheel, arrows,
  // Page Up/Down and Space scroll it straight away, and Escape closes it.
  const inspectBodyRef = useRef<HTMLDivElement | null>(null);
  useEffect(() => {
    if (!inspectStoreId) return;
    inspectBodyRef.current?.scrollTo({ top: 0 });
    inspectBodyRef.current?.focus({ preventScroll: true });
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setInspectStoreId(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [inspectStoreId]);
  const [selectedMod, setSelectedMod] = useState<string | null>(null);
  const [rawMode, setRawMode] = useState(false);
  const [draftConfig, setDraftConfig] = useState("");
  const [draftEntries, setDraftEntries] = useState<ParsedEntry[]>([]);
  const [savedNotice, setSavedNotice] = useState<string | null>(null);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const [addModal, setAddModal] = useState<null | "victory" | "custom">(null);
  const [runtimeModalOpen, setRuntimeModalOpen] = useState(false);
  const [rtName, setRtName] = useState("");
  const [rtValue, setRtValue] = useState("");
  useEffect(() => {
    if (!runtimeModalOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setRuntimeModalOpen(false);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [runtimeModalOpen]);
  const [sugName, setSugName] = useState("");
  const [sugVersion, setSugVersion] = useState("0.1.0");
  const [sugDesc, setSugDesc] = useState("");
  const [sugAuthor, setSugAuthor] = useState("");
  // Private: only moderators (and the developer in My Mods) see it. Required on every upload.
  const [sugDiscordUser, setSugDiscordUser] = useState("");
  const [sugGithub, setSugGithub] = useState("");
  const [sugVideo, setSugVideo] = useState("");
  const [sugSource, setSugSource] = useState("");
  const [sugDll, setSugDll] = useState("");
  const [sugUi, setSugUi] = useState("");
  const [sugThumb, setSugThumb] = useState("");
  // My Mods: "Upload New Version" of this live mod (null: a new mod).
  const [sugUpdatesId, setSugUpdatesId] = useState<string | null>(null);
  const [devThumb, setDevThumb] = useState("");
  useEffect(() => {
    if (state.suggestionResult) setSugUpdatesId(null);
  }, [state.suggestionResult]);
  const [updating, setUpdating] = useState(false);
  const [highlightGameDir, setHighlightGameDir] = useState(false);
  const gameDirBtnRef = useRef<HTMLButtonElement | null>(null);
  const highlightTimerRef = useRef<number | null>(null);
  const iframeRef = useRef<HTMLIFrameElement | null>(null);

  const requireGameDir = () => {
    setInspectStoreId(null);
    setDrawerOpen(true);
    setHighlightGameDir(false);
    window.requestAnimationFrame(() => {
      setHighlightGameDir(true);
      gameDirBtnRef.current?.scrollIntoView({ behavior: "smooth", block: "nearest" });
      gameDirBtnRef.current?.focus();
    });
    if (highlightTimerRef.current) {
      window.clearTimeout(highlightTimerRef.current);
    }
    highlightTimerRef.current = window.setTimeout(() => {
      setHighlightGameDir(false);
    }, 1900);
  };

  const copyText = (key: string, text: string) => {
    navigator.clipboard?.writeText(text).catch(() => {});
    setCopiedKey(key);
    setTimeout(() => setCopiedKey((cur) => (cur === key ? null : cur)), 2000);
  };

  const [customEnvDraft, setCustomEnvDraft] = useState(state.customEnvVars ?? "");
  const [customArgsDraft, setCustomArgsDraft] = useState(state.customLaunchArgs ?? "");

  useEffect(() => {
    setCustomEnvDraft(state.customEnvVars ?? "");
  }, [state.customEnvVars]);

  useEffect(() => {
    setCustomArgsDraft(state.customLaunchArgs ?? "");
  }, [state.customLaunchArgs]);

  useEffect(() => {
    window.__viperUpdate = (next: LauncherState) => {
      setState(next);
    };
    window.__viperFilePicked = (target: string, path: string) => {
      if (target === "suggestion_dll") setSugDll(path);
      else if (target === "suggestion_ui") setSugUi(path);
      else if (target === "suggestion_thumb") setSugThumb(path);
      else if (target === "dev_thumb") setDevThumb(path);
      else if (target === "victory_exe") setRtValue(path);
    };
    send({ type: "ready" });
    return () => {
      delete window.__viperUpdate;
      delete window.__viperFilePicked;
    };
  }, []);

  // Currently open mod settings page on the Mod Settings tab (null = show poster grid).
  const activeMod = useMemo(() => {
    if (!selectedMod) return null;
    return state.installedMods.find((m) => m.name === selectedMod) ?? null;
  }, [state.installedMods, selectedMod]);

  useEffect(() => {
    if (activeMod) {
      setDraftConfig(activeMod.configText);
      setDraftEntries(parseSimpleToml(activeMod.configText));
      setRawMode(false);
      setSavedNotice(null);
    }
  }, [activeMod?.name, activeMod?.configText]);

  // Push updated config to an already-loaded custom UI iframe whenever it changes.
  useEffect(() => {
    if (!activeMod?.customUiHtml) return;
    iframeRef.current?.contentWindow?.postMessage(
      { type: "viper_mod_config", name: activeMod.name, config: activeMod.configText },
      "*"
    );
  }, [activeMod?.name, activeMod?.configText, activeMod?.customUiHtml]);

  // Listen for postMessage from sandboxed mod custom UI iframes.
  useEffect(() => {
    const win = window as unknown as {
      __viperModReply?: (reqId: string, ok: boolean, payload: unknown) => void;
    };
    win.__viperModReply = (reqId: string, ok: boolean, payload: unknown) => {
      iframeRef.current?.contentWindow?.postMessage(
        { type: "viper_mod_reply", reqId, ok, payload },
        "*"
      );
    };
    const onMessage = (e: MessageEvent) => {
      if (!activeMod) return;
      const data = e.data;
      if (!data || typeof data !== "object") return;
      if (data.type === "viper_mod_save" && typeof data.config === "string") {
        handleSaveModConfig(activeMod.name, data.config);
      } else if (data.type === "viper_mod_get_config") {
        iframeRef.current?.contentWindow?.postMessage(
          { type: "viper_mod_config", name: activeMod.name, config: activeMod.configText },
          "*"
        );
      } else if (data.type === "viper_mod_rpc" && typeof data.reqId === "string") {
        const p = data.payload || {};
        if (data.kind === "list_files") {
          send({ type: "mod_list_files", req_id: data.reqId, subdir: String(p.subdir || "") });
        } else if (data.kind === "read_file") {
          send({ type: "mod_read_file", req_id: data.reqId, path: String(p.path || "") });
        } else if (data.kind === "import_file") {
          send({ type: "mod_import_file", req_id: data.reqId, subdir: String(p.subdir || "") });
        }
      }
    };
    window.addEventListener("message", onMessage);
    return () => {
      window.removeEventListener("message", onMessage);
      delete win.__viperModReply;
    };
  }, [activeMod]);

  const handleOpenTab = (next: TabId, focusVersion: string | null = null) => {
    setTab(next);
    setChangelogFocus(next === "changelog" ? focusVersion : null);
    if (next === "marketplace" && isNative && state.storeMods.length === 0 && !state.storeLoading) {
      send({ type: "store_refresh" });
    }
    if (next === "mymods" && isNative && state.devSignedIn) {
      send({ type: "dev_refresh" });
    }
    if (next === "installed" || next === "keybinds") {
      if (next === "installed") setSelectedMod(null);
      if (isNative) {
        send({ type: "mods_refresh" });
        if (state.storeMods.length === 0 && !state.storeLoading) {
          send({ type: "store_refresh" });
        }
      }
    }
  };

  const handlePlay = () => {
    if (isNative) {
      send({ type: "play" });
    } else {
      setState((s) => ({
        ...s,
        choosing: false,
        waitingForGame: true,
        progress: 20,
        status: "Game executable not found in this folder. Choose your game .exe file to continue.",
        steps: s.steps.map((st, i) => ({
          ...st,
          state: i === 0 ? "done" : i === 1 ? "waiting" : "todo",
        })),
      }));
    }
  };

  const handleQuickPlay = () => {
    if (isNative) {
      send({ type: "quick_play" });
    } else {
      setState((s) => ({
        ...s,
        choosing: false,
        status: "Quick Play: launching without shader preload...",
        toast: "Quick Play (skipping shader preload)",
      }));
    }
  };

  const handleClearShaders = () => {
    if (isNative) {
      send({ type: "clear_shaders" });
    } else {
      setState((s) => ({
        ...s,
        toast: "Shader cache cleared (saves and settings kept).",
      }));
    }
  };

  const handleBakeShaders = () => {
    if (isNative) {
      send({ type: "bake_shaders" });
    } else {
      setState((s) => ({
        ...s,
        toast: "Shader Baker opened in a console window.",
      }));
    }
  };

  const handlePickGameExe = () => {
    if (isNative) {
      send({ type: "pick_game_exe" });
    } else {
      setState((s) => ({
        ...s,
        gameDir: "C:\\Games\\GTA6",
        waitingForGame: false,
        progress: s.waitingForGame ? 100 : s.progress,
        status: s.waitingForGame ? "Starting the game..." : "Ready: game_scarlett_master.exe",
        steps: s.waitingForGame
          ? s.steps.map((st, i) => ({ ...st, state: i < 5 ? "done" : "now" }))
          : s.steps,
        toast: "Selected game: game_scarlett_master.exe",
      }));
    }
  };

  useEffect(() => {
    if (state.failed || state.choosing) {
      setUpdating(false);
    }
  }, [state.failed, state.choosing]);

  const handleUpdateAndPlay = () => {
    setUpdating(true);
    if (isNative) {
      send({ type: "update_and_play" });
    } else {
      setState((s) => ({
        ...s,
        choosing: false,
        progress: 25,
        status: `Downloading VIper v${s.updateAvailable?.version ?? ""}...`,
        steps: s.steps.map((st, i) => ({ ...st, state: i === 0 ? "now" : "todo" })),
      }));
    }
  };

  const handleUpdateOnly = () => {
    setUpdating(true);
    if (isNative) {
      send({ type: "update_only" });
    } else {
      setState((s) => ({
        ...s,
        choosing: false,
        progress: 25,
        status: `Updating VIper to v${s.updateAvailable?.version ?? "latest"} (without launching game)...`,
        steps: s.steps.map((st, i) => ({ ...st, state: i === 0 ? "now" : "todo" })),
      }));
    }
  };

  const handleNoMods = () => {
    if (isNative) {
      send({ type: "no_mods" });
    } else {
      setState((s) => ({
        ...s,
        choosing: false,
        progress: 100,
        status: "Starting without mods...",
        steps: s.steps.map((st, i) => ({
          ...st,
          state: i === 2 ? "skipped" : i < 4 ? "done" : "now",
        })),
      }));
    }
  };

  const handleToggleBeta = () => {
    const next = !state.betaEnabled;
    setState((s) => ({ ...s, betaEnabled: next }));
    if (isNative) {
      send({ type: "toggle_beta", enabled: next });
    }
  };

  const handleToggleConsole = () => {
    const next = !Boolean(state.showConsole);
    setState((s) => ({ ...s, showConsole: next }));
    if (isNative) {
      send({ type: "toggle_console", enabled: next });
    }
  };

  const handleToggleOffline = () => {
    const next = !Boolean(state.offlineMode);
    setState((s) => ({ ...s, offlineMode: next }));
    if (isNative) {
      send({ type: "toggle_offline", enabled: next });
    }
  };

  const handleTogglePerformance = () => {
    const next = !Boolean(state.performanceMode);
    setState((s) => ({
      ...s,
      performanceMode: next,
      hasSettingsBackup: next ? true : s.hasSettingsBackup,
      toast: next
        ? "Performance Mode ON (Series S 720p · 30 FPS · lighter preload)"
        : "Performance Mode OFF",
    }));
    if (isNative) {
      send({ type: "toggle_performance", enabled: next });
    }
  };

  const handlePreloadJobsChange = (jobs: number) => {
    setState((s) => ({
      ...s,
      preloadJobs: jobs,
      toast: jobs === 0 ? "Shader preload workers: Auto" : `Shader preload workers capped to ${jobs}`,
    }));
    if (isNative) {
      send({ type: "set_preload_jobs", jobs });
    }
  };

  const handleRestoreSettings = () => {
    setState((s) => ({
      ...s,
      performanceMode: false,
      preloadJobs: 0,
      hasSettingsBackup: false,
      toast: "Restored previous VIctory settings & reset Performance Mode.",
    }));
    if (isNative) {
      send({ type: "restore_settings" });
    }
  };

  const customRuntimeDirty =
    customEnvDraft !== (state.customEnvVars ?? "") ||
    customArgsDraft !== (state.customLaunchArgs ?? "");
  const hasCustomRuntimeSettings =
    Boolean((state.customEnvVars ?? "").trim()) ||
    Boolean((state.customLaunchArgs ?? "").trim());

  const handleSaveCustomRuntime = () => {
    setState((s) => ({
      ...s,
      customEnvVars: customEnvDraft,
      customLaunchArgs: customArgsDraft,
      toast:
        !customEnvDraft.trim() && !customArgsDraft.trim()
          ? "Cleared custom runtime settings."
          : "Saved custom runtime settings.",
    }));
    if (isNative) {
      send({
        type: "set_custom_runtime",
        env_vars: customEnvDraft,
        launch_args: customArgsDraft,
      });
    }
  };

  const handleClearCustomRuntime = () => {
    setCustomEnvDraft("");
    setCustomArgsDraft("");
    setState((s) => ({
      ...s,
      customEnvVars: "",
      customLaunchArgs: "",
      toast: "Cleared custom runtime settings.",
    }));
    if (isNative) {
      send({ type: "set_custom_runtime", env_vars: "", launch_args: "" });
    }
  };

  const shareSavesEnabled = state.shareSaves ?? true;
  const detectedSaves = state.detectedSaves ?? [];

  const handleToggleShareSaves = () => {
    const next = !shareSavesEnabled;
    setState((s) => ({
      ...s,
      shareSaves: next,
      toast: next
        ? "Shared saves ON — all runtimes use one save folder."
        : "Shared saves OFF — each runtime uses its own save folder.",
    }));
    if (isNative) {
      send({ type: "set_share_saves", enabled: next });
    }
  };

  const handleOpenSavesFolder = () => {
    if (isNative) {
      send({ type: "open_saves_folder" });
    } else {
      setState((s) => ({
        ...s,
        toast: `Active save folder: ${s.activeSavesPath ?? "Unknown"}`,
      }));
    }
  };

  const handleScanSaves = () => {
    if (isNative) {
      send({ type: "scan_saves" });
    }
    setState((s) => ({ ...s, toast: "Scanned save folders." }));
  };

  const handleImportSaves = (sourcePath: string) => {
    if (isNative) {
      send({ type: "import_saves", source_path: sourcePath });
    } else {
      setState((s) => ({
        ...s,
        toast: `Demo mode: would import saves from ${sourcePath}`,
      }));
    }
  };

  const handleBrowseImportSaves = () => {
    if (isNative) {
      send({ type: "browse_import_saves" });
    } else {
      setState((s) => ({
        ...s,
        toast: "Demo mode: folder picker is available in the native launcher.",
      }));
    }
  };

  const formatSaveSize = (bytes: number) => {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  };

  const formatSaveTime = (epoch: number) => {
    if (!epoch) return "No files";
    try {
      return new Date(epoch * 1000).toLocaleString();
    } catch {
      return "";
    }
  };

  const managedList: ManagedRuntimeInfo[] =
    state.managedRuntimes && state.managedRuntimes.length > 0
      ? state.managedRuntimes
      : [
          {
            id: "darner",
            name: "Darner",
            description: "Best for NVIDIA RTX GPUs (supersedes VIctory-NVIDIA)",
            legacy: false,
            installedVersion: null,
            releases: [],
            supportsShaderTools: true,
          },
          {
            id: "larp",
            name: "LARP",
            description: "Community enhanced fork with DLSS, FSR, DualSense & F10 menu",
            legacy: false,
            installedVersion: null,
            releases: [],
            supportsShaderTools: false,
          },
          {
            id: "larp-amd",
            name: "LARP (AMD)",
            description: "AMD Radeon fork with RX 6000/9000 crash fixes, FSR & XeSS FG",
            legacy: false,
            installedVersion: null,
            releases: [],
            supportsShaderTools: false,
          },
          {
            id: "revictory",
            name: "ReVIctory (AMD)",
            description: "Best for AMD Radeon GPUs (native Wave64 & FSR)",
            legacy: false,
            installedVersion: null,
            releases: [],
            supportsShaderTools: true,
          },
          {
            id: "foxhound",
            name: "FoxHound",
            description: "Alternative runtime with automatic profile.toml adaptation",
            legacy: false,
            installedVersion: null,
            releases: [],
            supportsShaderTools: false,
          },
          {
            id: "victory-nvidia",
            name: "VIctory-NVIDIA (Legacy)",
            description: "Legacy NVIDIA runtime (superseded by Darner)",
            legacy: true,
            installedVersion: state.defaultVictoryVersion ?? null,
            releases: state.victoryReleases ?? [],
            supportsShaderTools: true,
          },
        ];
  const runtimeRec = state.runtimeRecommendation ?? null;
  const recRuntimeId: ManagedRuntimeId = runtimeRec?.runtime ?? "darner";
  const recRuntimeInfo = managedList.find((m) => m.id === recRuntimeId) ?? managedList[0];

  let isAutoRuntime = !state.selectedRuntime || state.selectedRuntime === "auto";
  let activeManagedId: ManagedRuntimeId | null = isAutoRuntime ? recRuntimeId : null;
  let pinnedRuntimeTag: string | null = null;
  let selectedCustomRuntime: RuntimeItem | null = null;

  if (state.selectedRuntime && state.selectedRuntime.startsWith(MANAGED_RUNTIME_PREFIX)) {
    const rest = state.selectedRuntime.slice(MANAGED_RUNTIME_PREFIX.length);
    const colon = rest.indexOf(":");
    const slug = (colon >= 0 ? rest.slice(0, colon) : rest) as ManagedRuntimeId;
    if (managedList.some((m) => m.id === slug)) {
      activeManagedId = slug;
      pinnedRuntimeTag = colon >= 0 ? rest.slice(colon + 1) : null;
    } else {
      isAutoRuntime = true;
      activeManagedId = recRuntimeId;
    }
  } else if (state.selectedRuntime && state.selectedRuntime.startsWith(VICTORY_RELEASE_PREFIX)) {
    activeManagedId = "victory-nvidia";
    pinnedRuntimeTag = state.selectedRuntime.slice(VICTORY_RELEASE_PREFIX.length);
  } else if (state.selectedRuntime) {
    selectedCustomRuntime = state.runtimes.find((rt) => rt.id === state.selectedRuntime) ?? null;
    if (!selectedCustomRuntime) {
      isAutoRuntime = true;
      activeManagedId = recRuntimeId;
    }
  }

  const activeManagedRuntime = activeManagedId
    ? managedList.find((m) => m.id === activeManagedId) ?? null
    : null;
  const activeRuntimeReleases: VictoryRelease[] = [...(activeManagedRuntime?.releases ?? [])];
  if (pinnedRuntimeTag && !activeRuntimeReleases.some((r) => r.tag === pinnedRuntimeTag)) {
    activeRuntimeReleases.unshift({ tag: pinnedRuntimeTag, publishedAt: "" });
  }
  if (
    activeManagedRuntime?.installedVersion &&
    activeManagedRuntime.installedVersion.startsWith("v") &&
    !activeRuntimeReleases.some((r) => r.tag === activeManagedRuntime.installedVersion)
  ) {
    activeRuntimeReleases.push({ tag: activeManagedRuntime.installedVersion, publishedAt: "" });
  }
  const activeLatestTag =
    activeRuntimeReleases[0]?.tag ?? activeManagedRuntime?.installedVersion ?? null;
  const activeRuntimeTitle = isAutoRuntime
    ? `Auto · ${recRuntimeInfo.name}`
    : activeManagedRuntime
      ? activeManagedRuntime.name
      : selectedCustomRuntime
        ? selectedCustomRuntime.name
        : recRuntimeInfo.name;
  const activeRuntimeBadge = pinnedRuntimeTag
    ? pinnedRuntimeTag
    : selectedCustomRuntime
      ? selectedCustomRuntime.kind === "victory"
        ? selectedCustomRuntime.version ?? "custom"
        : "command"
      : activeLatestTag ?? "latest";
  const activeRuntimeTone = isAutoRuntime
    ? "auto"
    : activeManagedId ?? "custom";

  const handleRuntimeChange = (value: string) => {
    if (value === "__add_victory__") {
      setRtName("");
      setRtValue("");
      setAddModal("victory");
      return;
    }
    if (value === "__add_custom__") {
      setRtName("");
      setRtValue("");
      setAddModal("custom");
      return;
    }
    const id = value === "__builtin__" || value === "__auto__" || value === "auto" ? null : value;
    setState((s) => ({ ...s, selectedRuntime: id }));
    if (isNative) {
      send({ type: "select_runtime", id });
    }
  };

  const handleSubmitRuntime = () => {
    if (!addModal) return;
    const name = rtName.trim();
    const value = rtValue.trim();
    if (!name || !value) return;
    const kind = addModal;
    if (isNative) {
      send({ type: "add_runtime", kind, name, value });
    } else {
      const id = `${kind}-${Date.now()}`;
      setState((s) => ({
        ...s,
        runtimes: [...s.runtimes, { id, name, kind, value }],
        selectedRuntime: id,
        toast: `Added ${name}`,
      }));
    }
    setAddModal(null);
  };

  const handleRemoveRuntime = (rt: RuntimeItem) => {
    if (isNative) {
      send({ type: "remove_runtime", id: rt.id });
    } else {
      setState((s) => ({
        ...s,
        runtimes: s.runtimes.filter((r) => r.id !== rt.id),
        selectedRuntime: s.selectedRuntime === rt.id ? null : s.selectedRuntime,
        toast: `Removed ${rt.name}`,
      }));
    }
  };

  const handleStoreInstall = (id: string) => {
    if (!state.gameDir) {
      requireGameDir();
      return;
    }
    if (isNative) {
      send({ type: "store_install", id });
    } else {
      setState((s) => ({
        ...s,
        storeMods: s.storeMods.map((m) => (m.id === id ? { ...m, installed: m.version } : m)),
        toast: `Installed ${id}`,
      }));
    }
  };

  const handleStoreRemove = (id: string) => {
    if (!state.gameDir) {
      requireGameDir();
      return;
    }
    if (isNative) {
      send({ type: "store_remove", id });
    } else {
      setState((s) => ({
        ...s,
        storeMods: s.storeMods.map((m) => (m.id === id ? { ...m, installed: null } : m)),
        toast: `Removed ${id}`,
      }));
    }
  };

  /** Replaces an installed superseded mod with its successor (settings and on/off state carry over). */
  const handleStoreMigrate = (id: string) => {
    if (!state.gameDir) {
      requireGameDir();
      return;
    }
    if (isNative) {
      send({ type: "store_migrate", id });
    } else {
      setState((s) => {
        const old = s.installedMods.find((m) => m.storeId === id);
        const next = old?.replacedBy;
        if (!old || !next) return s;
        const successor = s.storeMods.find((m) => m.id === next.id);
        const already = s.installedMods.some((m) => m.storeId === next.id);
        const migrated: InstalledModItem[] = already
          ? []
          : [
              {
                ...old,
                name: (successor?.file || next.id).replace(/\.dll$/i, ""),
                displayName: next.name,
                file: successor?.file || `${next.id}.dll`,
                storeId: next.id,
                storeVersion: next.version,
                latestVersion: next.version,
                hasUpdate: false,
                replacedBy: null,
                customUiHtml: null,
              },
            ];
        return {
          ...s,
          installedMods: [...s.installedMods.filter((m) => m !== old), ...migrated],
          storeMods: s.storeMods.map((m) =>
            m.id === id ? { ...m, installed: null } : m.id === next.id ? { ...m, installed: m.version } : m
          ),
          toast: `Replaced ${old.displayName} with ${next.name} v${next.version}`,
        };
      });
    }
  };

  const handleOpenModsFolder = () => {
    if (!state.gameDir) {
      requireGameDir();
      return;
    }
    send({ type: "mods_folder" });
  };

  const handleUpgradeAll = () => {
    if (!state.gameDir) {
      requireGameDir();
      return;
    }
    send({ type: "store_upgrade_all" });
  };

  const handleToggleMod = (name: string, enabled: boolean) => {
    if (isNative) {
      send({ type: "mod_toggle", name, enabled });
    } else {
      setState((s) => ({
        ...s,
        installedMods: s.installedMods.map((m) => (m.name === name ? { ...m, enabled } : m)),
      }));
    }
  };

  /** Puts back a kept build of `file` (checked against its SHA-256) and pins it. */
  const handleRollback = (file: string, sha256: string) => {
    if (isNative) send({ type: "mod_rollback", file, sha256 });
    else setState((s) => ({ ...s, toast: "Rollback works in the launcher (preview: nothing is written)" }));
  };

  const handleUnpin = (file: string) => {
    if (isNative) send({ type: "mod_unpin", file });
    else
      setState((s) => ({
        ...s,
        installedMods: s.installedMods.map((m) => (m.file === file ? { ...m, pinned: null } : m)),
      }));
  };

  const handleSetBeta = (id: string, enabled: boolean) => {
    if (isNative) send({ type: "store_set_beta", id, enabled });
    else
      setState((s) => ({
        ...s,
        installedMods: s.installedMods.map((m) => (m.storeId === id ? { ...m, betaOptIn: enabled } : m)),
      }));
  };

  const handleSetBetaDefault = (enabled: boolean) => {
    if (isNative) send({ type: "store_set_beta_default", enabled });
    else setState((s) => ({ ...s, betaModsDefault: enabled }));
  };

  const handleUninstallMod = (name: string) => {
    if (isNative) {
      send({ type: "mod_uninstall", name });
    } else {
      setState((s) => {
        const target = s.installedMods.find((m) => m.name === name);
        return {
          ...s,
          installedMods: s.installedMods.filter((m) => m.name !== name),
          storeMods: s.storeMods.map((sm) =>
            target && sm.file === target.file ? { ...sm, installed: null } : sm
          ),
          toast: `Uninstalled ${target?.displayName ?? name}`,
        };
      });
    }
  };

  const sugUpdatesMod = sugUpdatesId ? state.devAccount?.mods.find((m) => m.id === sugUpdatesId) ?? null : null;
  // New mods need a thumbnail; a new version may keep the live one (if the mod has one).
  const sugThumbRequired = !sugUpdatesMod?.thumbnailUrl;
  const sugDiscordError = discordUsernameError(sugDiscordUser);
  const sugSourceError = githubSourceError(sugSource);
  const sugMissing: string[] = [
    !sugName.trim() && "mod name",
    !sugDesc.trim() && "description",
    !sugAuthor.trim() && "author name",
    sugDiscordError && "Discord username",
    sugSourceError && "GitHub source",
    !sugDll.trim() && "release DLL",
    sugThumbRequired && !sugThumb.trim() && "thumbnail image",
  ].filter((x): x is string => Boolean(x));

  const handleSubmitSuggestion = () => {
    if (sugMissing.length) return;
    if (isNative) {
      send({
        type: "submit_suggestion",
        name: sugName.trim(),
        version: sugVersion.trim() || "0.1.0",
        description: sugDesc.trim(),
        author_name: sugAuthor.trim(),
        discord_username: normalizeDiscordUsername(sugDiscordUser),
        author_github: sugGithub.trim(),
        video_url: sugVideo.trim(),
        source: sugSource.trim(),
        dll_path: sugDll.trim(),
        ui_path: sugUi.trim(),
        thumbnail_path: sugThumb.trim(),
        updates_mod_id: sugUpdatesId || "",
      });
    } else {
      setState((s) => ({
        ...s,
        suggestionResult: `Submitted "${sugName.trim()}" under Suggestion tag (hidden until approved by moderators).`,
        suggestionError: null,
        toast: `Submitted "${sugName.trim()}" as a Suggestion`,
      }));
    }
  };

  const handleSaveModConfig = (name: string, configText: string) => {
    if (isNative) {
      send({ type: "mod_save_config", name, config: configText });
    } else {
      setState((s) => ({
        ...s,
        installedMods: s.installedMods.map((m) => (m.name === name ? { ...m, configText } : m)),
      }));
    }
    setSavedNotice("Saved to mods/" + name + ".toml");
    setTimeout(() => setSavedNotice(null), 2500);
  };

  const updateKeyInToml = (toml: string, action: string, binding: string): string => {
    const lines = toml.split(/\r?\n/);
    let inKeys = false;
    let foundKeysSection = false;
    let replaced = false;
    const out: string[] = [];
    for (const line of lines) {
      const trimmed = line.trim();
      if (trimmed.startsWith("[") && !trimmed.startsWith("[[")) {
        if (inKeys && !replaced) {
          out.push(`${action} = "${binding}"`);
          replaced = true;
        }
        inKeys = trimmed.toLowerCase() === "[keys]";
        if (inKeys) foundKeysSection = true;
        out.push(line);
        continue;
      }
      if (inKeys) {
        const eq = trimmed.indexOf("=");
        if (eq > 0 && trimmed.slice(0, eq).trim().toLowerCase() === action.toLowerCase()) {
          out.push(`${action} = "${binding}"`);
          replaced = true;
          continue;
        }
      }
      out.push(line);
    }
    if (inKeys && !replaced) {
      out.push(`${action} = "${binding}"`);
      replaced = true;
    }
    if (!foundKeysSection) {
      if (out.length > 0 && out[out.length - 1].trim() !== "") out.push("");
      out.push("[keys]", `${action} = "${binding}"`);
    }
    return out.join("\n").trimEnd() + "\n";
  };

  const handleSetKeybind = (name: string, action: string, binding: string) => {
    if (isNative) {
      send({ type: "mod_set_keybind", name, action, binding });
    } else {
      setState((s) => ({
        ...s,
        installedMods: s.installedMods.map((m) =>
          m.name === name ? { ...m, configText: updateKeyInToml(m.configText || "", action, binding) } : m
        ),
        toast: binding === "none" ? `Unbound ${name} (${action})` : `Bound ${name} (${action}) to ${binding}`,
      }));
    }
  };

  const handleResetKeybind = (name: string, action: string) => {
    if (isNative) {
      send({ type: "mod_reset_keybind", name, action });
    } else {
      const fallback = action === "menu" ? (isDefaultTrainer(name) ? "F4, M" : "F5") : "none";
      handleSetKeybind(name, action, fallback);
    }
  };

  const handleAutoAssignKeybinds = () => {
    if (isNative) {
      send({ type: "auto_assign_keybinds" });
    } else {
      setState((s) => {
        const used = new Set<string>(["f1"]);
        for (const m of s.installedMods) {
          if (!m.enabled || m.native) continue;
          const keys = parseKeysSection(m.configText || "");
          for (const v of Object.values(keys)) {
            for (const p of v.split(",")) used.add(p.trim().toLowerCase());
          }
          if (isDefaultTrainer(m.name) && keys.menu === undefined) {
            used.add("f4");
            used.add("m");
          }
        }
        const candidates = ["F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12"];
        const updated = s.installedMods.map((m) => {
          if (!m.enabled || m.native || isDefaultTrainer(m.name)) return m;
          const keys = parseKeysSection(m.configText || "");
          if (keys.menu !== undefined) return m;
          const free = candidates.find((k) => !used.has(k.toLowerCase()));
          if (!free) return m;
          used.add(free.toLowerCase());
          return { ...m, configText: updateKeyInToml(m.configText || "", "menu", free) };
        });
        return { ...s, installedMods: updated, toast: "Auto-assigned free F5–F12 keys." };
      });
    }
  };

  // Mods replaced by another catalog entry are not offered any more (installed ones migrate).
  const visibleStoreMods = useMemo(
    () =>
      state.storeMods.filter(
        (m) => !(m.supersededBy && state.storeMods.some((x) => x.id === m.supersededBy && x.id !== m.id))
      ),
    [state.storeMods]
  );

  const retiredNames = useMemo(() => retiredNamesBySuccessor(state.storeMods), [state.storeMods]);

  const searchMatchedStore = useMemo(() => {
    const q = search.trim().toLowerCase();
    // Base order: most downloaded first (the server sends them in that order too).
    const sorted = visibleStoreMods
      .map((m, i) => ({ m, i }))
      .sort((a, b) => (b.m.downloads || 0) - (a.m.downloads || 0) || a.i - b.i)
      .map(({ m }) => m);
    if (!q) return sorted;
    return sorted.filter((m) => anyFieldMatches(q, storeModSearchFields(m, retiredNames)));
  }, [visibleStoreMods, search, retiredNames]);

  // The mods folder with each mod's catalog entry, filtered by the Mod Settings search box.
  const installedRows = useMemo(
    () =>
      state.installedMods.map((m) => ({
        m,
        store: state.storeMods.find((s) => (m.storeId && s.id === m.storeId) || s.file === m.file),
      })),
    [state.installedMods, state.storeMods]
  );
  const filteredInstalled = useMemo(() => {
    const q = installedSearch.trim().toLowerCase();
    if (!q) return installedRows;
    return installedRows.filter(({ m, store }) =>
      anyFieldMatches(q, [
        m.displayName,
        m.name,
        m.file,
        m.storeId,
        ...(m.retired ?? []).map((r) => r.name),
        ...(store ? storeModSearchFields(store, retiredNames) : []),
      ])
    );
  }, [installedRows, installedSearch, retiredNames]);

  const creatorCounts = useMemo(() => {
    let official = 0;
    let community = 0;
    for (const m of searchMatchedStore) {
      if (isOfficialViperMod(m)) official++;
      else community++;
    }
    return { all: searchMatchedStore.length, official, community };
  }, [searchMatchedStore]);

  const creatorMatchedStore = useMemo(() => {
    if (creatorFilter === "all") return searchMatchedStore;
    if (creatorFilter === "official") return searchMatchedStore.filter(isOfficialViperMod);
    return searchMatchedStore.filter((m) => !isOfficialViperMod(m));
  }, [searchMatchedStore, creatorFilter]);

  const statusCounts = useMemo(() => {
    let favorites = 0;
    let installed = 0;
    let updates = 0;
    let not_installed = 0;
    for (const m of creatorMatchedStore) {
      if (favoriteMods.has(m.id)) favorites++;
      if (m.installed) {
        installed++;
        if (isModUpdateAvailable(m)) updates++;
      } else {
        not_installed++;
      }
    }
    return {
      all: creatorMatchedStore.length,
      favorites,
      installed,
      updates,
      not_installed,
    };
  }, [creatorMatchedStore, favoriteMods]);

  const statusMatchedStore = useMemo(() => {
    if (statusFilter === "all") return creatorMatchedStore;
    if (statusFilter === "favorites") return creatorMatchedStore.filter((m) => favoriteMods.has(m.id));
    if (statusFilter === "installed") return creatorMatchedStore.filter((m) => Boolean(m.installed));
    if (statusFilter === "updates") return creatorMatchedStore.filter(isModUpdateAvailable);
    return creatorMatchedStore.filter((m) => !m.installed);
  }, [creatorMatchedStore, statusFilter, favoriteMods]);

  const availableTags = useMemo(() => {
    const catalogFreq = new Map<string, number>();
    for (const m of visibleStoreMods) {
      for (const t of normalizeModTags(m.tags)) {
        catalogFreq.set(t, (catalogFreq.get(t) || 0) + 1);
      }
    }
    const filteredFreq = new Map<string, number>();
    for (const m of statusMatchedStore) {
      for (const t of normalizeModTags(m.tags)) {
        filteredFreq.set(t, (filteredFreq.get(t) || 0) + 1);
      }
    }
    return Array.from(catalogFreq.entries())
      .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
      .map(([tag, total]) => ({
        tag,
        label: formatTagLabel(tag),
        count: filteredFreq.get(tag) || 0,
        total,
      }));
  }, [visibleStoreMods, statusMatchedStore]);

  const filteredStore = useMemo(() => {
    const tagMatched = selectedTag
      ? statusMatchedStore.filter((m) => normalizeModTags(m.tags).includes(selectedTag))
      : statusMatchedStore;

    if (sortBy === "default") return tagMatched;

    return tagMatched
      .map((m, i) => ({ m, i }))
      .sort((a, b) => {
        if (sortBy === "favorites") {
          const fa = favoriteMods.has(a.m.id) ? 0 : 1;
          const fb = favoriteMods.has(b.m.id) ? 0 : 1;
          if (fa !== fb) return fa - fb;
          return (b.m.downloads || 0) - (a.m.downloads || 0) || a.i - b.i;
        }
        if (sortBy === "name") {
          return a.m.name.localeCompare(b.m.name, undefined, { sensitivity: "base" }) || a.i - b.i;
        }
        // "installed": updates first, then installed, then not installed
        const rank = (m: StoreModItem) => (isModUpdateAvailable(m) ? 0 : m.installed ? 1 : 2);
        const ra = rank(a.m);
        const rb = rank(b.m);
        if (ra !== rb) return ra - rb;
        return (b.m.downloads || 0) - (a.m.downloads || 0) || a.i - b.i;
      })
      .map(({ m }) => m);
  }, [statusMatchedStore, selectedTag, sortBy, favoriteMods]);

  const hasActiveMarketplaceFilters = Boolean(
    search.trim() || creatorFilter !== "all" || statusFilter !== "all" || selectedTag !== null
  );

  const statusLines = state.status
    .split("\n")
    .map((l) => l.trim())
    .filter(Boolean);

  const hasUpgrades =
    visibleStoreMods.some((m) => isModUpdateAvailable(m)) ||
    state.installedMods.some((m) => Boolean(m.replacedBy));

  return (
    <div className="app">
      <div className="bg-glow bg-glow-1" />
      <div className="bg-glow bg-glow-2" />

      {/* Left Navigation Drawer */}
      <aside className={`drawer ${drawerOpen ? "open" : "collapsed"}`}>
        <div className="drawer-top">
          <div className="brand">
            <img className="logo-mark" src={viperLogo} alt="VIper" />
            {drawerOpen && (
              <div className="brand-text">
                <div className="title-row">
                  <h1>VIper</h1>
                  <button
                    type="button"
                    className="version-pill version-pill-btn"
                    title="View Changelog"
                    onClick={() => handleOpenTab("changelog")}
                  >
                    v{state.version}
                  </button>
                </div>
                <span className="subtitle">Mod Loader</span>
              </div>
            )}
          </div>
          <button
            type="button"
            className="drawer-toggle"
            title={drawerOpen ? "Collapse drawer" : "Expand drawer"}
            onClick={() => setDrawerOpen((o) => !o)}
          >
            <svg viewBox="0 0 16 16" width="15" height="15" fill="none">
              <path
                d={drawerOpen ? "M10 3.5L5.5 8L10 12.5" : "M6 3.5L10.5 8L6 12.5"}
                stroke="currentColor"
                strokeWidth="1.6"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
          </button>
        </div>

        {drawerOpen ? (
          <div className="mods-banner-link">
            <span className="mods-banner-eyebrow">JOIN COMMUNITY</span>
            <button
              type="button"
              className="mods-banner-row"
              onClick={() => send({ type: "open_url", url: SITE_URL })}
              title="Open https://viper-mods.com"
            >
              <span className="mods-banner-url">
                <span>viper-mods.com</span>
                <svg viewBox="0 0 16 16" width="14" height="14" fill="none" aria-hidden="true">
                  <path
                    d="M5.5 3.5H12.5V10.5M12.5 3.5L3.5 12.5"
                    stroke="currentColor"
                    strokeWidth="2"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                  />
                </svg>
              </span>
            </button>
            <button
              type="button"
              className="mods-banner-row"
              onClick={() => send({ type: "open_url", url: MODS_SITE_URL })}
              title="Open https://bit.ly/viper-mods"
            >
              <span className="mods-banner-url mods-banner-url-alt">
                <span>bit.ly/viper-mods</span>
                <svg viewBox="0 0 16 16" width="13" height="13" fill="none" aria-hidden="true">
                  <path
                    d="M5.5 3.5H12.5V10.5M12.5 3.5L3.5 12.5"
                    stroke="currentColor"
                    strokeWidth="2"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                  />
                </svg>
              </span>
            </button>
          </div>
        ) : (
          <button
            type="button"
            className="mods-banner-link compact"
            onClick={() => send({ type: "open_url", url: SITE_URL })}
            title="Open https://viper-mods.com"
          >
            <svg viewBox="0 0 16 16" width="18" height="18" fill="none" aria-hidden="true">
              <path
                d="M5.5 3.5H12.5V10.5M12.5 3.5L3.5 12.5"
                stroke="currentColor"
                strokeWidth="2"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
          </button>
        )}

        {((state.choosing && state.updateAvailable) || updating) && (
          <button
            type="button"
            className={`drawer-update-btn ${drawerOpen ? "" : "compact"} ${updating ? "updating" : ""}`}
            disabled={updating}
            onClick={handleUpdateOnly}
            title={
              updating
                ? "Updating VIper..."
                : `Update VIper to v${state.updateAvailable?.version ?? ""}`
            }
          >
            {updating ? (
              <span className="btn-spinner" aria-hidden="true" />
            ) : (
              <svg viewBox="0 0 16 16" width="14" height="14" fill="none" aria-hidden="true">
                <path
                  d="M8 2.5V10.5M8 10.5L4.8 7.3M8 10.5L11.2 7.3M3 13H13"
                  stroke="currentColor"
                  strokeWidth="1.8"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                />
              </svg>
            )}
            {drawerOpen && (
              <span>
                {updating
                  ? "Updating..."
                  : `Update to v${state.updateAvailable?.version ?? ""}`}
              </span>
            )}
          </button>
        )}

        {!state.gameDir && (
          <button
            ref={gameDirBtnRef}
            type="button"
            className={`drawer-gamedir-note ${drawerOpen ? "" : "compact"} ${highlightGameDir ? "highlight" : ""}`}
            onClick={handlePickGameExe}
            title="Select your game .exe file"
          >
            <svg viewBox="0 0 16 16" width="15" height="15" fill="none" aria-hidden="true">
              <path
                d="M2.5 4.5C2.5 3.7 3.2 3 4 3H6.5L8 4.6H12C12.8 4.6 13.5 5.3 13.5 6.1V11.5C13.5 12.3 12.8 13 12 13H4C3.2 13 2.5 12.3 2.5 11.5V4.5Z"
                stroke="currentColor"
                strokeWidth="1.5"
                strokeLinejoin="round"
              />
            </svg>
            {drawerOpen && (
              <span className="drawer-gamedir-text">
                <strong>Select game exe</strong>
                <span>Pick your game .exe file</span>
              </span>
            )}
          </button>
        )}

        <nav className="drawer-nav">
          <button
            type="button"
            className={`nav-item ${tab === "play" ? "active" : ""}`}
            onClick={() => handleOpenTab("play")}
          >
            <svg viewBox="0 0 16 16" width="16" height="16" fill="currentColor">
              <path d="M4.2 2.8L13 8L4.2 13.2V2.8Z" />
            </svg>
            {drawerOpen && <span>Launcher</span>}
          </button>

          <button
            type="button"
            className={`nav-item ${tab === "marketplace" ? "active" : ""}`}
            onClick={() => handleOpenTab("marketplace")}
          >
            <svg viewBox="0 0 16 16" width="16" height="16" fill="none">
              <path
                d="M2.5 5.5L3.8 2.5H12.2L13.5 5.5M2.5 5.5H13.5M2.5 5.5V12.5C2.5 13.1 2.9 13.5 3.5 13.5H12.5C13.1 13.5 13.5 13.1 13.5 12.5V5.5M6 8.5H10"
                stroke="currentColor"
                strokeWidth="1.4"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
            {drawerOpen && (
              <>
                <span className="nav-label">Mod Marketplace</span>
                {visibleStoreMods.length > 0 && (
                  <span className="nav-badge">{visibleStoreMods.length}</span>
                )}
              </>
            )}
          </button>

          <button
            type="button"
            className={`nav-item ${tab === "installed" ? "active" : ""}`}
            onClick={() => handleOpenTab("installed")}
          >
            <svg viewBox="0 0 16 16" width="16" height="16" fill="none">
              <circle
                cx="8"
                cy="8"
                r="2.2"
                stroke="currentColor"
                strokeWidth="1.4"
              />
              <path
                d="M6.7 2.2L6.3 3.6C5.9 3.7 5.5 3.9 5.1 4.2L3.8 3.6L2.6 5.6L3.7 6.6C3.6 7.1 3.6 7.5 3.6 8C3.6 8.5 3.6 8.9 3.7 9.4L2.6 10.4L3.8 12.4L5.1 11.8C5.5 12.1 5.9 12.3 6.3 12.4L6.7 13.8H9.3L9.7 12.4C10.1 12.3 10.5 12.1 10.9 11.8L12.2 12.4L13.4 10.4L12.3 9.4C12.4 8.9 12.4 8.5 12.4 8C12.4 7.5 12.4 7.1 12.3 6.6L13.4 5.6L12.2 3.6L10.9 4.2C10.5 3.9 10.1 3.7 9.7 3.6L9.3 2.2H6.7Z"
                stroke="currentColor"
                strokeWidth="1.35"
                strokeLinejoin="round"
              />
            </svg>
            {drawerOpen && (
              <>
                <span className="nav-label">Mod Settings</span>
                <span className="nav-badge">{state.installedMods.filter((m) => !m.native).length}</span>
              </>
            )}
          </button>

          <button
            type="button"
            className={`nav-item ${tab === "keybinds" ? "active" : ""}`}
            onClick={() => handleOpenTab("keybinds")}
          >
            <svg viewBox="0 0 16 16" width="16" height="16" fill="none">
              <rect
                x="1.5"
                y="3.5"
                width="13"
                height="9"
                rx="2"
                stroke="currentColor"
                strokeWidth="1.4"
              />
              <path
                d="M4 6.5H5.2M7.4 6.5H8.6M10.8 6.5H12M4 9.5H5.2M6.8 9.5H9.2M10.8 9.5H12"
                stroke="currentColor"
                strokeWidth="1.4"
                strokeLinecap="round"
              />
            </svg>
            {drawerOpen && <span className="nav-label">Key Bindings</span>}
          </button>

          <button
            type="button"
            className={`nav-item ${tab === "changelog" ? "active" : ""}`}
            onClick={() => handleOpenTab("changelog")}
          >
            <svg viewBox="0 0 16 16" width="16" height="16" fill="none">
              <rect
                x="2.5"
                y="2"
                width="11"
                height="12"
                rx="1.8"
                stroke="currentColor"
                strokeWidth="1.4"
              />
              <path
                d="M5.2 5.5H10.8M5.2 8.2H10.8M5.2 10.9H8.6"
                stroke="currentColor"
                strokeWidth="1.4"
                strokeLinecap="round"
              />
            </svg>
            {drawerOpen && <span className="nav-label">Changelog</span>}
          </button>

          {drawerOpen && <div className="nav-section-label">Creators</div>}

          <button
            type="button"
            className={`nav-item ${tab === "mymods" ? "active" : ""}`}
            onClick={() => handleOpenTab("mymods")}
          >
            <svg viewBox="0 0 16 16" width="16" height="16" fill="none">
              <path
                d="M2.5 4.5C2.5 3.7 3.2 3 4 3H6.5L8 4.5H12C12.8 4.5 13.5 5.2 13.5 6V11.5C13.5 12.3 12.8 13 12 13H4C3.2 13 2.5 12.3 2.5 11.5V4.5Z"
                stroke="currentColor"
                strokeWidth="1.4"
                strokeLinejoin="round"
              />
              <path d="M8 7V10.5M6.5 9L8 10.5L9.5 9" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" />
            </svg>
            {drawerOpen && <span className="nav-label">My Mods</span>}
          </button>

          <button
            type="button"
            className={`nav-item ${tab === "create" ? "active" : ""}`}
            onClick={() => handleOpenTab("create")}
          >
            <svg viewBox="0 0 16 16" width="16" height="16" fill="none">
              <path
                d="M5.5 4.5L2 8L5.5 11.5M10.5 4.5L14 8L10.5 11.5M9 3L7 13"
                stroke="currentColor"
                strokeWidth="1.4"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
            {drawerOpen && <span className="nav-label">Create Mod</span>}
          </button>

          <button
            type="button"
            className={`nav-item ${tab === "upload" ? "active" : ""}`}
            onClick={() => handleOpenTab("upload")}
          >
            <svg viewBox="0 0 16 16" width="16" height="16" fill="none">
              <path
                d="M8 11V3M8 3L4.8 6.2M8 3L11.2 6.2M2.5 11.5V12.5C2.5 13.1 2.9 13.5 3.5 13.5H12.5C13.1 13.5 13.5 13.1 13.5 12.5V11.5"
                stroke="currentColor"
                strokeWidth="1.4"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
            {drawerOpen && <span className="nav-label">Upload Mod</span>}
          </button>
        </nav>

        {drawerOpen && (
          <div className="drawer-footer">
            <div className="victory-selector">
              <div className="victory-header">
                <span className="victory-label">Runtime</span>
                <span className="victory-version">{activeRuntimeBadge}</span>
              </div>
              <button
                type="button"
                className={`runtime-trigger tone-${activeRuntimeTone}`}
                onClick={() => setRuntimeModalOpen(true)}
                title={runtimeRec?.reason ?? "Choose emulator runtime"}
              >
                <span className={`runtime-trigger-dot tone-${activeRuntimeTone}`} aria-hidden="true" />
                <span className="runtime-trigger-body">
                  <span className="runtime-trigger-name">{activeRuntimeTitle}</span>
                  <span className="runtime-trigger-sub">
                    {runtimeRec?.detectedGpu
                      ? `${runtimeRec.detectedGpu}${runtimeRec.detectedVramGb ? ` · ${runtimeRec.detectedVramGb} GB` : ""}`
                      : "Click to choose runtime"}
                  </span>
                </span>
                <svg
                  className="runtime-trigger-chevron"
                  viewBox="0 0 16 16"
                  width="14"
                  height="14"
                  fill="none"
                  aria-hidden="true"
                >
                  <path
                    d="M6 3.5L10.5 8L6 12.5"
                    stroke="currentColor"
                    strokeWidth="1.7"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                  />
                </svg>
              </button>
              {runtimeRec?.hint && (
                <div className="runtime-detect-hint">{runtimeRec.hint}</div>
              )}
            </div>

            {state.betaVisible && (
              <label className="beta-toggle">
                <input
                  type="checkbox"
                  checked={state.betaEnabled}
                  onChange={handleToggleBeta}
                />
                <span className="toggle-track">
                  <span className="toggle-thumb" />
                </span>
                <span className="toggle-text" title="Receive pre-release builds and automatically share anonymized session/crash logs (24h retention, 256 KB max) to help fix bugs faster">Become Beta Tester</span>
              </label>
            )}

            <label
              className="beta-toggle"
              title="Open a console window when launching VIctory and pause on exit or crash"
            >
              <input
                type="checkbox"
                checked={Boolean(state.showConsole)}
                onChange={handleToggleConsole}
              />
              <span className="toggle-track">
                <span className="toggle-thumb" />
              </span>
              <span className="toggle-text">Show Console</span>
            </label>

            <label
              className="beta-toggle"
              title="Skip automatic VIper update checks on startup so you can launch immediately offline or while testing new mod DLLs"
            >
              <input
                type="checkbox"
                checked={Boolean(state.offlineMode)}
                onChange={handleToggleOffline}
              />
              <span className="toggle-track">
                <span className="toggle-thumb" />
              </span>
              <span className="toggle-text">Offline Mode</span>
            </label>

            {state.switchOffer && (state.choosing || state.failed) && (
              <button
                type="button"
                className="switch-link"
                onClick={() => send({ type: "switch" })}
              >
                {state.switchOffer.prefix}{" "}
                <span className="switch-accent">{state.switchOffer.link}</span>
              </button>
            )}

            <div className="drawer-credits" title="The runtime Play starts">
              Runtime: <span className="credit-runtime">{activeRuntimeTitle}</span>
            </div>
          </div>
        )}
      </aside>

      {/* Main Content Area */}
      <main className="content">
        {runtimeModalOpen && (
          <div className="modal-backdrop" onClick={() => setRuntimeModalOpen(false)}>
            <div className="runtime-modal" onClick={(e) => e.stopPropagation()}>
              <div className="runtime-modal-head">
                <div>
                  <h3>Choose Runtime</h3>
                  <p className="runtime-modal-sub">
                    Select how VIper launches GTA VI, or let Auto match your GPU.
                  </p>
                </div>
                <div className="runtime-modal-head-right">
                  {runtimeRec?.detectedGpu && (
                    <span className="runtime-gpu-pill" title={runtimeRec.reason}>
                      <span className="runtime-gpu-dot" />
                      {runtimeRec.detectedGpu}
                      {runtimeRec.detectedVramGb ? ` · ${runtimeRec.detectedVramGb} GB` : ""}
                      {runtimeRec.isWineOrProton ? " · Proton" : ""}
                    </span>
                  )}
                  <button
                    type="button"
                    className="runtime-modal-close"
                    aria-label="Close runtime picker"
                    onClick={() => setRuntimeModalOpen(false)}
                  >
                    ×
                  </button>
                </div>
              </div>

              {/* Auto-Detect Hero Card */}
              <button
                type="button"
                className={`runtime-auto-card ${isAutoRuntime ? "selected" : ""}`}
                onClick={() => handleRuntimeChange("__auto__")}
              >
                <div className="runtime-card-icon tone-auto" aria-hidden="true">
                  <svg viewBox="0 0 20 20" width="18" height="18" fill="none">
                    <path
                      d="M10 2.5L11.9 7.4L17 9.2L11.9 11L10 16L8.1 11L3 9.2L8.1 7.4L10 2.5Z"
                      stroke="currentColor"
                      strokeWidth="1.6"
                      strokeLinejoin="round"
                    />
                  </svg>
                </div>
                <div className="runtime-auto-copy">
                  <div className="runtime-card-title-row">
                    <span className="runtime-card-title">Auto-Detect</span>
                    <span className="runtime-pill pill-auto">Recommended</span>
                    <span className="runtime-pill pill-muted">→ {recRuntimeInfo.name}</span>
                  </div>
                  <div className="runtime-card-desc">
                    {runtimeRec?.reason ?? "Automatically chooses the best runtime for your graphics card."}
                  </div>
                </div>
                <span className="runtime-check" aria-hidden="true">
                  {isAutoRuntime ? "✓" : ""}
                </span>
              </button>

              {/* Managed Runtimes Grid */}
              <div className="runtime-section-label">Managed Runtimes</div>
              <div className="runtime-grid">
                {managedList.map((rt) => {
                  const selected = !isAutoRuntime && activeManagedId === rt.id;
                  const isRec = rt.id === recRuntimeId;
                  const latest = rt.releases[0]?.tag ?? rt.installedVersion ?? null;
                  return (
                    <button
                      key={rt.id}
                      type="button"
                      className={`runtime-card tone-${rt.id} ${selected ? "selected" : ""}`}
                      onClick={() => handleRuntimeChange(`${MANAGED_RUNTIME_PREFIX}${rt.id}`)}
                    >
                      <div className="runtime-card-top">
                        <div className={`runtime-card-icon tone-${rt.id}`} aria-hidden="true">
                          {rt.id === "darner" || rt.id === "victory-nvidia" ? (
                            <svg viewBox="0 0 20 20" width="18" height="18" fill="none">
                              <path
                                d="M4 13.5L10 4L16 13.5H4Z"
                                stroke="currentColor"
                                strokeWidth="1.6"
                                strokeLinejoin="round"
                              />
                              <circle cx="10" cy="11" r="1.4" fill="currentColor" />
                            </svg>
                          ) : rt.id === "revictory" || rt.id === "larp-amd" ? (
                            <svg viewBox="0 0 20 20" width="18" height="18" fill="none">
                              <rect
                                x="3.5"
                                y="3.5"
                                width="13"
                                height="13"
                                rx="3"
                                stroke="currentColor"
                                strokeWidth="1.6"
                              />
                              <path
                                d="M7 13L13 7M8 7H13V12"
                                stroke="currentColor"
                                strokeWidth="1.6"
                                strokeLinecap="round"
                                strokeLinejoin="round"
                              />
                            </svg>
                          ) : rt.id === "larp" ? (
                            <svg viewBox="0 0 20 20" width="18" height="18" fill="none">
                              <path
                                d="M10 3.5L16 7V13L10 16.5L4 13V7L10 3.5Z"
                                stroke="currentColor"
                                strokeWidth="1.6"
                                strokeLinejoin="round"
                              />
                              <circle cx="10" cy="10" r="2" fill="currentColor" />
                            </svg>
                          ) : (
                            <svg viewBox="0 0 20 20" width="18" height="18" fill="none">
                              <path
                                d="M4 6.5L7.5 3.5L10 6L12.5 3.5L16 6.5V12.5L10 16.5L4 12.5V6.5Z"
                                stroke="currentColor"
                                strokeWidth="1.6"
                                strokeLinejoin="round"
                              />
                            </svg>
                          )}
                        </div>
                        <div className="runtime-card-head-copy">
                          <div className="runtime-card-title-row">
                            <span className="runtime-card-title">{rt.name}</span>
                            {(rt.id === "darner" ||
                              rt.id === "larp" ||
                              rt.id === "victory-nvidia" ||
                              rt.id === "foxhound") && (
                              <span className="runtime-pill pill-nvidia">NVIDIA</span>
                            )}
                            {(rt.id === "larp" ||
                              rt.id === "larp-amd" ||
                              rt.id === "revictory" ||
                              rt.id === "victory-xmem" ||
                              rt.id === "foxhound") && (
                              <span className="runtime-pill pill-amd">AMD</span>
                            )}
                            {isRec && <span className="runtime-pill pill-rec">Best for GPU</span>}
                            {rt.experimental && (
                              <span className="runtime-pill pill-exp">Experimental</span>
                            )}
                            {rt.legacy && <span className="runtime-pill pill-legacy">Legacy</span>}
                            {rt.installedVersion ? (
                              <span className="runtime-pill pill-installed">
                                {rt.installedVersion}
                              </span>
                            ) : latest ? (
                              <span className="runtime-pill pill-muted">{latest}</span>
                            ) : null}
                          </div>
                          <div className="runtime-card-desc">{rt.description}</div>
                        </div>
                        <span className="runtime-check" aria-hidden="true">
                          {selected ? "✓" : ""}
                        </span>
                      </div>
                    </button>
                  );
                })}
              </div>

              {/* Version Pills for Active Managed Runtime */}
              {activeManagedRuntime && activeRuntimeReleases.length > 0 && (
                <div className="runtime-versions-block">
                  <div className="runtime-section-label">
                    {activeManagedRuntime.name} Version
                  </div>
                  <div className="runtime-version-pills">
                    <button
                      type="button"
                      className={`runtime-ver-pill ${!pinnedRuntimeTag ? "active" : ""}`}
                      onClick={() =>
                        handleRuntimeChange(
                          isAutoRuntime
                            ? "__auto__"
                            : `${MANAGED_RUNTIME_PREFIX}${activeManagedRuntime.id}`,
                        )
                      }
                    >
                      Latest{activeLatestTag ? ` (${activeLatestTag})` : ""}
                    </button>
                    {activeRuntimeReleases.slice(0, 12).map((rel) => {
                      const isPinned = pinnedRuntimeTag === rel.tag;
                      const isInstalled = activeManagedRuntime.installedVersion === rel.tag;
                      return (
                        <button
                          key={rel.tag}
                          type="button"
                          className={`runtime-ver-pill ${isPinned ? "active" : ""}`}
                          title={rel.publishedAt ? `Released ${rel.publishedAt}` : rel.tag}
                          onClick={() =>
                            handleRuntimeChange(
                              `${MANAGED_RUNTIME_PREFIX}${activeManagedRuntime.id}:${rel.tag}`,
                            )
                          }
                        >
                          <span>{rel.tag}</span>
                          {isInstalled && <span className="runtime-ver-dot" title="Installed" />}
                        </button>
                      );
                    })}
                  </div>
                </div>
              )}

              {/* Linux + AMD VIctory-xmem hint */}
              {runtimeRec?.hint && (
                <div className="runtime-xmem-callout">{runtimeRec.hint}</div>
              )}

              {/* Custom Runtimes */}
              <div className="runtime-custom-section">
                <div className="runtime-section-head">
                  <span className="runtime-section-label">Custom &amp; Local Runtimes</span>
                  <div className="runtime-custom-actions">
                    <button
                      type="button"
                      className="btn-ghost btn-xs"
                      onClick={() => {
                        setRuntimeModalOpen(false);
                        handleRuntimeChange("__add_victory__");
                      }}
                    >
                      + Add VIctory exe
                    </button>
                    <button
                      type="button"
                      className="btn-ghost btn-xs"
                      onClick={() => {
                        setRuntimeModalOpen(false);
                        handleRuntimeChange("__add_custom__");
                      }}
                    >
                      + Add command
                    </button>
                  </div>
                </div>
                {state.runtimes.length > 0 && (
                  <div className="runtime-custom-list">
                    {state.runtimes.map((rt) => {
                      const selected = selectedCustomRuntime?.id === rt.id;
                      return (
                        <div key={rt.id} className="runtime-custom-row">
                          <button
                            type="button"
                            className={`runtime-custom-item ${selected ? "selected" : ""}`}
                            title={rt.value}
                            onClick={() => handleRuntimeChange(rt.id)}
                          >
                            <div className="runtime-custom-info">
                              <span className="runtime-custom-name">{rt.name}</span>
                              <span className="runtime-custom-path">{rt.value}</span>
                            </div>
                            {rt.version && (
                              <span className="runtime-pill pill-muted">{rt.version}</span>
                            )}
                            <span className="runtime-check" aria-hidden="true">
                              {selected ? "✓" : ""}
                            </span>
                          </button>
                          <button
                            type="button"
                            className="runtime-custom-delete"
                            title={`Remove ${rt.name}`}
                            aria-label={`Remove ${rt.name}`}
                            onClick={() => handleRemoveRuntime(rt)}
                          >
                            ×
                          </button>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            </div>
          </div>
        )}

        {addModal && (
          <div className="modal-backdrop" onClick={() => setAddModal(null)}>
            <div className="modal-card" onClick={(e) => e.stopPropagation()}>
              <h3>{addModal === "victory" ? "Add New VIctory" : "Add New Custom Command"}</h3>
              <div className="modal-field">
                <label htmlFor="rt-name">Name</label>
                <input
                  id="rt-name"
                  className="modal-input"
                  type="text"
                  placeholder={addModal === "victory" ? "e.g. VIctory Nightly" : "e.g. Custom Launcher"}
                  value={rtName}
                  onChange={(e) => setRtName(e.target.value)}
                  autoFocus
                />
              </div>
              <div className="modal-field">
                <label htmlFor="rt-val">
                  {addModal === "victory" ? "VIctory Executable Path" : "Command to Run"}
                </label>
                <div className="modal-input-row">
                  <input
                    id="rt-val"
                    className="modal-input mono"
                    type="text"
                    placeholder={
                      addModal === "victory"
                        ? "C:\\Path\\To\\victory.exe"
                        : 'my-runner.exe --run "{exe}"'
                    }
                    value={rtValue}
                    onChange={(e) => setRtValue(e.target.value)}
                  />
                  {addModal === "victory" && isNative && (
                    <button
                      type="button"
                      className="btn-ghost"
                      onClick={() => send({ type: "browse_victory" })}
                    >
                      Browse
                    </button>
                  )}
                </div>
                <span className="modal-hint">
                  {addModal === "victory"
                    ? "Invoked as: <path> run <patched.exe> --execute"
                    : "Use {exe} where the patched game executable path should go (or it will be appended)."}
                </span>
              </div>
              <div className="modal-actions">
                <button type="button" className="btn-ghost" onClick={() => setAddModal(null)}>
                  Cancel
                </button>
                <button
                  type="button"
                  className="btn-play btn-sm"
                  disabled={!rtName.trim() || !rtValue.trim()}
                  onClick={handleSubmitRuntime}
                >
                  Save &amp; Select
                </button>
              </div>
            </div>
          </div>
        )}
        {state.toast && <div className="toast">{state.toast}</div>}

        {/* PLAY / LAUNCHER TAB */}
        {tab === "play" && (
          <div className="view play-view">
            <section className="hero-banner">
              <div className="hero-left">
                <img className="hero-logo" src={viperLogo} alt="VIper logo" />
                <div className="hero-copy">
                  <div className="hero-eyebrow">
                    <span>GTA VI MOD LOADER</span>
                    {state.updateAvailable && (
                      <span className="update-pill">UPDATE v{state.updateAvailable.version}</span>
                    )}
                    {state.betaEnabled && <span className="beta-pill">BETA CHANNEL</span>}
                  </div>
                  <h2>
                    {state.updateAvailable
                      ? `VIper v${state.updateAvailable.version} is ready`
                      : "Ready to play with VIper"}
                  </h2>
                  <p className={state.updateAvailable?.notes ? "hero-notes" : undefined}>
                    {state.updateAvailable?.notes
                      ? state.updateAvailable.notes
                      : `${state.installedMods.filter((m) => m.enabled && !m.native).length} active mod(s) linked cleanly into a separate copy — your original game files stay untouched. Press F4 or M in-game for the VIper Trainer.`}
                  </p>
                  {state.updateAvailable && (
                    <button
                      type="button"
                      className="hero-changelog-link"
                      onClick={() => handleOpenTab("changelog", state.updateAvailable?.version ?? null)}
                    >
                      Full changelog &raquo;
                    </button>
                  )}
                </div>
              </div>
              <div className="hero-cta">
                {state.failed ? (
                  <div className="cta-row">
                    <button
                      type="button"
                      className="btn-secondary"
                      onClick={() => send({ type: "open_log" })}
                    >
                      Open Log
                    </button>
                    <button
                      type="button"
                      className="btn-play"
                      onClick={() => send({ type: "close" })}
                    >
                      Close
                    </button>
                  </div>
                ) : updating ? (
                  <div className="cta-row">
                    <button
                      type="button"
                      className="btn-play btn-play-lg"
                      disabled
                    >
                      <span className="btn-spinner btn-spinner-light" aria-hidden="true" />
                      <span>Updating...</span>
                    </button>
                  </div>
                ) : state.waitingForGame ? (
                  <div className="cta-row">
                    <button
                      type="button"
                      className="btn-choose-exe"
                      onClick={handlePickGameExe}
                    >
                      <svg viewBox="0 0 16 16" width="16" height="16" fill="none" aria-hidden="true">
                        <path
                          d="M4 2.5H9.5L12.5 5.5V13.5H4V2.5ZM9.2 2.5V5.8H12.5"
                          stroke="currentColor"
                          strokeWidth="1.6"
                          strokeLinecap="round"
                          strokeLinejoin="round"
                        />
                      </svg>
                      <span>Choose game exe file</span>
                    </button>
                  </div>
                ) : state.choosing && state.updateAvailable ? (
                  <div className="cta-stack">
                    <button
                      type="button"
                      className="btn-play btn-update-play"
                      onClick={handleUpdateAndPlay}
                    >
                      <svg viewBox="0 0 16 16" width="17" height="17" fill="none">
                        <path
                          d="M8 2.5V10.5M8 10.5L4.8 7.3M8 10.5L11.2 7.3M3 13H13"
                          stroke="currentColor"
                          strokeWidth="1.9"
                          strokeLinecap="round"
                          strokeLinejoin="round"
                        />
                      </svg>
                      <span>Update &amp; Play</span>
                    </button>
                    <div className="cta-sub-row">
                      <button
                        type="button"
                        className="btn-secondary btn-play-sm"
                        onClick={handlePlay}
                      >
                        <svg viewBox="0 0 16 16" width="12" height="12" fill="currentColor">
                          <path d="M4 2.5L13.5 8L4 13.5V2.5Z" />
                        </svg>
                        <span>Play</span>
                      </button>
                      <button
                        type="button"
                        className="btn-secondary"
                        title="Launch immediately without preloading shaders"
                        onClick={handleQuickPlay}
                      >
                        Quick Play
                      </button>
                      <button
                        type="button"
                        className="btn-ghost"
                        onClick={handleNoMods}
                      >
                        Without Mods
                      </button>
                      <button
                        type="button"
                        className="btn-ghost"
                        title="Pre-compile VIctory shaders in a console window before launching"
                        onClick={handleBakeShaders}
                      >
                        Bake Shaders
                      </button>
                      <button
                        type="button"
                        className="btn-ghost"
                        title="Clear VIctory's compiled shader cache (keeps saves and settings)"
                        onClick={handleClearShaders}
                      >
                        Clear Shaders
                      </button>
                    </div>
                  </div>
                ) : (
                  <div className="cta-row">
                    <button
                      type="button"
                      className="btn-play btn-play-lg"
                      disabled={!state.choosing}
                      onClick={handlePlay}
                    >
                      <svg viewBox="0 0 16 16" width="16" height="16" fill="currentColor">
                        <path d="M4 2.5L13.5 8L4 13.5V2.5Z" />
                      </svg>
                      <span>{state.choosing ? "Play" : "Launching..."}</span>
                    </button>
                    {state.choosing && (
                      <>
                        <button
                          type="button"
                          className="btn-secondary"
                          title="Launch immediately without preloading shaders"
                          onClick={handleQuickPlay}
                        >
                          Quick Play
                        </button>
                        <button
                          type="button"
                          className="btn-secondary"
                          onClick={handleNoMods}
                        >
                          Without Mods
                        </button>
                        <button
                          type="button"
                          className="btn-ghost"
                          title="Pre-compile VIctory shaders in a console window before launching"
                          onClick={handleBakeShaders}
                        >
                          Bake Shaders
                        </button>
                        <button
                          type="button"
                          className="btn-ghost"
                          title="Clear VIctory's compiled shader cache (keeps saves and settings)"
                          onClick={handleClearShaders}
                        >
                          Clear Shaders
                        </button>
                      </>
                    )}
                  </div>
                )}
              </div>
            </section>

            <div className="play-grid">
              {state.steps.length > 0 && (
                <section className="card steps-card">
                  <div className="card-head">
                    <h3>Launch Pipeline</h3>
                    <span className="progress-pct">{state.progress}%</span>
                  </div>
                  <div className="steps-list">
                    {state.steps.map((step, idx) => (
                      <div key={idx} className={`step-row ${step.state}`}>
                        <StepIcon state={step.state} />
                        <span className="step-name">{step.name}</span>
                        {step.state === "now" && <span className="step-tag">Running</span>}
                        {step.state === "waiting" && (
                          <button
                            type="button"
                            className="btn-choose-exe btn-choose-exe-sm"
                            onClick={handlePickGameExe}
                          >
                            <svg viewBox="0 0 16 16" width="13" height="13" fill="none" aria-hidden="true">
                              <path
                                d="M4 2.5H9.5L12.5 5.5V13.5H4V2.5ZM9.2 2.5V5.8H12.5"
                                stroke="currentColor"
                                strokeWidth="1.6"
                                strokeLinecap="round"
                                strokeLinejoin="round"
                              />
                            </svg>
                            <span>Choose game exe file</span>
                          </button>
                        )}
                        {step.state === "skipped" && <span className="step-tag muted">Skipped</span>}
                      </div>
                    ))}
                  </div>
                  <div className="progress-track">
                    <div
                      className={`progress-fill ${state.failed ? "failed" : ""}`}
                      style={{ width: `${Math.max(0, Math.min(100, state.progress))}%` }}
                    />
                  </div>
                </section>
              )}

              <section className={`card status-card ${state.failed ? "error" : ""}`}>
                <div className="card-head">
                  <h3>{state.failed ? "Launch Failed" : state.choosing ? "Ready" : "Status"}</h3>
                  <button
                    type="button"
                    className={`btn-ghost ${!state.gameDir ? "btn-needs-game" : ""}`}
                    aria-disabled={!state.gameDir}
                    title={!state.gameDir ? "You need to select game exe first" : undefined}
                    onClick={handleOpenModsFolder}
                  >
                    Mods Folder
                  </button>
                </div>
                <div className="status-body">
                  {statusLines.length > 0 ? (
                    statusLines.map((line, i) => (
                      <p key={i} className={i === 0 ? "status-primary" : "status-secondary"}>
                        {line}
                      </p>
                    ))
                  ) : (
                    <p className="status-secondary">Preparing VIper...</p>
                  )}
                </div>
                <div className="quick-links">
                  <button
                    type="button"
                    className="quick-card"
                    onClick={() => handleOpenTab("marketplace")}
                  >
                    <strong>Browse Mod Marketplace</strong>
                    <span>Install signed mods with one click</span>
                  </button>
                  <button
                    type="button"
                    className="quick-card"
                    onClick={() => handleOpenTab("installed")}
                  >
                    <strong>Mod Settings</strong>
                    <span>Toggle mods &amp; open per-mod settings UI</span>
                  </button>
                </div>
              </section>
            </div>

            <section className="card" style={{ marginTop: 14 }}>
              <div className="card-head" style={{ flexWrap: "wrap", gap: 8 }}>
                <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
                  <h3>Performance Mode</h3>
                  {(state.ramGb != null || state.vramGb != null) && (
                    <span className="step-tag muted">
                      {[
                        state.ramGb != null ? `${state.ramGb} GB RAM` : null,
                        state.vramGb != null ? `${state.vramGb} GB VRAM` : null,
                      ]
                        .filter(Boolean)
                        .join(" · ")}
                      {state.perfRecommended ? " · Recommended" : ""}
                    </span>
                  )}
                </div>
                <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
                  <label
                    className="beta-toggle"
                    style={{ margin: 0, padding: "4px 10px" }}
                    title="Enable Series S (720p) + 30 FPS cap + lighter shader preload workers"
                  >
                    <input
                      type="checkbox"
                      checked={Boolean(state.performanceMode)}
                      onChange={handleTogglePerformance}
                    />
                    <span className="toggle-track">
                      <span className="toggle-thumb" />
                    </span>
                    <span className="toggle-text">
                      {state.performanceMode ? "Enabled (720p · 30 FPS)" : "Enable Preset"}
                    </span>
                  </label>
                  {(state.performanceMode || (state.preloadJobs ?? 0) > 0 || state.hasSettingsBackup) && (
                    <button
                      type="button"
                      className="btn-ghost"
                      title="Disable Performance Mode, reset preload workers, and restore backed-up victory-settings.txt"
                      onClick={handleRestoreSettings}
                    >
                      Restore Previous Settings
                    </button>
                  )}
                </div>
              </div>
              <div
                style={{
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  gap: 12,
                  flexWrap: "wrap",
                  marginTop: 8,
                }}
              >
                <div style={{ fontSize: 12, opacity: 0.82, lineHeight: 1.5, maxWidth: 520 }}>
                  <div>
                    <strong>Series S (720p):</strong> cuts VRAM &amp; GPU load significantly.{" "}
                    <strong>30 FPS cap:</strong> stabilizes frame pacing &amp; lowers CPU/GPU heat.
                  </div>
                  <div>
                    <strong>Preload Workers:</strong> caps parallel shader compilation to avoid RAM spikes.{" "}
                    Tip: toggle <strong>Show Console</strong> in the sidebar to watch live preload progress.
                  </div>
                </div>
                <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 12 }}>
                  <span style={{ opacity: 0.85 }}>Preload Workers:</span>
                  <select
                    className="runtime-select"
                    style={{ width: "auto", minWidth: 112 }}
                    value={state.preloadJobs ?? 0}
                    onChange={(e) => handlePreloadJobsChange(Number(e.target.value))}
                  >
                    <option value={0}>
                      Auto{state.performanceMode ? ` (${state.perfRecommendedJobs ?? 2})` : ""}
                    </option>
                    <option value={2}>2 (Lowest RAM)</option>
                    <option value={4}>4 (Balanced)</option>
                    <option value={6}>6</option>
                    <option value={8}>8</option>
                  </select>
                </label>
              </div>
            </section>

            <section className="card" style={{ marginTop: 14 }}>
              <div className="card-head" style={{ flexWrap: "wrap", gap: 8 }}>
                <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
                  <h3>Saves</h3>
                  <span className={`step-tag ${shareSavesEnabled ? "done" : "muted"}`}>
                    {shareSavesEnabled ? "Unified" : "Per-Runtime"}
                  </span>
                </div>
                <label
                  className="beta-toggle"
                  style={{ margin: 0, padding: "4px 10px" }}
                  title="Use one shared save folder across Darner, LARP, VIctory, ReVIctory, and FoxHound"
                >
                  <input
                    type="checkbox"
                    checked={shareSavesEnabled}
                    onChange={handleToggleShareSaves}
                  />
                  <span className="toggle-track">
                    <span className="toggle-thumb" />
                  </span>
                  <span className="toggle-text">Share Saves Across Runtimes</span>
                </label>
              </div>
              <div style={{ fontSize: 12, opacity: 0.78, lineHeight: 1.5, marginTop: 6 }}>
                Uses one shared save folder across Darner, LARP, VIctory, ReVIctory, and FoxHound so
                switching runtimes never hides your saves.
              </div>
              <div
                style={{
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  gap: 8,
                  flexWrap: "wrap",
                  marginTop: 10,
                  padding: "8px 10px",
                  borderRadius: 8,
                  background: "rgba(255,255,255,0.03)",
                  border: "1px solid rgba(255,255,255,0.08)",
                }}
              >
                <div style={{ minWidth: 0, flex: "1 1 260px" }}>
                  <div style={{ fontSize: 11, opacity: 0.65, marginBottom: 2 }}>
                    Active Save Folder
                  </div>
                  <div
                    style={{
                      fontFamily: "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
                      fontSize: 12,
                      wordBreak: "break-all",
                    }}
                  >
                    {state.activeSavesPath ?? "Not available"}
                  </div>
                </div>
                <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                  <button
                    type="button"
                    className="btn-secondary"
                    onClick={handleOpenSavesFolder}
                  >
                    Open Folder
                  </button>
                  <button
                    type="button"
                    className="btn-ghost"
                    onClick={handleScanSaves}
                  >
                    Scan / Refresh
                  </button>
                  <button
                    type="button"
                    className="btn-ghost"
                    onClick={handleBrowseImportSaves}
                  >
                    Import from Folder…
                  </button>
                </div>
              </div>
              {detectedSaves.length > 0 && (
                <div style={{ display: "flex", flexDirection: "column", gap: 6, marginTop: 10 }}>
                  <div style={{ fontSize: 11.5, opacity: 0.7 }}>
                    Detected Save Folders ({detectedSaves.length})
                  </div>
                  {detectedSaves.map((src) => (
                    <div
                      key={src.path}
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 10,
                        flexWrap: "wrap",
                        padding: "8px 10px",
                        borderRadius: 8,
                        background: src.isActive
                          ? "rgba(80, 200, 120, 0.07)"
                          : "rgba(255,255,255,0.025)",
                        border: src.isActive
                          ? "1px solid rgba(80, 200, 120, 0.25)"
                          : "1px solid rgba(255,255,255,0.07)",
                      }}
                    >
                      <div style={{ minWidth: 0, flex: "1 1 260px" }}>
                        <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                          <strong style={{ fontSize: 12.5 }}>{src.label}</strong>
                          {src.isActive && <span className="step-tag done">Active</span>}
                          <span style={{ fontSize: 11.5, opacity: 0.7 }}>
                            {src.fileCount} {src.fileCount === 1 ? "file" : "files"}
                            {src.fileCount > 0 ? ` · ${formatSaveSize(src.totalBytes)}` : ""}
                            {src.modifiedEpoch > 0 ? ` · ${formatSaveTime(src.modifiedEpoch)}` : ""}
                          </span>
                        </div>
                        <div
                          style={{
                            fontFamily: "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
                            fontSize: 11.5,
                            opacity: 0.72,
                            wordBreak: "break-all",
                            marginTop: 2,
                          }}
                        >
                          {src.path}
                        </div>
                      </div>
                      {!src.isActive && (
                        <button
                          type="button"
                          className="btn-secondary"
                          title="Back up current active saves (if any) and copy saves from this folder"
                          onClick={() => handleImportSaves(src.path)}
                        >
                          Import
                        </button>
                      )}
                    </div>
                  ))}
                </div>
              )}
            </section>

            <section className="card" style={{ marginTop: 14 }}>
              <div className="card-head" style={{ flexWrap: "wrap", gap: 8 }}>
                <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
                  <h3>Custom Runtime Settings</h3>
                  <span className={`step-tag ${hasCustomRuntimeSettings ? "done" : "muted"}`}>
                    {hasCustomRuntimeSettings ? "Active" : "Optional"}
                  </span>
                </div>
                <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                  {(hasCustomRuntimeSettings || customEnvDraft.trim() || customArgsDraft.trim()) && (
                    <button
                      type="button"
                      className="btn-ghost"
                      onClick={handleClearCustomRuntime}
                    >
                      Clear
                    </button>
                  )}
                  <button
                    type="button"
                    className="btn-secondary"
                    disabled={!customRuntimeDirty}
                    onClick={handleSaveCustomRuntime}
                  >
                    Save
                  </button>
                </div>
              </div>
              <div style={{ display: "flex", flexDirection: "column", gap: 10, marginTop: 10 }}>
                <label style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12 }}>
                  <span style={{ opacity: 0.85 }}>
                    Extra CLI Flags <span style={{ opacity: 0.6 }}>(appended to runtime command, quotes supported)</span>
                  </span>
                  <input
                    type="text"
                    className="modal-input"
                    style={{ fontFamily: "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace", fontSize: 12 }}
                    placeholder="e.g. --fps 60 --console series-s"
                    value={customArgsDraft}
                    onChange={(e) => setCustomArgsDraft(e.target.value)}
                  />
                </label>
                <label style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12 }}>
                  <span style={{ opacity: 0.85 }}>
                    Environment Variables{" "}
                    <span style={{ opacity: 0.6 }}>(one KEY=VALUE per line, # comments ignored)</span>
                  </span>
                  <textarea
                    className="modal-input"
                    rows={3}
                    style={{
                      fontFamily: "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
                      fontSize: 12,
                      resize: "vertical",
                      lineHeight: 1.45,
                    }}
                    placeholder={"# Examples (override launcher defaults):\nVICTORY_LOG=info\nDARNER_ALLOW_MODDED=1\nLARP_FRAME_RATE=60"}
                    value={customEnvDraft}
                    onChange={(e) => setCustomEnvDraft(e.target.value)}
                  />
                </label>
                <div style={{ fontSize: 11.5, opacity: 0.72 }}>
                  Applied after launcher defaults so your custom flags and <code>VICTORY_*</code> /{" "}
                  <code>DARNER_*</code> / <code>LARP_*</code> variables always win.
                </div>
              </div>
            </section>
          </div>
        )}

        {/* MOD MARKETPLACE TAB */}
        {tab === "marketplace" && (
          <div className="view marketplace-view">
            <div className="view-header">
              <div>
                <h2>Mod Marketplace</h2>
                <p className="view-sub">Browse and install VIper mods directly into your mods folder.</p>
              </div>
              <div className="view-actions">
                {hasUpgrades && (
                  <button
                    type="button"
                    className={`btn-secondary ${!state.gameDir ? "btn-needs-game" : ""}`}
                    aria-disabled={!state.gameDir}
                    title={!state.gameDir ? "You need to select game exe first" : undefined}
                    onClick={handleUpgradeAll}
                  >
                    Update All
                  </button>
                )}
                <button
                  type="button"
                  className="btn-ghost"
                  onClick={() => send({ type: "store_refresh" })}
                >
                  {state.storeLoading ? "Refreshing..." : "Refresh"}
                </button>
              </div>
            </div>

            <div ref={searchSentinelRef} className="marketplace-search-sentinel" aria-hidden="true" />
            <div className={`marketplace-search-bar${searchStuck ? " is-stuck" : ""}`}>
              <div className="marketplace-controls-top">
                <div className="marketplace-search-wrap">
                  <svg className="search-icon" viewBox="0 0 16 16" width="16" height="16" fill="none">
                    <circle cx="7.2" cy="7.2" r="4.8" stroke="currentColor" strokeWidth="1.6" />
                    <path d="M10.9 10.9L14 14" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
                  </svg>
                  <input
                    type="text"
                    className="marketplace-search-input"
                    placeholder="Search mods by name, author, tag, or description..."
                    value={search}
                    onChange={(e) => setSearch(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Escape" && search) {
                        e.preventDefault();
                        e.stopPropagation();
                        setSearch("");
                      }
                    }}
                  />
                  {search && (
                    <button
                      type="button"
                      className="search-clear"
                      aria-label="Clear search"
                      onClick={() => setSearch("")}
                    >
                      ×
                    </button>
                  )}
                </div>
                <div className="cl-filter-group marketplace-creator-filter" role="tablist" aria-label="Creator filter">
                  {(
                    [
                      { id: "all", label: "All Creators" },
                      { id: "official", label: "Official VIper" },
                      { id: "community", label: "Community" },
                    ] as const
                  ).map((opt) => (
                    <button
                      key={opt.id}
                      type="button"
                      role="tab"
                      aria-selected={creatorFilter === opt.id}
                      className={`cl-filter-pill ${creatorFilter === opt.id ? "active" : ""}`}
                      onClick={() => setCreatorFilter(opt.id)}
                    >
                      {opt.label}
                      <span className="cl-filter-count">{creatorCounts[opt.id]}</span>
                    </button>
                  ))}
                </div>
                <div className="marketplace-sort-wrap">
                  <label className="sr-only" htmlFor="marketplace-sort-select">
                    Sort mods
                  </label>
                  <select
                    id="marketplace-sort-select"
                    className="marketplace-sort-select"
                    aria-label="Sort mods"
                    value={sortBy}
                    onChange={(e) => setSortBy(e.target.value as MarketplaceSort)}
                  >
                    <option value="default">Sort: Featured</option>
                    <option value="favorites">Sort: Favorites First</option>
                    <option value="name">Sort: Name (A–Z)</option>
                    <option value="installed">Sort: Installed First</option>
                  </select>
                </div>
              </div>

              <div className="marketplace-filter-row">
                <div className="cl-filter-group marketplace-status-filter" role="tablist" aria-label="Status filter">
                  {(
                    [
                      { id: "all", label: "All", count: statusCounts.all, showCount: true },
                      { id: "favorites", label: "★ Favorites", count: statusCounts.favorites, showCount: true },
                      { id: "installed", label: "Installed", count: statusCounts.installed, showCount: true },
                      {
                        id: "updates",
                        label: "Updates Available",
                        count: statusCounts.updates,
                        showCount: statusCounts.updates > 0,
                      },
                      { id: "not_installed", label: "Not Installed", count: statusCounts.not_installed, showCount: true },
                    ] as const
                  ).map((opt) => (
                    <button
                      key={opt.id}
                      type="button"
                      role="tab"
                      aria-selected={statusFilter === opt.id}
                      className={`cl-filter-pill ${opt.id === "favorites" ? "fav-filter-pill" : ""} ${
                        opt.id === "updates" && opt.count > 0 ? "updates-filter-pill" : ""
                      } ${statusFilter === opt.id ? "active" : ""}`}
                      onClick={() => setStatusFilter(opt.id)}
                    >
                      {opt.label}
                      {opt.showCount && <span className="cl-filter-count">{opt.count}</span>}
                    </button>
                  ))}
                </div>

                {visibleStoreMods.length > 0 && (
                  <div className="marketplace-results-meta">
                    <span className="marketplace-results-count">
                      Showing {filteredStore.length} of {visibleStoreMods.length}{" "}
                      {visibleStoreMods.length === 1 ? "mod" : "mods"}
                    </span>
                    {hasActiveMarketplaceFilters && (
                      <button
                        type="button"
                        className="marketplace-clear-btn"
                        onClick={clearMarketplaceFilters}
                      >
                        Clear filters
                      </button>
                    )}
                  </div>
                )}
              </div>

              {availableTags.length > 0 && (
                <div className="marketplace-tags-row" role="tablist" aria-label="Category and tag filter">
                  <button
                    type="button"
                    role="tab"
                    aria-selected={selectedTag === null}
                    className={`marketplace-tag-pill ${selectedTag === null ? "active" : ""}`}
                    onClick={() => setSelectedTag(null)}
                  >
                    All Tags
                  </button>
                  {availableTags.map((t) => (
                    <button
                      key={t.tag}
                      type="button"
                      role="tab"
                      aria-selected={selectedTag === t.tag}
                      className={`marketplace-tag-pill ${selectedTag === t.tag ? "active" : ""} ${
                        t.count === 0 && selectedTag !== t.tag ? "dimmed" : ""
                      }`}
                      onClick={() => setSelectedTag(selectedTag === t.tag ? null : t.tag)}
                    >
                      {t.label}
                      <span className="marketplace-tag-count">{t.count}</span>
                    </button>
                  ))}
                </div>
              )}
            </div>

            {state.storeError && (
              <div className="card status-card error">
                <p className="status-primary">Could not load Mod Marketplace</p>
                <p className="status-secondary">{state.storeError}</p>
              </div>
            )}

            {state.storeLoading && state.storeMods.length === 0 ? (
              <div className="empty-state">Loading Mod Marketplace...</div>
            ) : filteredStore.length === 0 ? (
              <div className="empty-state marketplace-empty-state">
                <p>
                  {statusFilter === "favorites" && favoriteMods.size === 0
                    ? "No favorite mods yet. Click the ☆ star on any mod card to save it here."
                    : statusFilter === "updates" && statusCounts.updates === 0 && !search.trim() && !selectedTag
                      ? "All installed mods are up to date."
                      : hasActiveMarketplaceFilters
                        ? "No mods match your current filters."
                        : "No mods listed in the marketplace yet."}
                </p>
                {hasActiveMarketplaceFilters && (
                  <button
                    type="button"
                    className="btn-secondary btn-sm"
                    onClick={clearMarketplaceFilters}
                  >
                    Clear filters
                  </button>
                )}
              </div>
            ) : (
              <div className="mod-grid">
                {filteredStore.map((m) => {
                  const busy = state.storeBusyId === m.id;
                  const needsUpdate = Boolean(m.installed && wantsUpdate(m.installed, m.version));
                  const author = normalizeAuthor(m.author);
                  const isFav = favoriteMods.has(m.id);
                  const local = m.installed
                    ? state.installedMods.find((x) => x.storeId === m.id || x.file === m.file)
                    : undefined;
                  const statuses: ModStatus[] = [];
                  if (isMaintenanceRequired(m)) {
                    statuses.push({ kind: "maintenance", label: "Maintenance", title: "Needs maintenance: may not work right now" });
                  }
                  if (local) {
                    statuses.push(...installedModStatuses(local, needsUpdate && !local.pinned));
                  } else if (m.installed) {
                    statuses.push(
                      needsUpdate
                        ? { kind: "update", label: "Update", title: `Update available v${m.version}` }
                        : { kind: "installed", label: "Installed", title: `Installed v${m.installed}` }
                    );
                  }
                  return (
                    <article
                      key={m.id}
                      className="mod-poster-card"
                      onClick={() => setInspectStoreId(m.id)}
                    >
                      <div className="mod-poster-media">
                        {m.thumbnailUrl ? (
                          <img
                            src={m.thumbnailUrl}
                            alt={`${m.name} thumbnail`}
                            loading="lazy"
                            onError={(e) => {
                              e.currentTarget.style.display = "none";
                              const fallback = e.currentTarget.nextElementSibling as HTMLElement | null;
                              if (fallback) fallback.style.display = "flex";
                            }}
                          />
                        ) : null}
                        <div
                          className="mod-thumb-fallback"
                          style={m.thumbnailUrl ? { display: "none" } : undefined}
                        >
                          <span className="mod-thumb-monogram">{modMonogram(m.name)}</span>
                          <span className="mod-thumb-label">{m.id}</span>
                        </div>
                        <button
                          type="button"
                          className={`mod-fav-btn ${isFav ? "active" : ""}`}
                          aria-pressed={isFav}
                          aria-label={isFav ? `Remove ${m.name} from favorites` : `Add ${m.name} to favorites`}
                          title={isFav ? "Remove from favorites" : "Add to favorites"}
                          onClick={(e) => {
                            e.stopPropagation();
                            toggleFavoriteMod(m.id);
                          }}
                        >
                          {isFav ? "★" : "☆"}
                        </button>
                        <div className="mod-poster-top">
                          <ModStatusPills statuses={statuses} />
                        </div>
                        <span
                          className="dl-badge"
                          title={`${(m.downloads || 0).toLocaleString("en-US")} downloads`}
                        >
                          <DownloadIcon />
                          {formatCount(m.downloads)}
                        </span>
                        <div className="mod-poster-scrim" />
                      </div>
                      <div className="mod-poster-footer">
                        <div className="mod-poster-title-wrap">
                          <h3>{m.name}</h3>
                          <div className="mod-poster-author-row">
                            <span className="mod-poster-author">by {author.name}</span>
                            {isOfficialViperMod(m) && (
                              <span className="official-badge" title="Official VIper Team mod">
                                Official
                              </span>
                            )}
                          </div>
                        </div>
                        <GithubContributeButton source={m.source} variant="compact" modName={m.name} />
                      </div>
                    </article>
                  );
                })}
              </div>
            )}

            {inspectStoreId && (() => {
              const m = state.storeMods.find((x) => x.id === inspectStoreId);
              if (!m) return null;
              const busy = state.storeBusyId === m.id;
              const comingSoon = isComingSoon(m);
              const maintenance = isMaintenanceRequired(m);
              const needsUpdate = Boolean(m.installed && wantsUpdate(m.installed, m.version));
              const author = normalizeAuthor(m.author);
              const isFav = favoriteMods.has(m.id);
              const modTags = normalizeModTags(m.tags);
              return (
                <div className="modal-backdrop" onClick={() => setInspectStoreId(null)}>
                  <div
                    className="modal-card mod-inspect-modal"
                    role="dialog"
                    aria-label={m.name}
                    onClick={(e) => e.stopPropagation()}
                  >
                    <div className="mod-inspect-body" ref={inspectBodyRef} tabIndex={-1}>
                    <div className="mod-inspect-banner">
                      {m.thumbnailUrl ? (
                        <img src={m.thumbnailUrl} alt={m.name} />
                      ) : (
                        <div className="mod-thumb-fallback">
                          <span className="mod-thumb-monogram">{modMonogram(m.name)}</span>
                        </div>
                      )}
                    </div>
                    <div className="mod-inspect-head">
                      <div>
                        <h3>{m.name}</h3>
                        <div className="mod-meta">
                          <span>by {author.name}</span>
                          {isOfficialViperMod(m) && (
                            <span className="official-badge" title="Official VIper Team mod">
                              Official
                            </span>
                          )}
                          <span>·</span>
                          <span>v{m.version}</span>
                          <span>·</span>
                          <span>{(m.downloads || 0).toLocaleString("en-US")} downloads</span>
                          <span>·</span>
                          <span>{formatSize(m.size)}</span>
                          {m.license && (
                            <>
                              <span>·</span>
                              <span>{m.license}</span>
                            </>
                          )}
                        </div>
                      </div>
                      <button
                        type="button"
                        className={`mod-inspect-fav-btn ${isFav ? "active" : ""}`}
                        aria-pressed={isFav}
                        title={isFav ? "Remove from favorites" : "Add to favorites"}
                        onClick={() => toggleFavoriteMod(m.id)}
                      >
                        <span>{isFav ? "★" : "☆"}</span>
                        <span>{isFav ? "Favorited" : "Favorite"}</span>
                      </button>
                    </div>
                    {modTags.length > 0 && (
                      <div className="mod-inspect-tags">
                        {modTags.map((tag) => (
                          <button
                            key={tag}
                            type="button"
                            className="marketplace-tag-pill"
                            title={`Filter marketplace by ${formatTagLabel(tag)}`}
                            onClick={() => {
                              setSelectedTag(tag);
                              setInspectStoreId(null);
                            }}
                          >
                            {formatTagLabel(tag)}
                          </button>
                        ))}
                      </div>
                    )}
                    <p className="guide-text">{m.description}</p>
                    <GithubContributeButton source={m.source} modName={m.name} />
                    {maintenance && (
                      <div
                        className="needs-game-notice"
                        style={{
                          background: "rgba(217, 119, 6, 0.14)",
                          borderColor: "rgba(217, 119, 6, 0.45)",
                          color: "#fbbf24",
                        }}
                      >
                        <strong>Maintenance Required:</strong>{" "}
                        {m.maintenanceNotes || "This mod currently requires an update from its author before it can be installed."}
                      </div>
                    )}
                    {m.warning && m.warning.trim() && (
                      <div
                        className="needs-game-notice"
                        style={{
                          background: "rgba(217, 119, 6, 0.12)",
                          borderColor: "rgba(245, 158, 11, 0.45)",
                          color: "#fcd34d",
                        }}
                      >
                        <strong>Security Notice:</strong> {m.warning}
                      </div>
                    )}
                    {author.socials.length > 0 && (
                      <div className="author-socials">
                        {author.socials.map(([label, url]) => (
                          <button
                            key={label}
                            type="button"
                            className="social-chip"
                            title={url}
                            onClick={() => send({ type: "open_url", url })}
                          >
                            {formatSocialLabel(label)}
                          </button>
                        ))}
                      </div>
                    )}
                    {!comingSoon && !maintenance && !state.gameDir && (
                      <div className="needs-game-notice">
                        You need to select game exe first
                      </div>
                    )}
                    </div>
                    <div className="modal-actions">
                      <button
                        type="button"
                        className="btn-ghost"
                        onClick={() => setInspectStoreId(null)}
                      >
                        Close
                      </button>
                      {comingSoon ? (
                        <button
                          type="button"
                          className="btn-ghost"
                          disabled
                        >
                          Coming Soon
                        </button>
                      ) : maintenance && !m.installed ? (
                        <button
                          type="button"
                          className="btn-ghost"
                          disabled
                        >
                          Maintenance Required
                        </button>
                      ) : !m.compatible ? (
                        <button
                          type="button"
                          className="btn-play btn-sm"
                          onClick={() => {
                            setInspectStoreId(null);
                            setTab("play");
                            setState((s) => ({
                              ...s,
                              toast: m.minViperVersion
                                ? `Please update VIper to v${m.minViperVersion}+ before installing ${m.name}.`
                                : `Please update VIper before installing ${m.name}.`,
                            }));
                          }}
                        >
                          {m.minViperVersion
                            ? `Update VIper to v${m.minViperVersion}+`
                            : "Update VIper First"}
                        </button>
                      ) : m.installed ? (
                        <>
                          {needsUpdate && (
                            <button
                              type="button"
                              className={`btn-play btn-sm ${!state.gameDir ? "btn-needs-game" : ""}`}
                              disabled={busy}
                              aria-disabled={!state.gameDir}
                              onClick={() => handleStoreInstall(m.id)}
                            >
                              {busy ? "Updating..." : `Update to v${m.version}`}
                            </button>
                          )}
                          <button
                            type="button"
                            className={`btn-ghost btn-danger ${!state.gameDir ? "btn-needs-game" : ""}`}
                            disabled={busy}
                            aria-disabled={!state.gameDir}
                            onClick={() => handleStoreRemove(m.id)}
                          >
                            {busy ? "..." : "Remove"}
                          </button>
                        </>
                      ) : (
                        <button
                          type="button"
                          className={`btn-play btn-sm ${!state.gameDir ? "btn-needs-game" : ""}`}
                          disabled={busy}
                          aria-disabled={!state.gameDir}
                          onClick={() => handleStoreInstall(m.id)}
                        >
                          {busy ? "Installing..." : "Install Mod"}
                        </button>
                      )}
                    </div>
                  </div>
                </div>
              );
            })()}
          </div>
        )}

        {/* KEY BINDINGS TAB */}
        {tab === "keybinds" && (
          <KeyBindings
            installedMods={state.installedMods.filter((m) => !m.native)}
            onSetKeybind={handleSetKeybind}
            onResetKeybind={handleResetKeybind}
            onAutoAssign={handleAutoAssignKeybinds}
          />
        )}

        {/* CHANGELOG TAB */}
        {tab === "changelog" && (
          <Changelog currentVersion={state.version} focusVersion={changelogFocus} />
        )}

        {/* MOD SETTINGS TAB */}
        {tab === "installed" && (
          <div className="view installed-view">
            {activeMod ? (
              <>
                <div className="view-header">
                  <div style={{ display: "flex", alignItems: "center", gap: "12px" }}>
                    <button
                      type="button"
                      className="btn-ghost"
                      onClick={() => setSelectedMod(null)}
                    >
                      ← Back
                    </button>
                    <div>
                      <h2>{activeMod.displayName || activeMod.name}</h2>
                      <p className="view-sub">
                        {activeMod.file} ·{" "}
                        {activeMod.native ? "Skipped: not a VIper mod" : activeMod.enabled ? "Enabled" : "Disabled"}
                        {activeMod.storeVersion ? ` · v${activeMod.storeVersion}` : ""}
                        {activeMod.replacedBy
                          ? ` · Replaced by ${activeMod.replacedBy.name}`
                          : activeMod.hasUpdate && activeMod.latestVersion
                            ? ` (v${activeMod.latestVersion} available)`
                            : ""}
                      </p>
                    </div>
                  </div>
                  <div className="view-actions">
                    {!activeMod.native && (
                    <label
                      className="mini-toggle"
                      title={activeMod.enabled ? "Disable mod" : "Enable mod"}
                    >
                      <input
                        type="checkbox"
                        checked={activeMod.enabled}
                        onChange={(e) => handleToggleMod(activeMod.name, e.target.checked)}
                      />
                      <span className="toggle-track">
                        <span className="toggle-thumb" />
                      </span>
                    </label>
                    )}
                    {activeMod.replacedBy && activeMod.storeId ? (
                      <button
                        type="button"
                        className="btn-play btn-sm"
                        disabled={state.storeBusyId === activeMod.storeId}
                        title={`Installs ${activeMod.replacedBy.name}, keeps your settings and removes ${activeMod.displayName || activeMod.name}`}
                        onClick={() => handleStoreMigrate(activeMod.storeId!)}
                      >
                        {state.storeBusyId === activeMod.storeId
                          ? "Migrating..."
                          : `Migrate to ${activeMod.replacedBy.name}`}
                      </button>
                    ) : (activeMod.hasUpdate ||
                        (activeMod.pinned &&
                          activeMod.latestVersion &&
                          activeMod.latestVersion !== activeMod.storeVersion)) &&
                      activeMod.storeId && (
                      <button
                        type="button"
                        className={activeMod.pinned ? "btn-ghost btn-sm" : "btn-play btn-sm"}
                        title={activeMod.pinned ? "Unpins the mod and installs the store version" : undefined}
                        disabled={state.storeBusyId === activeMod.storeId}
                        onClick={() => handleStoreInstall(activeMod.storeId!)}
                      >
                        {state.storeBusyId === activeMod.storeId
                          ? "Updating..."
                          : `Update to v${activeMod.latestVersion}`}
                      </button>
                    )}
                    {!activeMod.customUiHtml && (
                      <button
                        type="button"
                        className="btn-ghost"
                        onClick={() => setRawMode((r) => !r)}
                      >
                        {rawMode ? "Form View" : "Raw TOML"}
                      </button>
                    )}
                    <button
                      type="button"
                      className="btn-ghost btn-danger"
                      onClick={() => {
                        handleUninstallMod(activeMod.name);
                        setSelectedMod(null);
                      }}
                    >
                      Uninstall
                    </button>
                  </div>
                </div>

                {savedNotice && <div className="saved-banner">{savedNotice}</div>}

                {activeMod.replacedBy && (
                  <div className="mod-replaced-notice">
                    <div>
                      <strong>Replaced by {activeMod.replacedBy.name}</strong>
                      <span>
                        This mod is no longer maintained. Migrating installs {activeMod.replacedBy.name} v
                        {activeMod.replacedBy.version} with your current settings and removes this one.
                      </span>
                    </div>
                  </div>
                )}

                {!activeMod.native &&
                  (activeMod.pinned ||
                    (activeMod.rollback?.length ?? 0) > 0 ||
                    (activeMod.retired?.length ?? 0) > 0 ||
                    activeMod.storeId) && (
                    <div className="mod-versions">
                      {activeMod.pinned && (
                        <div className="mod-versions-row mod-versions-pinned">
                          <span>
                            <strong>Pinned to v{activeMod.pinned}</strong> · you rolled back, so this mod gets no
                            updates until you unpin it or pick Update.
                          </span>
                          <button type="button" className="btn-ghost btn-sm" onClick={() => handleUnpin(activeMod.file)}>
                            Unpin
                          </button>
                        </div>
                      )}
                      {(activeMod.rollback ?? []).map((b) => (
                        <div className="mod-versions-row" key={b.sha256}>
                          <span>
                            Previous build v{b.version}
                            {b.saved ? ` · kept ${new Date(b.saved).toLocaleDateString()}` : ""}
                          </span>
                          <button
                            type="button"
                            className="btn-ghost btn-sm"
                            disabled={state.storeBusyId === activeMod.file}
                            title="Puts this build back (checked against its recorded SHA-256). Your settings stay as they are."
                            onClick={() => handleRollback(activeMod.file, b.sha256)}
                          >
                            Roll back to v{b.version}
                          </button>
                        </div>
                      ))}
                      {(activeMod.retired ?? []).map((b) => (
                        <div className="mod-versions-row" key={b.sha256}>
                          <span>
                            {b.name} v{b.version} is now part of this mod.
                          </span>
                          <button
                            type="button"
                            className="btn-ghost btn-sm"
                            disabled={state.storeBusyId === b.file}
                            title={`Puts ${b.name} back and turns ${activeMod.displayName || activeMod.name} off`}
                            onClick={() => handleRollback(b.file, b.sha256)}
                          >
                            Put back {b.name} v{b.version}
                          </button>
                        </div>
                      ))}
                      {activeMod.storeId && (
                        <label className="mod-versions-row mod-versions-beta">
                          <span>
                            Get beta versions
                            <small>
                              {activeMod.betaVersion
                                ? ` · beta v${activeMod.betaVersion} available`
                                : " · no beta right now"}
                            </small>
                          </span>
                          <input
                            type="checkbox"
                            checked={Boolean(activeMod.betaOptIn)}
                            onChange={(e) => handleSetBeta(activeMod.storeId!, e.target.checked)}
                          />
                        </label>
                      )}
                    </div>
                  )}

                <GithubContributeButton
                  source={
                    state.storeMods.find(
                      (s) => (activeMod.storeId && s.id === activeMod.storeId) || s.file === activeMod.file
                    )?.source
                  }
                  modName={activeMod.displayName || activeMod.name}
                />

                <section className="card mod-detail" style={{ flex: 1 }}>
                  <div className="mod-interface-host">
                    {activeMod.customUiHtml ? (
                      <iframe
                        key={activeMod.name}
                        ref={iframeRef}
                        className="mod-iframe"
                        title={`${activeMod.name} interface`}
                        sandbox="allow-scripts"
                        srcDoc={injectViperModApi(activeMod.customUiHtml, activeMod.name)}
                        onLoad={() => {
                          iframeRef.current?.contentWindow?.postMessage(
                            { type: "viper_mod_config", name: activeMod.name, config: activeMod.configText },
                            "*"
                          );
                        }}
                      />
                    ) : rawMode || draftEntries.length === 0 ? (
                      <div className="raw-editor">
                        <textarea
                          value={draftConfig}
                          placeholder="# Mod settings (mods/<name>.toml)"
                          onChange={(e) => setDraftConfig(e.target.value)}
                        />
                        <div className="editor-foot">
                          <span className="hint-text">
                            Tip: a mod can also drop <code>mods/{activeMod.name}.ui.html</code> to provide its own custom interface here.
                          </span>
                          <button
                            type="button"
                            className="btn-play btn-sm"
                            onClick={() => handleSaveModConfig(activeMod.name, draftConfig)}
                          >
                            Save Settings
                          </button>
                        </div>
                      </div>
                    ) : (
                      <div className="form-editor">
                        <div className="form-rows">
                          {draftEntries.map((entry, idx) => (
                            <div key={`${entry.section}.${entry.key}`} className="form-row">
                              <div className="form-label">
                                <span className="form-section">[{entry.section}]</span>
                                <strong>{entry.key}</strong>
                              </div>
                              {entry.kind === "bool" ? (
                                <label className="mini-toggle">
                                  <input
                                    type="checkbox"
                                    checked={entry.value === "true"}
                                    onChange={(e) => {
                                      const next = draftEntries.map((it, i) =>
                                        i === idx ? { ...it, value: e.target.checked ? "true" : "false" } : it
                                      );
                                      setDraftEntries(next);
                                      setDraftConfig(serializeSimpleToml(next));
                                    }}
                                  />
                                  <span className="toggle-track">
                                    <span className="toggle-thumb" />
                                  </span>
                                </label>
                              ) : (
                                <input
                                  type="text"
                                  className="form-input"
                                  value={entry.value}
                                  onChange={(e) => {
                                    const next = draftEntries.map((it, i) =>
                                      i === idx ? { ...it, value: e.target.value } : it
                                    );
                                    setDraftEntries(next);
                                    setDraftConfig(serializeSimpleToml(next));
                                  }}
                                />
                              )}
                            </div>
                          ))}
                        </div>
                        <div className="editor-foot">
                          <span className="hint-text">
                            Saved to <code>mods/{activeMod.name}.toml</code> (applied next launch).
                          </span>
                          <button
                            type="button"
                            className="btn-play btn-sm"
                            onClick={() => handleSaveModConfig(activeMod.name, serializeSimpleToml(draftEntries))}
                          >
                            Save Settings
                          </button>
                        </div>
                      </div>
                    )}
                  </div>
                </section>
              </>
            ) : (
              <>
                <div className="view-header">
                  <div>
                    <h2>Mod Settings</h2>
                    <p className="view-sub">
                      Click any installed mod to configure its settings, or toggle mods on and off.
                    </p>
                  </div>
                  <div className="view-actions">
                    {state.gameDir && (
                      <label
                        className="mod-beta-default"
                        title="Mods you haven't chosen for get their beta versions too. Turning it off never downgrades a mod."
                      >
                        <input
                          type="checkbox"
                          checked={Boolean(state.betaModsDefault)}
                          onChange={(e) => handleSetBetaDefault(e.target.checked)}
                        />
                        Beta versions for all mods
                      </label>
                    )}
                    {state.installedMods.some((m) => m.hasUpdate) && (
                      <button
                        type="button"
                        className={`btn-play btn-sm ${!state.gameDir ? "btn-needs-game" : ""}`}
                        aria-disabled={!state.gameDir}
                        onClick={handleUpgradeAll}
                      >
                        Update All
                      </button>
                    )}
                    <button
                      type="button"
                      className={`btn-ghost ${!state.gameDir ? "btn-needs-game" : ""}`}
                      aria-disabled={!state.gameDir}
                      title={!state.gameDir ? "You need to select game exe first" : undefined}
                      onClick={handleOpenModsFolder}
                    >
                      Open Mods Folder
                    </button>
                    <button
                      type="button"
                      className="btn-ghost"
                      onClick={() => send({ type: "mods_refresh" })}
                    >
                      Refresh
                    </button>
                  </div>
                </div>

                {state.installedMods.length === 0 ? (
                  <div className="empty-state">
                    No mods found in your mods folder yet. Visit the Mod Marketplace or drop a <code>.dll</code> into <code>mods/</code>.
                  </div>
                ) : (
                  <>
                  <div className="marketplace-controls-top installed-search-row">
                    <div className="marketplace-search-wrap">
                      <svg className="search-icon" viewBox="0 0 16 16" width="16" height="16" fill="none" aria-hidden="true">
                        <circle cx="7.2" cy="7.2" r="4.8" stroke="currentColor" strokeWidth="1.6" />
                        <path d="M10.9 10.9L14 14" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
                      </svg>
                      <input
                        type="text"
                        className="marketplace-search-input"
                        placeholder="Search installed mods by name, author, tag, or description..."
                        aria-label="Search installed mods"
                        value={installedSearch}
                        onChange={(e) => setInstalledSearch(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === "Escape" && installedSearch) {
                            e.preventDefault();
                            e.stopPropagation();
                            setInstalledSearch("");
                          }
                        }}
                      />
                      {installedSearch && (
                        <button
                          type="button"
                          className="search-clear"
                          aria-label="Clear search"
                          onClick={() => setInstalledSearch("")}
                        >
                          ×
                        </button>
                      )}
                    </div>
                    {installedSearch.trim() && (
                      <span className="installed-search-count" aria-live="polite">
                        {filteredInstalled.length} of {installedRows.length}
                      </span>
                    )}
                  </div>
                  {filteredInstalled.length === 0 ? (
                    <div className="empty-state">
                      No installed mod matches “{installedSearch.trim()}”.{" "}
                      <button type="button" className="btn-ghost btn-sm" onClick={() => setInstalledSearch("")}>
                        Clear search
                      </button>
                    </div>
                  ) : (
                  <div className="mod-grid">
                    {filteredInstalled.map(({ m, store: storeMatch }) => {
                      const title = m.displayName || storeMatch?.name || m.name;
                      const thumbUrl = storeMatch?.thumbnailUrl;
                      const favId = m.storeId || storeMatch?.id || null;
                      const isFav = Boolean(favId && favoriteMods.has(favId));
                      return (
                        <article
                          key={m.name}
                          className={`mod-poster-card ${!m.enabled ? "disabled" : ""}`}
                          onClick={() => setSelectedMod(m.name)}
                        >
                          <div className="mod-poster-media">
                            {thumbUrl ? (
                              <img
                                src={thumbUrl}
                                alt={`${title} thumbnail`}
                                loading="lazy"
                                onError={(e) => {
                                  e.currentTarget.style.display = "none";
                                  const fallback = e.currentTarget.nextElementSibling as HTMLElement | null;
                                  if (fallback) fallback.style.display = "flex";
                                }}
                              />
                            ) : null}
                            <div
                              className="mod-thumb-fallback"
                              style={thumbUrl ? { display: "none" } : undefined}
                            >
                              <span className="mod-thumb-monogram">{modMonogram(title)}</span>
                              <span className="mod-thumb-label">{m.name}</span>
                            </div>
                            {favId && (
                              <button
                                type="button"
                                className={`mod-fav-btn ${isFav ? "active" : ""}`}
                                aria-pressed={isFav}
                                aria-label={isFav ? `Remove ${title} from favorites` : `Add ${title} to favorites`}
                                title={isFav ? "Remove from favorites" : "Add to favorites"}
                                onClick={(e) => {
                                  e.stopPropagation();
                                  toggleFavoriteMod(favId);
                                }}
                              >
                                {isFav ? "★" : "☆"}
                              </button>
                            )}
                            <div className="mod-poster-top">
                              <ModStatusPills statuses={installedModStatuses(m)} />
                            </div>
                            <div className="mod-poster-scrim" />
                          </div>
                          <div className="mod-poster-footer">
                            <div className="mod-poster-title-wrap">
                              <h3>{title}</h3>
                              <span className="mod-poster-author">
                                {m.file} · {formatSize(m.size)}
                              </span>
                              {m.native && (
                                <span className="mod-native-note">{NATIVE_NOTE}</span>
                              )}
                            </div>
                            {!m.native && (
                            <label
                              className="mini-toggle"
                              onClick={(e) => e.stopPropagation()}
                            >
                              <input
                                type="checkbox"
                                checked={m.enabled}
                                onChange={(e) => handleToggleMod(m.name, e.target.checked)}
                              />
                              <span className="toggle-track">
                                <span className="toggle-thumb" />
                              </span>
                            </label>
                            )}
                          </div>
                        </article>
                      );
                    })}
                  </div>
                  )}
                  </>
                )}
              </>
            )}
          </div>
        )}

        {/* CREATE MOD TAB */}
        {tab === "create" && (
          <div className="view guide-view">
            <div className="view-header">
              <div>
                <h2>Create a Mod</h2>
                <p className="view-sub">
                  Copy this prompt into Claude Code, Cursor, Codex, or any coding agent and finish it with your idea.
                </p>
              </div>
            </div>

            <section className="card guide-card">
              <div className="prompt-box">
                <p className="prompt-text">{CREATE_MOD_PROMPT}</p>
                <div className="prompt-actions">
                  <button
                    type="button"
                    className="btn-play btn-sm"
                    onClick={() => copyText("prompt", CREATE_MOD_PROMPT)}
                  >
                    {copiedKey === "prompt" ? "Copied!" : "Copy Prompt"}
                  </button>
                  <button
                    type="button"
                    className="btn-ghost"
                    onClick={() => send({ type: "open_url", url: REPO_URL })}
                  >
                    Open Repo
                  </button>
                </div>
              </div>
            </section>
          </div>
        )}

        {/* MY MODS TAB (developer account) */}
        {tab === "mymods" && (
          <MyMods
            isNative={isNative}
            signedIn={Boolean(state.devSignedIn)}
            loading={Boolean(state.devLoading)}
            busy={Boolean(state.devBusy)}
            error={state.devError ?? null}
            account={state.devAccount ?? null}
            tokenShown={state.devTokenShown ?? null}
            thumbPath={devThumb}
            setThumbPath={setDevThumb}
            copyText={copyText}
            copiedKey={copiedKey}
            onUploadNew={() => {
              setSugUpdatesId(null);
              setTab("upload");
            }}
            onUploadVersion={(m) => {
              const author = normalizeAuthor(m.author);
              const parts = m.version.split(".").map((x) => parseInt(x, 10));
              const next =
                parts.length === 3 && parts.every((x) => Number.isFinite(x))
                  ? `${parts[0]}.${parts[1]}.${parts[2] + 1}`
                  : m.version;
              setSugUpdatesId(m.id);
              setSugName(m.name);
              setSugVersion(next);
              setSugDesc(m.description);
              setSugAuthor(author.name);
              const devMod = state.devAccount?.mods.find((x) => x.id === m.id);
              setSugDiscordUser(devMod?.discordUsername || "");
              setSugSource(m.source || "");
              setSugDll("");
              setSugUi("");
              setSugThumb("");
              setTab("upload");
            }}
          />
        )}

        {/* UPLOAD MOD (SUGGESTION) TAB */}
        {tab === "upload" && (
          <div className="view guide-view">
            <div className="view-header">
              <div>
                <h2>Upload a Mod</h2>
                <p className="view-sub">
                  Submit your mod directly from the launcher. Uploads are tagged <strong>Suggestion</strong> (hidden from players until moderators review and approve them).
                </p>
              </div>
            </div>

            <section className="card upload-form-card">
              {sugUpdatesId && (
                <div className="saved-banner dev-update-banner">
                  <span>
                    New version of <strong>{state.devAccount?.mods.find((m) => m.id === sugUpdatesId)?.name || sugUpdatesId}</strong>:
                    it replaces the live mod once a moderator approves it.
                  </span>
                  <button type="button" className="btn-ghost btn-sm" onClick={() => setSugUpdatesId(null)}>
                    Upload as a new mod instead
                  </button>
                </div>
              )}
              {state.suggestionResult && (
                <div className="saved-banner">{state.suggestionResult}</div>
              )}
              {state.suggestionError && (
                <div className="card status-card error">
                  <p className="status-primary">{state.suggestionError}</p>
                </div>
              )}

              <div className="upload-grid">
                <div className="modal-field">
                  <label htmlFor="sug-name">Mod Name *</label>
                  <input
                    id="sug-name"
                    className="modal-input"
                    type="text"
                    placeholder="e.g. Spotify FM"
                    value={sugName}
                    onChange={(e) => setSugName(e.target.value)}
                  />
                </div>
                <div className="modal-field">
                  <label htmlFor="sug-ver">Version *</label>
                  <input
                    id="sug-ver"
                    className="modal-input mono"
                    type="text"
                    placeholder="0.1.0"
                    value={sugVersion}
                    onChange={(e) => setSugVersion(e.target.value)}
                  />
                </div>
                <div className="modal-field full">
                  <label htmlFor="sug-desc">Description *</label>
                  <input
                    id="sug-desc"
                    className="modal-input"
                    type="text"
                    placeholder="What does your mod do?"
                    value={sugDesc}
                    onChange={(e) => setSugDesc(e.target.value)}
                  />
                </div>
                <div className="modal-field">
                  <label htmlFor="sug-author">Author Name *</label>
                  <input
                    id="sug-author"
                    className="modal-input"
                    type="text"
                    placeholder="Your handle or name"
                    value={sugAuthor}
                    onChange={(e) => setSugAuthor(e.target.value)}
                  />
                </div>
                <div className="modal-field">
                  <label htmlFor="sug-discord-user">Discord Username *</label>
                  <input
                    id="sug-discord-user"
                    className="modal-input"
                    type="text"
                    placeholder="e.g. your_name"
                    autoComplete="off"
                    spellCheck={false}
                    aria-invalid={Boolean(sugDiscordUser.trim() && sugDiscordError)}
                    value={sugDiscordUser}
                    onChange={(e) => setSugDiscordUser(e.target.value)}
                  />
                  {sugDiscordUser.trim() && sugDiscordError ? (
                    <span className="field-error">{sugDiscordError}</span>
                  ) : (
                    <span className="field-hint">
                      {sugUpdatesId && !sugUpdatesMod?.discordUsername
                        ? "Required to upload a new version: this mod has no Discord username on file yet."
                        : "Only moderators see it, to reach you about your mod."}
                    </span>
                  )}
                </div>
                <FilePickerField
                  label="Release DLL *"
                  target="suggestion_dll"
                  accept=".dll"
                  emptyLabel="Choose mod .dll file"
                  hint="Compiled Windows DLL"
                  value={sugDll}
                  isNative={isNative}
                  onChange={setSugDll}
                />
                <FilePickerField
                  label="Config UI HTML (optional)"
                  target="suggestion_ui"
                  accept=".html,.htm"
                  emptyLabel="Choose .ui.html file"
                  hint="Optional custom settings UI"
                  value={sugUi}
                  isNative={isNative}
                  onChange={setSugUi}
                />
                <FilePickerField
                  label={sugThumbRequired ? "Thumbnail Image *" : "New Thumbnail Image (optional)"}
                  target="suggestion_thumb"
                  accept="image/png,image/jpeg,image/webp,.png,.jpg,.jpeg,.webp"
                  emptyLabel={sugThumbRequired ? "Choose thumbnail image" : "Keep the current thumbnail"}
                  hint="PNG, JPG, or WebP"
                  value={sugThumb}
                  isNative={isNative}
                  onChange={setSugThumb}
                />
                <div className="modal-field">
                  <label htmlFor="sug-source">GitHub Source Repo *</label>
                  <input
                    id="sug-source"
                    className="modal-input"
                    type="url"
                    required
                    placeholder="https://github.com/owner/repo"
                    autoComplete="off"
                    spellCheck={false}
                    aria-invalid={Boolean(sugSource.trim() && sugSourceError)}
                    value={sugSource}
                    onChange={(e) => {
                      const v = e.target.value;
                      setSugSource(v);
                      const owner = githubOwnerUrl(v);
                      if (owner) setSugGithub(owner);
                    }}
                  />
                  {sugSource.trim() && sugSourceError ? (
                    <span className="field-error">{sugSourceError}</span>
                  ) : (
                    <span className="field-hint">{GITHUB_SOURCE_HINT}</span>
                  )}
                </div>
                <div className="modal-field">
                  <label htmlFor="sug-gh">Author GitHub</label>
                  <input
                    id="sug-gh"
                    className="modal-input"
                    type="text"
                    placeholder="Filled from the source repo"
                    value={sugGithub}
                    onChange={(e) => setSugGithub(e.target.value)}
                  />
                  <span className="field-hint">Filled in from the GitHub source repo's owner.</span>
                </div>
              </div>

              <details className="upload-optional">
                <summary>Optional</summary>
                <div className="upload-grid">
                  <div className="modal-field full">
                    <label htmlFor="sug-video">Demo Video URL</label>
                    <input
                      id="sug-video"
                      className="modal-input"
                      type="text"
                      placeholder="https://youtube.com/... or streamable link"
                      value={sugVideo}
                      onChange={(e) => setSugVideo(e.target.value)}
                    />
                  </div>
                </div>
              </details>

              <div className="editor-foot">
                <span className="hint-text">
                  {sugMissing.length
                    ? `Still needed: ${sugMissing.join(", ")}.`
                    : <>Uploaded directly to the VIper Mod Library under the <code>Suggestion</code> tag for moderator review.</>}
                </span>
                <button
                  type="button"
                  className="btn-play btn-sm"
                  disabled={Boolean(state.suggestionSubmitting) || sugMissing.length > 0}
                  onClick={handleSubmitSuggestion}
                >
                  {state.suggestionSubmitting ? "Uploading..." : "Submit Mod Suggestion"}
                </button>
              </div>
            </section>
          </div>
        )}
      </main>
    </div>
  );
}
