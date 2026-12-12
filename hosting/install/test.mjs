// node --test hosting/install/test.mjs

import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import "../runtime.mjs";
import { COOKIE, FunnelStore, TEST_ID, createInstallFunnel, pollGithub, validateEvent, zipVersionOf } from "./funnel.mjs";

const ADMIN_PW = "test-admin-password-0123456789";
const EXE = "https://viper-mods.com/releases/0.2.25/viper.exe";
const ZIP = "https://github.com/viper-community/viper/releases/download/v0.2.26/VIper-0.2.26-install.zip";
const ID = "ab".repeat(16);
const UA = { "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64)" };

function setup({ zipUrl = "", share, random } = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "funnel-"));
  const kvData = new Map(zipUrl ? [["install/zip_url", zipUrl]] : []);
  const f = createInstallFunnel(
    { DATA_DIR: dir, ADMIN_PASSWORD: ADMIN_PW, ...(share !== undefined ? { ZIP_SHARE: share } : {}) },
    {
      kv: { get: async (k) => kvData.get(k) ?? null },
      exeRedirect: async () => new Response(null, { status: 302, headers: { Location: EXE } }),
      random,
    }
  );
  return { f, dir, kvData };
}

const get = (f, p, headers = {}) => f.fetch(new Request(`https://viper-mods.com${p}`, { headers: { ...UA, ...headers } }));
const post = (f, body, ip = "203.0.113.7") =>
  f.fetch(
    new Request("https://viper-mods.com/api/install/event", {
      method: "POST",
      headers: { "Content-Type": "application/json", "CF-Connecting-IP": ip },
      body: typeof body === "string" ? body : JSON.stringify(body),
    })
  );
const ev = (stage, extra = {}) => ({ v: 1, install_id: ID, source: "zip-v1", stage, version: "0.2.26", runtime: "", detail: "", ...extra });
const cookieOf = (res) => (res.headers.getSetCookie()[0] || "").split(";")[0];

test("zip version from URL or asset name", () => {
  assert.equal(zipVersionOf(ZIP), "0.2.26");
  assert.equal(zipVersionOf("VIper-0.2.27-beta.1-install.zip"), "0.2.27-beta.1");
  assert.equal(zipVersionOf(EXE), "");
});

test("new visitor gets a cohort by ZIP_SHARE; returning visitor keeps it", async () => {
  const { f } = setup({ zipUrl: ZIP, random: () => 0.3 });
  let r = await get(f, "/download");
  assert.equal(r.status, 302);
  assert.equal(r.headers.get("Location"), ZIP);
  assert.equal(cookieOf(r), `${COOKIE}=zip`);
  assert.match(r.headers.getSetCookie()[0], /Max-Age=7776000/);
  // Same random would give zip; an exe cookie keeps exe.
  r = await get(f, "/download", { Cookie: `${COOKIE}=exe` });
  assert.equal(r.headers.get("Location"), EXE);
  assert.equal(r.headers.getSetCookie().length, 0);
  const hi = setup({ zipUrl: ZIP, random: () => 0.7 });
  r = await get(hi.f, "/download");
  assert.equal(cookieOf(r), `${COOKIE}=exe`);
  assert.equal(r.headers.get("Location"), EXE);
  r = await get(hi.f, "/download", { Cookie: `${COOKIE}=zip` });
  assert.equal(r.headers.get("Location"), ZIP);
});

test("ZIP_SHARE=1 serves the zip on every route, whatever the cookie", async () => {
  const { f } = setup({ zipUrl: ZIP, share: "1" });
  for (const [p, cookie] of [["/download", ""], ["/download", "viper_dl=exe"], ["/download/exe", ""], ["/download/exe", "viper_dl=exe"]]) {
    const r = await get(f, p, cookie ? { Cookie: cookie } : {});
    assert.equal(r.status, 302, `${p} ${cookie}`);
    assert.equal(r.headers.get("Location"), ZIP, `${p} ${cookie}`);
  }
});

test("ZIP_SHARE default 0.5, clamped, 0 and 1", () => {
  assert.equal(setup().f.zipShare, 0.5);
  assert.equal(setup({ share: "0" }).f.zipShare, 0);
  assert.equal(setup({ share: "1" }).f.zipShare, 1);
  assert.equal(setup({ share: "7" }).f.zipShare, 1);
  assert.equal(setup({ share: "junk" }).f.zipShare, 0.5);
});

