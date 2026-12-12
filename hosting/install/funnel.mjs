// Install funnel: which download newcomers get (zip or exe), and how far their install gets.
//
//   GET  /download          cohort download. A new visitor gets cookie viper_dl=zip with
//                           probability ZIP_SHARE (default 0.5), else viper_dl=exe (90 days);
//                           a returning visitor keeps theirs. zip -> 302 to KV install/zip_url
//                           (the GitHub release asset); exe -> the stable viper.exe. While
//                           install/zip_url is empty the zip cohort gets the exe.
//   GET  /download/zip      explicit zip (the exe while install/zip_url is empty)
//   GET  /download/exe      explicit exe (the fallback link under the site's download buttons);
//                           with ZIP_SHARE=1 every route serves the zip
//        Every GET is recorded: time, cohort, what was served, explicit, referrer host, ?src=,
//        the zip's version, whether it looked like a bot. No IP, no user agent.
//   POST /api/install/event {"v":1,"install_id":"<32 hex>","source":"zip-v1","stage":"bat_open",
//                            "version":"...","runtime":"","detail":""}
//        204 (stored or duplicate) | 400 malformed | 429 rate limited (per address, in memory)
//   GET  /api/install/health  200 "ok"
//
// Admin (server-side auth like /admin/telemetry; before auth a bare 404 page / bare 401 API):
//   GET  /admin/install-funnel       server-rendered page (no script)
//   GET  /api/admin/install-funnel   the same as JSON (?days=N, default 30)
//
// GitHub's download_count of the zip assets (VIper-<ver>-install.zip in viper-community/viper)
// is polled hourly by `node cron.mjs install-github` and kept per day.
//
// Storage: <DATA_DIR>/install/funnel.sqlite. The install id 000...0 is the test id: stored with
// test = 1 and left out of the funnel numbers.

import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { DatabaseSync } from "node:sqlite";
import { isAdmin } from "../telemetry/admin-auth.mjs";

export const STAGES = [
  "bat_open",
  "bat_step",
  "bat_done",
  "bat_fail",
  "update_bat_open",
  "update_bat_done",
  "update_bat_fail",
  "launcher_start",
  "game_found",
  "game_start",
  "in_world",
  "launcher_fatal",
  "game_crash",
  "launcher_exit",
];
const STAGE_SET = new Set(STAGES);
export const FUNNEL = ["bat_open", "bat_done", "launcher_start", "game_found", "game_start", "in_world"];
// game_found: how the launcher got the game exe. launcher_exit: the step the launcher was on
// when it closed without starting the game ("<step>" or "<step>:<progress>", e.g.
// "download_runtime:42/150").
export const GAME_FOUND_HOW = ["auto", "picker", "folder", "saved", "running"];
const GAME_FOUND_SET = new Set(GAME_FOUND_HOW);
const EXIT_DETAIL_RE = /^[a-z][a-z0-9_]{0,39}(?::[\x21-\x7e]{1,40})?$/;
const FAILS = ["bat_fail", "update_bat_fail", "launcher_fatal", "game_crash"];
export const TEST_ID = "0".repeat(32);
export const COOKIE = "viper_dl";
const COOKIE_MAX_AGE = 90 * 86400;
export const ZIP_URL_KEY = "install/zip_url";
export const GITHUB_REPO = "viper-community/viper";
const ZIP_ASSET_RE = /^VIper-(.+)-install\.zip$/;

const MAX_BODY = 4096;
const DEDUP_MS = 10 * 60_000;
const MAX_EVENTS_PER_INSTALL = 400;
// Per address: a burst of 60 events, then one a second. Plus a global hourly ceiling.
const IP_BUCKET = { cap: 60, perSec: 1 };
const GLOBAL_PER_HOUR = 50_000;
const BOT_UA = /bot|crawl|spider|slurp|preview|facebookexternalhit|embed|curl|wget|python|go-http|java\/|okhttp|headless|scan|monitor|fetch/i;

const NO_STORE = {
  "Cache-Control": "no-store, no-cache, must-revalidate",
  "X-Robots-Tag": "noindex, nofollow, noarchive",
  "X-Content-Type-Options": "nosniff",
  "Referrer-Policy": "no-referrer",
};
const ADMIN_HEADERS = { ...NO_STORE, "X-Frame-Options": "DENY" };

