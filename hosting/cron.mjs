// Scheduled jobs, run by cron on the host:
//   * * * * *   cd ~/viper-hosting && node cron.mjs          >> ~/logs/viper-cron.log 2>&1
//   */3 * * * * cd ~/viper-hosting && node cron.mjs mod-ci   >> ~/logs/viper-mod-ci.log 2>&1
// `node cron.mjs` runs the suggestions bot's scheduled handler once. `mod-ci` publishes mod
// releases built and attested by GitHub Actions (docs/mod-repos.md); `mod-ci-check` only
// reports on the live catalog and store index.
import "./runtime.mjs";
import { loadEnv } from "./env.mjs";

const env = loadEnv();
const mode = process.argv[2] || "bot";

if (mode === "mod-ci" || mode === "mod-ci-check") {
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