test("zip cohort falls back to the exe while install/zip_url is empty", async () => {
  const { f, kvData } = setup({ random: () => 0 });
  let r = await get(f, "/download");
  assert.equal(r.headers.get("Location"), EXE);
  assert.equal(cookieOf(r), `${COOKIE}=zip`, "cohort kept for when the zip is published");
  r = await get(f, "/download/zip");
  assert.equal(r.headers.get("Location"), EXE);
  kvData.set("install/zip_url", "not a url");
  r = await get(f, "/download", { Cookie: `${COOKIE}=zip` });
  assert.equal(r.headers.get("Location"), EXE);
  kvData.set("install/zip_url", ZIP + "\n");
  r = await get(f, "/download", { Cookie: `${COOKIE}=zip` });
  assert.equal(r.headers.get("Location"), ZIP);
  const rep = f.store().report();
  const none = rep.rows.find((x) => x.zip_version === "");
  assert.equal(none.downloads.zip_cohort_got_exe, 2);
  assert.equal(none.downloads.explicit_exe, 1);
  assert.equal(rep.rows.find((x) => x.zip_version === "0.2.26").downloads.cohort_zip, 1);
});

test("explicit routes, hit recording, no IP, bots apart, HEAD not recorded", async () => {
  const { f } = setup({ zipUrl: ZIP, random: () => 0 });
  let r = await get(f, "/download/exe?src=readme", { Referer: "https://www.reddit.com/r/x", "CF-Connecting-IP": "198.51.100.1" });
  assert.equal(r.headers.get("Location"), EXE);
  assert.equal(r.headers.getSetCookie().length, 0, "explicit choice sets no cohort");
  r = await get(f, "/download/zip");
  assert.equal(r.headers.get("Location"), ZIP);
  await get(f, "/download", { "User-Agent": "Discordbot/2.0" });
  await f.fetch(new Request("https://viper-mods.com/download", { method: "HEAD", headers: UA }));
  const hits = f.store().db.prepare("SELECT * FROM hits ORDER BY id").all();
  assert.equal(hits.length, 3);
  assert.equal(hits[0].served, "exe");
  assert.equal(hits[0].explicit, 1);
  assert.equal(hits[0].ref_host, "www.reddit.com");
  assert.equal(hits[0].src, "readme");
  assert.equal(hits[1].zip_version, "0.2.26");
  assert.equal(hits[2].bot, 1);
  const dump = JSON.stringify(f.store().db.prepare("SELECT * FROM hits").all());
  assert.ok(!dump.includes("198.51.100.1"));
  assert.equal((await f.fetch(new Request("https://viper-mods.com/download", { method: "POST" }))).status, 405);
});

test("event validation", () => {
  assert.equal(typeof validateEvent(ev("bat_open")), "object");
  assert.equal(typeof validateEvent({ v: 1, install_id: ID, source: "zip-v1", stage: "bat_open" }), "object", "optional fields");
  assert.equal(validateEvent(ev("bat_open", { v: 2 })), "v");
  assert.equal(validateEvent(ev("bat_open", { install_id: "AB".repeat(16) })), "install_id");
  assert.equal(validateEvent(ev("bat_open", { install_id: "ab" })), "install_id");
  assert.equal(validateEvent(ev("nope")), "stage");
  assert.equal(validateEvent(ev("bat_open", { source: "" })), "source");
  assert.equal(validateEvent(ev("bat_open", { source: "Zip v1" })), "source");
  assert.equal(validateEvent(ev("bat_open", { version: "x".repeat(41) })), "version");
  assert.equal(validateEvent(ev("bat_open", { runtime: "x".repeat(41) })), "runtime");
  assert.equal(typeof validateEvent(ev("bat_fail", { detail: "é".repeat(200) })), "object");
  assert.equal(validateEvent(ev("bat_fail", { detail: "x".repeat(201) })), "detail");
  assert.equal(validateEvent(ev("bat_fail", { detail: "a\nb" })), "detail");
  assert.equal(validateEvent(ev("bat_fail", { detail: 5 })), "detail");
  assert.equal(validateEvent([]), "body");
  for (const how of ["auto", "picker", "folder", "saved", "running"]) assert.equal(typeof validateEvent(ev("game_found", { detail: how })), "object", how);
  assert.equal(validateEvent(ev("game_found", { detail: "" })), "detail");
  assert.equal(validateEvent(ev("game_found", { detail: "D:\\x.exe" })), "detail");
  for (const d of ["need_game_exe", "choose_runtime", "download_runtime:42/150", "download_runtime:0/0", "patch", "start_game", "idle_ready"])
    assert.equal(typeof validateEvent(ev("launcher_exit", { detail: d })), "object", d);
  for (const d of ["", "after_game", "Need Game", "patch:", "download_runtime:4 2/150", "x".repeat(41), "has space"])
    assert.equal(validateEvent(ev("launcher_exit", { detail: d })), "detail", d);
});

