// Scheduled jobs, run by cron on the host:
//   * * * * *   cd ~/viper-hosting && node cron.mjs          >> ~/logs/viper-cron.log 2>&1
//   */3 * * * * cd ~/viper-hosting && node cron.mjs mod-ci   >> ~/logs/viper-mod-ci.log 2>&1
// `node cron.mjs` runs the suggestions bot's scheduled handler once. `mod-ci` publishes mod
// releases built and attested by GitHub Actions (docs/mod-repos.md); `mod-ci-check` only
// reports on the live catalog and store index.
// By hand:
//   node cron.mjs mod-retire '<json>' [--dry-run]   retire mods merged into another one;
//       <json> (or @file.json) = [{"id":"partner-slap","replacedBy":"partner-loot",
//       "reason":"...","keys":{"old_action":"new_action"}}]
//   node cron.mjs mod-unretire <id>                 undo a retirement (the mod is not listed again)
//   node cron.mjs mod-sync-meta <id> [<commit>]      name/description/license/thumbnail from the
//       mod repo's viper-mod.toml, without a new version
import "./runtime.mjs";
import { loadEnv } from "./env.mjs";

const env = loadEnv();
const mode = process.argv[2] || "bot";

if (["mod-retire", "mod-unretire", "mod-sync-meta"].includes(mode)) {
  const ci = await import("./workers/marketplace/mod_ci.js");
  const { readFileSync } = await import("node:fs");
  const menv = { ...env.marketplace };
  const args = process.argv.slice(3).filter((a) => a !== "--dry-run");
  let out;
  try {
    if (mode === "mod-retire") {
      const raw = args[0]?.startsWith("@") ? readFileSync(args[0].slice(1), "utf8") : args[0];
      out = await ci.retireMods(menv, JSON.parse(raw || "[]"), { dryRun: process.argv.includes("--dry-run"), actor: "cli" });
    } else if (mode === "mod-unretire") {
      out = await ci.unretireMod(menv, args[0]);
    } else {
      out = await ci.syncMeta(menv, args[0], { ref: args[1] });
    }
  } catch (e) {
    console.error(`${mode}: ${e.message}`);
    process.exit(1);
  }
  console.log(JSON.stringify(out, null, 2));
  if (out?.verifyErrors?.length) process.exit(2);
} else if (mode === "mod-ci" || mode === "mod-ci-check") {
  const ci = await import("./workers/marketplace/mod_ci.js");
  const menv = { ...env.marketplace, DISCORD_WEBHOOK_URL: env.bot.DISCORD_WEBHOOK_URL };
  const out = mode === "mod-ci" ? await ci.runModCi(menv) : await ci.checkLive(menv);
  const quiet = mode === "mod-ci" && Object.values(out).every((r) => r?.status === "unchanged" || typeof r === "string");
  if (!quiet) console.log(new Date().toISOString(), JSON.stringify(out));
} else {
  const { default: bot } = await import("./workers/discord-bot/worker.js");
  const pending = [];
  await bot.scheduled({ cron: "* * * * *", scheduledTime: Date.now() }, env.bot, {
    waitUntil: (p) => pending.push(p),
    passThroughOnException() {},
  });
  await Promise.allSettled(pending);
}