const bare = (status, headers = ADMIN_HEADERS) => new Response(null, { status, headers });
const adminJson = (data, status = 200) =>
  new Response(JSON.stringify(data, null, 2) + "\n", { status, headers: { "Content-Type": "application/json; charset=utf-8", ...ADMIN_HEADERS } });

export function utcDay(ms = Date.now()) {
  return new Date(ms).toISOString().slice(0, 10);
}

/** The zip's version from its URL or asset name ("" when it does not match). */
export function zipVersionOf(urlOrName) {
  const name = String(urlOrName || "").split(/[?#]/)[0].split("/").pop() || "";
  const m = ZIP_ASSET_RE.exec(decodeURIComponent(name));
  return m ? m[1] : "";
}

const SCHEMA = `
PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000;
CREATE TABLE IF NOT EXISTS hits (
  id INTEGER PRIMARY KEY, ts INTEGER NOT NULL, day TEXT NOT NULL, cohort TEXT NOT NULL,
  served TEXT NOT NULL, explicit INTEGER NOT NULL, new_visitor INTEGER NOT NULL,
  ref_host TEXT NOT NULL DEFAULT '', src TEXT NOT NULL DEFAULT '', zip_version TEXT NOT NULL DEFAULT '',
  bot INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS hits_day ON hits (day);
CREATE TABLE IF NOT EXISTS events (
  id INTEGER PRIMARY KEY, ts INTEGER NOT NULL, day TEXT NOT NULL, install_id TEXT NOT NULL,
  stage TEXT NOT NULL, version TEXT NOT NULL, source TEXT NOT NULL, runtime TEXT NOT NULL,
  detail TEXT NOT NULL, test INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS events_install ON events (install_id, ts);
CREATE INDEX IF NOT EXISTS events_stage ON events (stage, ts);
CREATE TABLE IF NOT EXISTS installs (
  install_id TEXT PRIMARY KEY, first_ts INTEGER NOT NULL, day TEXT NOT NULL, source TEXT NOT NULL,
  zip_version TEXT NOT NULL DEFAULT '', events INTEGER NOT NULL DEFAULT 0, dropped INTEGER NOT NULL DEFAULT 0,
  test INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS installs_day ON installs (day);
CREATE TABLE IF NOT EXISTS install_stages (
  install_id TEXT NOT NULL, stage TEXT NOT NULL, first_ts INTEGER NOT NULL, version TEXT NOT NULL,
  PRIMARY KEY (install_id, stage));
CREATE TABLE IF NOT EXISTS github_counts (
  day TEXT NOT NULL, asset TEXT NOT NULL, tag TEXT NOT NULL, zip_version TEXT NOT NULL,
  count INTEGER NOT NULL, polled_at INTEGER NOT NULL, PRIMARY KEY (day, asset));
CREATE TABLE IF NOT EXISTS github_polls (at INTEGER NOT NULL, ok INTEGER NOT NULL, note TEXT NOT NULL);
`;

export class FunnelStore {
  constructor(dataDir) {
    const dir = path.join(dataDir, "install");
    fs.mkdirSync(dir, { recursive: true });
    this.db = new DatabaseSync(path.join(dir, "funnel.sqlite"));
    this.db.exec(SCHEMA);
    const q = (sql) => this.db.prepare(sql);
    this.qHit = q(`INSERT INTO hits (ts, day, cohort, served, explicit, new_visitor, ref_host, src, zip_version, bot)
        VALUES (?,?,?,?,?,?,?,?,?,?)`);
    this.qInstall = q("SELECT * FROM installs WHERE install_id=?");
    this.qInsInstall = q("INSERT INTO installs (install_id, first_ts, day, source, zip_version, test) VALUES (?,?,?,?,?,?)");
    this.qDup = q(`SELECT 1 FROM events WHERE install_id=? AND stage=? AND version=? AND source=? AND runtime=? AND detail=? AND ts>=? LIMIT 1`);
    this.qEvent = q(`INSERT INTO events (ts, day, install_id, stage, version, source, runtime, detail, test) VALUES (?,?,?,?,?,?,?,?,?)`);
    this.qStage = q("INSERT OR IGNORE INTO install_stages (install_id, stage, first_ts, version) VALUES (?,?,?,?)");
    this.qBump = q("UPDATE installs SET events = events + 1, zip_version = CASE WHEN ? != '' AND (zip_version = '' OR ?) THEN ? ELSE zip_version END WHERE install_id=?");
    this.qDrop = q("UPDATE installs SET dropped = dropped + 1 WHERE install_id=?");
    this.qGh = q(`INSERT INTO github_counts (day, asset, tag, zip_version, count, polled_at) VALUES (?,?,?,?,?,?)
        ON CONFLICT(day, asset) DO UPDATE SET count=excluded.count, tag=excluded.tag, polled_at=excluded.polled_at`);
    this.qPoll = q("INSERT INTO github_polls (at, ok, note) VALUES (?,?,?)");
  }

  hit({ ts = Date.now(), cohort, served, explicit, newVisitor, refHost = "", src = "", zipVersion = "", bot = false }) {
    this.qHit.run(ts, utcDay(ts), cohort, served, explicit ? 1 : 0, newVisitor ? 1 : 0, refHost, src, zipVersion, bot ? 1 : 0);
  }

  // One validated event. Returns "stored" | "duplicate" | "dropped" (install over its cap).
  event(e, ts = Date.now()) {
    const test = e.install_id === TEST_ID ? 1 : 0;
    let inst = this.qInstall.get(e.install_id);
    if (inst && Number(inst.events) >= MAX_EVENTS_PER_INSTALL) {
      this.qDrop.run(e.install_id);
      return "dropped";
    }
    if (this.qDup.get(e.install_id, e.stage, e.version, e.source, e.runtime, e.detail, ts - DEDUP_MS)) return "duplicate";
    this.db.exec("BEGIN");
    try {
      if (!inst) this.qInsInstall.run(e.install_id, ts, utcDay(ts), e.source, "", test);
      this.qEvent.run(ts, utcDay(ts), e.install_id, e.stage, e.version, e.source, e.runtime, e.detail, test);
      this.qStage.run(e.install_id, e.stage, ts, e.version);
      // The install's zip version: its bat_open's version wins, else the first one seen.
      const isOpen = e.stage === "bat_open" ? 1 : 0;
      this.qBump.run(e.version, isOpen, e.version, e.install_id);
      this.db.exec("COMMIT");
    } catch (err) {
      this.db.exec("ROLLBACK");
      throw err;
    }
    return "stored";
  }

  // Records one poll of GitHub's counts: [{asset, tag, count}].
  githubCounts(assets, now = Date.now()) {
    const day = utcDay(now);
    for (const a of assets) this.qGh.run(day, a.asset, a.tag, zipVersionOf(a.asset), Number(a.count) || 0, now);
    this.qPoll.run(now, 1, `${assets.length} assets`);
  }

  githubFailed(note, now = Date.now()) {
    this.qPoll.run(now, 0, String(note).slice(0, 300));
  }

  deleteTestEvents() {
    const a = this.db.prepare("DELETE FROM events WHERE test = 1").run();
    this.db.prepare("DELETE FROM install_stages WHERE install_id = ?").run(TEST_ID);
    this.db.prepare("DELETE FROM installs WHERE test = 1").run();
    return Number(a.changes);
  }

  // The admin report: per day and zip version, downloads and installs reaching each stage.
  report({ days = 30, now = Date.now() } = {}) {
    days = Math.min(Math.max(Number(days) || 30, 1), 400);
    const since = utcDay(now - (days - 1) * 86_400_000);
    const rows = new Map();
    const row = (day, ver) => {
      const k = `${day}\u0000${ver}`;
      if (!rows.has(k))
        rows.set(k, {
          day,
          zip_version: ver,
          downloads: { cohort_zip: 0, explicit_zip: 0, exe: 0, cohort_exe: 0, explicit_exe: 0, zip_cohort_got_exe: 0, new_visitors: 0, bots: 0, github: 0 },
          installs: Object.fromEntries(FUNNEL.map((s) => [s, 0])),
        });
      return rows.get(k);
    };
    const hits = this.db
      .prepare(
        `SELECT day, zip_version, cohort, served, explicit, bot, new_visitor, COUNT(*) AS n FROM hits WHERE day >= ?
         GROUP BY day, zip_version, cohort, served, explicit, bot, new_visitor`
      )
      .all(since);
    for (const h of hits) {
      const r = row(h.day, h.served === "zip" ? h.zip_version : "");
      const n = Number(h.n);
      const d = r.downloads;
      if (h.bot) {
        d.bots += n;
        continue;
      }
      if (h.new_visitor) d.new_visitors += n;
      if (h.served === "zip") h.explicit ? (d.explicit_zip += n) : (d.cohort_zip += n);
      else {
        d.exe += n;
        if (h.explicit) d.explicit_exe += n;
        else if (h.cohort === "zip") d.zip_cohort_got_exe += n;
        else d.cohort_exe += n;
      }
    }
    // GitHub: download_count is cumulative; a day's downloads = that day's last count minus the
    // asset's previous recorded count (the first record counts in full).
    const gh = this.db.prepare("SELECT day, asset, zip_version, count FROM github_counts ORDER BY asset, day").all();
    const lastByAsset = new Map();
    const githubTotals = {};
    for (const g of gh) {
      const prev = lastByAsset.get(g.asset) ?? 0;
      lastByAsset.set(g.asset, Number(g.count));
      githubTotals[g.asset] = Number(g.count);
      if (g.day >= since) row(g.day, g.zip_version).downloads.github += Math.max(0, Number(g.count) - prev);
    }
    // Installs: by the day of their first event and their zip version; each counted once per stage.
    const inst = this.db
      .prepare(
        `SELECT i.day, i.zip_version, s.stage, COUNT(*) AS n FROM installs i JOIN install_stages s ON s.install_id = i.install_id
         WHERE i.test = 0 AND i.day >= ? AND s.stage IN (${FUNNEL.map(() => "?").join(",")}) GROUP BY i.day, i.zip_version, s.stage`
      )
      .all(since, ...FUNNEL);
    for (const x of inst) row(x.day, x.zip_version).installs[x.stage] += Number(x.n);
    const pct = (a, b) => (b > 0 ? Math.round((1000 * a) / b) / 10 : null);
    const out = [...rows.values()].sort((a, b) => (a.day === b.day ? a.zip_version.localeCompare(b.zip_version) : b.day.localeCompare(a.day)));
    for (const r of out) {
      const zipDl = r.downloads.cohort_zip + r.downloads.explicit_zip;
      const i = r.installs;
      r.conversion = {
        bat_open_per_zip_download: pct(i.bat_open, zipDl),
        bat_open_per_github_download: pct(i.bat_open, r.downloads.github),
        bat_done_per_bat_open: pct(i.bat_done, i.bat_open),
        launcher_start_per_bat_open: pct(i.launcher_start, i.bat_open),
        game_found_per_launcher_start: pct(i.game_found, i.launcher_start),
        game_start_per_launcher_start: pct(i.game_start, i.launcher_start),
        game_start_per_bat_open: pct(i.game_start, i.bat_open),
        in_world_per_bat_open: pct(i.in_world, i.bat_open),
      };
    }
    const failures = this.db
      .prepare(
        `SELECT stage, detail, COUNT(*) AS events, COUNT(DISTINCT install_id) AS installs, MAX(ts) AS last_ts, MAX(version) AS version
         FROM events WHERE test = 0 AND day >= ? AND stage IN (${FAILS.map(() => "?").join(",")})
         GROUP BY stage, detail ORDER BY last_ts DESC LIMIT 200`
      )
      .all(since, ...FAILS)
      .map(plain);
    // Where launchers were closed without starting the game: distinct installs per step (the
    // detail's part before ":"), and how many of them never reached game_start at all.
    const exits = this.db
      .prepare(
        `SELECT CASE WHEN instr(e.detail, ':') > 0 THEN substr(e.detail, 1, instr(e.detail, ':') - 1) ELSE e.detail END AS step,
           COUNT(*) AS events, COUNT(DISTINCT e.install_id) AS installs,
           COUNT(DISTINCT CASE WHEN g.install_id IS NULL THEN e.install_id END) AS installs_never_started_game,
           MAX(e.ts) AS last_ts, MAX(e.version) AS version
         FROM events e LEFT JOIN install_stages g ON g.install_id = e.install_id AND g.stage = 'game_start'
         WHERE e.test = 0 AND e.day >= ? AND e.stage = 'launcher_exit'
         GROUP BY step ORDER BY installs DESC, last_ts DESC LIMIT 100`
      )
      .all(since)
      .map(plain);
    const exitDetails = this.db
      .prepare(
        `SELECT detail, COUNT(DISTINCT install_id) AS installs, MAX(ts) AS last_ts FROM events
         WHERE test = 0 AND day >= ? AND stage = 'launcher_exit' AND instr(detail, ':') > 0
         GROUP BY detail ORDER BY last_ts DESC LIMIT 50`
      )
      .all(since)
      .map(plain);
    const found = this.db
      .prepare(
        `SELECT detail AS how, COUNT(DISTINCT install_id) AS installs FROM events
         WHERE test = 0 AND day >= ? AND stage = 'game_found' GROUP BY detail ORDER BY installs DESC`
      )
      .all(since)
      .map(plain);
    const totals = plain(
      this.db
        .prepare(
          `SELECT (SELECT COUNT(*) FROM hits) AS hits, (SELECT COUNT(*) FROM events WHERE test = 0) AS events,
             (SELECT COUNT(*) FROM installs WHERE test = 0) AS installs, (SELECT COALESCE(SUM(dropped),0) FROM installs) AS dropped_over_cap`
        )
        .get()
    );
    const lastPoll = this.db.prepare("SELECT at, ok, note FROM github_polls ORDER BY at DESC LIMIT 1").get();
    const recent = this.db.prepare("SELECT ts, install_id, stage, version, source, runtime, detail, test FROM events ORDER BY id DESC LIMIT 50").all().map(plain);
    return {
      since,
      days,
      rows: out.map((r) => ({ ...r, downloads: { ...r.downloads }, installs: { ...r.installs } })),
      failures,
      launcher_exits: exits,
      launcher_exit_details: exitDetails,
      game_found: found,
      github: { repo: GITHUB_REPO, totals: githubTotals, last_poll: lastPoll ? plain(lastPoll) : null },
      totals,
      recent_events: recent,
    };
  }
}

function plain(r) {
  const o = {};
  for (const [k, v] of Object.entries(r)) o[k] = typeof v === "bigint" ? Number(v) : v;
  return o;
}

class Buckets {
  constructor() {
    this.m = new Map();
  }
  take(key, { cap, perSec }, now = Date.now()) {
    let b = this.m.get(key);
    if (!b) b = { tokens: cap, at: now };
    b.tokens = Math.min(cap, b.tokens + ((now - b.at) / 1000) * perSec);
    b.at = now;
    this.m.set(key, b);
    if (this.m.size > 50_000) this.m.clear();
    if (b.tokens < 1) return Math.max(1, Math.ceil((1 - b.tokens) / perSec));
    b.tokens -= 1;
    return 0;
  }
}

const str = (v) => (v == null ? "" : typeof v === "string" ? v : null);
// Printable text only (no control characters); null when it is not a string or too long.
function text(v, max) {
  const s = str(v);
  if (s === null || [...s].length > max || /[\u0000-\u001f\u007f]/.test(s)) return null;
  return s;
}

/** Validates an event body; returns the event or a string naming what is wrong. */
export function validateEvent(b) {
  if (!b || typeof b !== "object" || Array.isArray(b)) return "body";
  if (b.v !== 1) return "v";
  const install_id = typeof b.install_id === "string" ? b.install_id : "";
  if (!/^[0-9a-f]{32}$/.test(install_id)) return "install_id";
  if (typeof b.stage !== "string" || !STAGE_SET.has(b.stage)) return "stage";
  const source = text(b.source, 32);
  if (!source || !/^[a-z0-9][a-z0-9.-]*$/.test(source)) return "source";
  const version = text(b.version, 40);
  if (version === null) return "version";
  const runtime = text(b.runtime, 40);
  if (runtime === null) return "runtime";
  const detail = text(b.detail, 200);
  if (detail === null) return "detail";
  if (b.stage === "game_found" && !GAME_FOUND_SET.has(detail)) return "detail";
  if (b.stage === "launcher_exit" && (!EXIT_DETAIL_RE.test(detail) || detail.startsWith("after_game"))) return "detail";
  return { install_id, stage: b.stage, source, version, runtime, detail };
}

function readCookie(request, name) {
  for (const part of (request.headers.get("Cookie") || "").split(";")) {
    const i = part.indexOf("=");
    if (i !== -1 && part.slice(0, i).trim() === name) return part.slice(i + 1).trim();
  }
  return "";
}

function refHost(request, ownHost) {
  try {
    const h = new URL(request.headers.get("Referer") || "").hostname.toLowerCase();
    if (!h || h === ownHost) return h ? "(self)" : "";
    return h.slice(0, 100);
  } catch {
    return "";
  }
}

async function readCapped(request, cap) {
  if (Number(request.headers.get("content-length") || 0) > cap) return null;
  if (!request.body) return Buffer.alloc(0);
  const reader = request.body.getReader();
  const parts = [];
  let n = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    n += value.length;
    if (n > cap) {
      await reader.cancel().catch(() => {});
      return null;
    }
    parts.push(Buffer.from(value.buffer, value.byteOffset, value.byteLength));
  }
  return Buffer.concat(parts, n);
}

/**
 * cfg: {DATA_DIR, ADMIN_PASSWORD, ZIP_SHARE}
 * deps: {kv (get(key) -> string|null), exeRedirect(url) -> Response, random() (tests)}
 */
export function createInstallFunnel(cfg, deps) {
  const share = cfg.ZIP_SHARE === undefined || cfg.ZIP_SHARE === "" ? 0.5 : Number(cfg.ZIP_SHARE);
  const zipShare = Number.isFinite(share) ? Math.min(Math.max(share, 0), 1) : 0.5;
  const random = deps.random || Math.random;
  const ipKey = crypto.randomBytes(32);
  const buckets = new Buckets();
  let globalHour = { at: 0, n: 0 };
  let store = null;
  const getStore = () => (store ||= new FunnelStore(cfg.DATA_DIR));

  async function zipUrl() {
    try {
      const v = String((await deps.kv.get(ZIP_URL_KEY)) || "").trim();
      return /^https:\/\/\S+$/.test(v) ? v : "";
    } catch (e) {
      console.error("[install] zip_url", e);
      return "";
    }
  }

  async function download(request, url, kind) {
    const explicit = kind !== "cohort";
    const have = readCookie(request, COOKIE);
    let cohort = have === "zip" || have === "exe" ? have : "";
    const newVisitor = !cohort && !explicit;
    if (newVisitor) cohort = random() < zipShare ? "zip" : "exe";
    // ZIP_SHARE=1: everyone gets the zip, also returning exe-cohort visitors and /download/exe
    // (the exe still downloads when no zip is published).
    const want = zipShare >= 1 ? "zip" : explicit ? kind : cohort;
    const zip = want === "zip" ? await zipUrl() : "";
    const served = zip ? "zip" : "exe";
    let res;
    if (zip) res = new Response(null, { status: 302, headers: { "Cache-Control": "no-store", Location: zip } });
    else res = await deps.exeRedirect(url);
    const headers = new Headers(res.headers);
    headers.set("Cache-Control", "no-store");
    headers.set("Vary", "Cookie");
    if (newVisitor) headers.append("Set-Cookie", `${COOKIE}=${cohort}; Max-Age=${COOKIE_MAX_AGE}; Path=/; SameSite=Lax; Secure; HttpOnly`);
    if (request.method === "GET") {
      try {
        const src = (url.searchParams.get("src") || "").slice(0, 40);
        getStore().hit({
          cohort: cohort || "none",
          served,
          explicit,
          newVisitor,
          refHost: refHost(request, url.hostname.toLowerCase()),
          src: /^[A-Za-z0-9._-]*$/.test(src) ? src : "",
          zipVersion: zip ? zipVersionOf(zip) : "",
          bot: BOT_UA.test(request.headers.get("User-Agent") || "") || !request.headers.get("User-Agent"),
        });
      } catch (e) {
        console.error("[install] hit", e);
      }
    }
    return new Response(request.method === "HEAD" ? null : res.body, { status: res.status, headers });
  }

  async function event(request) {
    const ip = crypto.createHmac("sha256", ipKey).update(request.headers.get("CF-Connecting-IP") || "").digest("hex");
    const now = Date.now();
    if (now - globalHour.at > 3600_000) globalHour = { at: now, n: 0 };
    const wait = buckets.take(ip, IP_BUCKET, now);
    if (wait || globalHour.n >= GLOBAL_PER_HOUR) {
      const after = String(wait || 600);
      return new Response(null, { status: 429, headers: { ...NO_STORE, "Retry-After": after } });
    }
    globalHour.n++;
    const body = await readCapped(request, MAX_BODY);
    if (!body) return new Response("too large\n", { status: 400, headers: NO_STORE });
    let parsed;
    try {
      parsed = JSON.parse(body.toString("utf8"));
    } catch {
      return new Response("bad json\n", { status: 400, headers: NO_STORE });
    }
    const e = validateEvent(parsed);
    if (typeof e === "string") return new Response(`bad ${e}\n`, { status: 400, headers: NO_STORE });
    getStore().event(e, now);
    return new Response(null, { status: 204, headers: NO_STORE });
  }

  return {
    matches(path) {
      return (
        path === "/download" ||
        path === "/download/zip" ||
        path === "/download/exe" ||
        path === "/api/install" ||
        path.startsWith("/api/install/") ||
        path === "/admin/install-funnel" ||
        path === "/api/admin/install-funnel" ||
        path.startsWith("/api/admin/install-funnel/")
      );
    },
    async fetch(request) {
      const url = new URL(request.url);
      const path = url.pathname.replace(/\/+$/, "") || "/";
      const m = request.method;
      if (path.startsWith("/download")) {
        if (m !== "GET" && m !== "HEAD") return new Response("Method Not Allowed\n", { status: 405, headers: { Allow: "GET, HEAD" } });
        return download(request, url, path === "/download" ? "cohort" : path.slice("/download/".length));
      }
      if (path === "/api/install/health" && (m === "GET" || m === "HEAD")) {
        return new Response(m === "HEAD" ? null : "ok\n", { status: 200, headers: { "Content-Type": "text/plain; charset=utf-8", ...NO_STORE } });
      }
      if (path === "/api/install/event") {
        if (m !== "POST") return new Response(null, { status: 405, headers: { ...NO_STORE, Allow: "POST" } });
        return event(request);
      }
      if (path.startsWith("/api/install")) return new Response(null, { status: 404, headers: NO_STORE });
      // Admin: nothing before auth, answered exactly like the rest of /admin.
      const authed = isAdmin(request, cfg.ADMIN_PASSWORD);
      if (path === "/admin/install-funnel") {
        if (!authed || !["GET", "HEAD"].includes(m)) return bare(404);
        return new Response(m === "HEAD" ? null : renderPage(getStore().report({ days: url.searchParams.get("days") || 30 })), {
          status: 200,
          headers: {
            "Content-Type": "text/html; charset=utf-8",
            "Content-Security-Policy": "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'",
            ...ADMIN_HEADERS,
          },
        });
      }
      if (!authed) return bare(401);
      if (path === "/api/admin/install-funnel" && m === "GET") return adminJson(getStore().report({ days: url.searchParams.get("days") || 30 }));
      return adminJson({ error: "not_found" }, 404);
    },
    store: getStore,
    zipShare,
  };
}

/** One poll of GitHub's release assets; stores the zip assets' download counts. */
export async function pollGithub(store, { fetchFn = fetch, repo = GITHUB_REPO, now = Date.now() } = {}) {
  const assets = [];
  try {
    for (let page = 1; page <= 3; page++) {
      const r = await fetchFn(`https://api.github.com/repos/${repo}/releases?per_page=100&page=${page}`, {
        headers: { Accept: "application/vnd.github+json", "User-Agent": "viper-mods-install-funnel", "X-GitHub-Api-Version": "2022-11-28" },
        signal: AbortSignal.timeout(20_000),
      });
      if (!r.ok) throw new Error(`GitHub ${r.status}`);
      const list = await r.json();
      for (const rel of list) for (const a of rel.assets || []) if (ZIP_ASSET_RE.test(a.name)) assets.push({ asset: a.name, tag: String(rel.tag_name || ""), count: Number(a.download_count) || 0 });
      if (list.length < 100) break;
    }
  } catch (e) {
    store.githubFailed(e.message, now);
    throw e;
  }
  store.githubCounts(assets, now);
  return assets;
}

// ---------------------------------------------------------------- admin page (server-rendered)
const esc = (v) => String(v ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
const when = (ms) => (ms ? new Date(Number(ms)).toISOString().replace("T", " ").slice(0, 19) : "");
const pc = (v) => (v == null ? "" : `${v}%`);

function renderPage(r) {
  const rows = (list, cols) => list.map((x) => `<tr>${cols.map((c) => `<td>${c(x)}</td>`).join("")}</tr>`).join("");
  const lp = r.github.last_poll;
  return `<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Install funnel</title><style>
body{font:13px/1.4 system-ui,sans-serif;margin:16px;background:#0f1115;color:#e6e6e6}
table{border-collapse:collapse;width:100%;margin:8px 0 20px}td,th{padding:3px 6px;border-bottom:1px solid #2a2e37;text-align:left;vertical-align:top}
th{color:#9aa3b2;font-weight:600}.k{display:inline-block;margin-right:18px}.m{color:#9aa3b2}a{color:#7cc4ff}
</style></head><body>
<h1>Install funnel</h1>
<p><span class="k">since ${esc(r.since)} (${esc(r.days)} days)</span><span class="k">${esc(r.totals.hits)} download hits</span>
<span class="k">${esc(r.totals.installs)} installs</span><span class="k">${esc(r.totals.events)} events</span>
<span class="k">GitHub poll: ${lp ? `${when(lp.at)} ${lp.ok ? "ok" : "FAILED"} (${esc(lp.note)})` : "never"}</span></p>
<p class="m">Downloads: cohort zip / explicit zip / exe (cohort exe, explicit exe, zip cohort served the exe while no zip was published) / GitHub's own count that day. Bots are counted apart.
Installs are counted on the day of their first event, under their zip version; percentages are of bat_open
(game_found: of launcher_start).</p>
<table><tr><th>day</th><th>zip version</th><th>zip (cohort)</th><th>zip (explicit)</th><th>exe</th><th>exe split</th><th>GitHub</th><th>bots</th>
<th>bat_open</th><th>bat_done</th><th>launcher_start</th><th>game_found</th><th>game_start</th><th>in_world</th></tr>
${rows(r.rows, [
  (x) => esc(x.day),
  (x) => esc(x.zip_version || "(exe / none)"),
  (x) => esc(x.downloads.cohort_zip),
  (x) => esc(x.downloads.explicit_zip),
  (x) => esc(x.downloads.exe),
  (x) => `<span class="m">${esc(x.downloads.cohort_exe)} / ${esc(x.downloads.explicit_exe)} / ${esc(x.downloads.zip_cohort_got_exe)}</span>`,
  (x) => esc(x.downloads.github),
  (x) => `<span class="m">${esc(x.downloads.bots)}</span>`,
  (x) => `${esc(x.installs.bat_open)} <span class="m">${pc(x.conversion.bat_open_per_zip_download)}</span>`,
  (x) => `${esc(x.installs.bat_done)} <span class="m">${pc(x.conversion.bat_done_per_bat_open)}</span>`,
  (x) => `${esc(x.installs.launcher_start)} <span class="m">${pc(x.conversion.launcher_start_per_bat_open)}</span>`,
  (x) => `${esc(x.installs.game_found)} <span class="m">${pc(x.conversion.game_found_per_launcher_start)} of launcher_start</span>`,
  (x) => `${esc(x.installs.game_start)} <span class="m">${pc(x.conversion.game_start_per_bat_open)}</span>`,
  (x) => `${esc(x.installs.in_world)} <span class="m">${pc(x.conversion.in_world_per_bat_open)}</span>`,
])}</table>
<h2>Launcher closed before the game started (launcher_exit)</h2>
<p class="m">Distinct installs per step the launcher was on when it closed; "never started" = installs with no game_start at all.</p>
<table><tr><th>step</th><th>installs</th><th>never started</th><th>events</th><th>last</th><th>version</th></tr>
${rows(r.launcher_exits, [(x) => esc(x.step || "(none)"), (x) => esc(x.installs), (x) => esc(x.installs_never_started_game), (x) => esc(x.events), (x) => when(x.last_ts), (x) => esc(x.version)])}</table>
${r.launcher_exit_details.length ? `<table><tr><th>exit detail</th><th>installs</th><th>last</th></tr>
${rows(r.launcher_exit_details, [(x) => esc(x.detail), (x) => esc(x.installs), (x) => when(x.last_ts)])}</table>` : ""}
<h2>How the game exe was found (game_found)</h2><table><tr><th>how</th><th>installs</th></tr>
${rows(r.game_found, [(x) => esc(x.how), (x) => esc(x.installs)])}</table>
<h2>Failures</h2><table><tr><th>last</th><th>stage</th><th>detail</th><th>events</th><th>installs</th><th>version</th></tr>
${rows(r.failures, [(x) => when(x.last_ts), (x) => esc(x.stage), (x) => esc(x.detail), (x) => esc(x.events), (x) => esc(x.installs), (x) => esc(x.version)])}</table>
<h2>GitHub totals</h2><table><tr><th>asset</th><th>download_count</th></tr>
${rows(Object.entries(r.github.totals), [(x) => esc(x[0]), (x) => esc(x[1])])}</table>
<h2>Latest events</h2><table><tr><th>time</th><th>install</th><th>stage</th><th>version</th><th>source</th><th>runtime</th><th>detail</th><th>test</th></tr>
${rows(r.recent_events, [(x) => when(x.ts), (x) => esc(x.install_id.slice(0, 12)), (x) => esc(x.stage), (x) => esc(x.version), (x) => esc(x.source), (x) => esc(x.runtime), (x) => esc(x.detail), (x) => (x.test ? "test" : "")])}</table>
<p class="m"><a href="/api/admin/install-funnel">JSON</a></p>
</body></html>`;
}