test("events: 204, duplicates 204 once stored, 400 malformed, per-install stage first-seen", async () => {
  const { f } = setup();
  assert.equal((await post(f, ev("bat_open"))).status, 204);
  assert.equal((await post(f, ev("bat_open"))).status, 204);
  assert.equal((await post(f, "{nope")).status, 400);
  assert.equal((await post(f, ev("bogus"))).status, 400);
  assert.equal((await post(f, "x".repeat(5000))).status, 400);
  assert.equal((await post(f, ev("bat_step", { detail: "download" }))).status, 204);
  assert.equal((await post(f, ev("bat_step", { detail: "extract" }))).status, 204);
  const s = f.store();
  assert.equal(Number(s.db.prepare("SELECT COUNT(*) AS n FROM events").get().n), 3);
  assert.equal(Number(s.db.prepare("SELECT COUNT(*) AS n FROM install_stages").get().n), 2);
  const row = s.db.prepare("SELECT * FROM installs").get();
  assert.equal(row.zip_version, "0.2.26");
  assert.equal(row.source, "zip-v1");
  const r = await f.fetch(new Request("https://viper-mods.com/api/install/event"));
  assert.equal(r.status, 405);
  const h = await get(f, "/api/install/health");
  assert.equal(h.status, 200);
  assert.equal(await h.text(), "ok\n");
});

test("events: rate limited per address in memory", async () => {
  const { f } = setup();
  let limited = 0;
  for (let i = 0; i < 70; i++) {
    const r = await post(f, ev("bat_step", { detail: `s${i}` }), "203.0.113.9");
    if (r.status === 429) {
      limited++;
      assert.ok(Number(r.headers.get("Retry-After")) >= 1);
    }
  }
  assert.equal(limited, 10);
  assert.equal((await post(f, ev("bat_open"), "203.0.113.10")).status, 204, "another address is not limited");
});

test("funnel aggregation per day and zip version, test id kept apart", async () => {
  const { f } = setup({ zipUrl: ZIP, random: () => 0 });
  for (let i = 0; i < 4; i++) await get(f, "/download");
  const ids = ["01", "02", "03"].map((x) => x.repeat(16));
  const stages = [
    ["bat_open", "bat_done", "launcher_start", "game_start", "in_world"],
    ["bat_open", "bat_done", "launcher_start"],
    ["bat_open", "bat_fail"],
  ];
  for (const [i, id] of ids.entries())
    for (const st of stages[i]) await post(f, { ...ev(st, { install_id: id, detail: st === "bat_fail" ? "extract:5" : "" }) }, `198.51.100.${i}`);
  await post(f, ev("launcher_start", { install_id: ids[0] }), "198.51.100.0"); // a second run
  await post(f, ev("bat_open", { install_id: TEST_ID }), "198.51.100.50");
  const rep = f.store().report();
  const r = rep.rows.find((x) => x.zip_version === "0.2.26");
  assert.equal(r.downloads.cohort_zip, 4);
  assert.deepEqual(r.installs, { bat_open: 3, bat_done: 2, launcher_start: 2, game_found: 0, game_start: 1, in_world: 1 });
  assert.equal(r.conversion.bat_open_per_zip_download, 75);
  assert.equal(r.conversion.bat_done_per_bat_open, 66.7);
  assert.equal(rep.failures.length, 1);
  assert.equal(rep.failures[0].detail, "extract:5");
  assert.equal(rep.totals.installs, 3, "test install not counted");
  assert.ok(rep.recent_events.some((e) => e.install_id === TEST_ID && e.test === 1));
  assert.equal(f.store().deleteTestEvents(), 1);
  assert.ok(!f.store().report().recent_events.some((e) => e.install_id === TEST_ID));
});

test("game_found in the funnel, launcher_exit broken down by step", async () => {
  const { f } = setup();
  const ids = ["11", "12", "13", "14"].map((x) => x.repeat(16));
  const send = (i, stage, detail = "") => post(f, ev(stage, { install_id: ids[i], detail }), `198.51.100.${20 + i}`);
  for (const i of [0, 1, 2, 3]) assert.equal((await send(i, "launcher_start")).status, 204);
  assert.equal((await send(0, "game_found", "auto")).status, 204);
  assert.equal((await send(0, "game_start")).status, 204);
  assert.equal((await send(1, "launcher_exit", "need_game_exe")).status, 204);
  assert.equal((await send(2, "game_found", "picker")).status, 204);
  assert.equal((await send(2, "launcher_exit", "download_runtime:40/150")).status, 204);
  assert.equal((await send(3, "launcher_exit", "download_runtime:90/150")).status, 204);
  // Install 0 ran a second time later and closed on the Play page.
  assert.equal((await send(0, "launcher_exit", "idle_ready")).status, 204);
  assert.equal((await send(3, "launcher_exit", "after_game")).status, 400);
  await post(f, ev("launcher_exit", { install_id: TEST_ID, detail: "patch" }), "198.51.100.60");
  const rep = f.store().report();
  const r = rep.rows.find((x) => x.zip_version === "0.2.26");
  assert.equal(r.installs.launcher_start, 4);
  assert.equal(r.installs.game_found, 2);
  assert.equal(r.conversion.game_found_per_launcher_start, 50);
  const by = Object.fromEntries(rep.launcher_exits.map((x) => [x.step, x]));
  assert.deepEqual(Object.keys(by).sort(), ["download_runtime", "idle_ready", "need_game_exe"]);
  assert.equal(by.download_runtime.installs, 2);
  assert.equal(by.download_runtime.installs_never_started_game, 2);
  assert.equal(by.idle_ready.installs, 1);
  assert.equal(by.idle_ready.installs_never_started_game, 0);
  assert.equal(rep.launcher_exit_details.length, 2);
  assert.deepEqual(rep.game_found.map((x) => x.how).sort(), ["auto", "picker"]);
  const html = await (await get(f, "/admin/install-funnel", { Authorization: `Bearer ${ADMIN_PW}` })).text();
  assert.match(html, /<th>game_found<\/th>/);
  assert.match(html, /download_runtime:40\/150/);
  assert.match(html, /need_game_exe/);
});

test("GitHub poll: per-day counts, daily delta in the report", async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "funnel-gh-"));
  const s = new FunnelStore(dir);
  const fake = (count) => async (u) => {
    assert.match(u, /api\.github\.com\/repos\/viper-community\/viper\/releases/);
    return new Response(
      JSON.stringify([{ tag_name: "v0.2.26", assets: [{ name: "VIper-0.2.26-install.zip", download_count: count }, { name: "viper.exe", download_count: 999 }] }])
    );
  };
  const day1 = Date.parse("2026-12-10T12:00:00Z");
  await pollGithub(s, { fetchFn: fake(10), now: day1 });
  await pollGithub(s, { fetchFn: fake(14), now: day1 + 3600_000 });
  await pollGithub(s, { fetchFn: fake(30), now: day1 + 86_400_000 });
  const rep = s.report({ now: day1 + 86_400_000 });
  assert.equal(rep.rows.find((x) => x.day === "2026-12-10").downloads.github, 14);
  assert.equal(rep.rows.find((x) => x.day === "2026-12-11").downloads.github, 16);
  assert.deepEqual(rep.github.totals, { "VIper-0.2.26-install.zip": 30 });
  await assert.rejects(pollGithub(s, { fetchFn: async () => new Response("", { status: 403 }) }));
  assert.equal(s.report().github.last_poll.ok, 0);
});

test("admin: nothing before auth", async () => {
  const { f } = setup();
  for (const p of ["/api/admin/install-funnel", "/api/admin/install-funnel/x"]) {
    const r = await get(f, p);
    assert.equal(r.status, 401);
    assert.equal(await r.text(), "");
    const w = await get(f, p, { Authorization: "Bearer wrong" });
    assert.equal(w.status, 401);
    assert.equal(await w.text(), "");
  }
  const page = await get(f, "/admin/install-funnel");
  assert.equal(page.status, 404);
  assert.equal(await page.text(), "");
  const ok = await get(f, "/api/admin/install-funnel", { Authorization: `Bearer ${ADMIN_PW}` });
  assert.equal(ok.status, 200);
  assert.ok(Array.isArray((await ok.json()).rows));
  const html = await get(f, "/admin/install-funnel", { Authorization: `Bearer ${ADMIN_PW}` });
  assert.equal(html.status, 200);
  assert.match(await html.text(), /Install funnel/);
});
