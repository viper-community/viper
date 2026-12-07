// Builds the per-worker `env` objects from a dotenv-style secrets file.
// The file lives next to the app on the server (never in git):
//   DOMAIN=viper-mods.com
//   DATA_DIR=/home/<user>/viper-data
//   ADMIN_PASSWORD=...
//   DISCORD_WEBHOOK_URL=...
//   (optional) DISCORD_BOT_TOKEN, DISCORD_CHANNEL_ID, DISCORD_THREAD_ID,
//              MODERATOR_ROLE_ID, BOT_AVATAR_URL, ADMIN_TOKEN
//   (optional) ADMIN_OPS_TOKEN  agent bearer token for the admin ops API only (>= 32 chars)

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { SqliteKV } from "./runtime.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));

function parseDotenv(text) {
  const out = {};
  for (const line of text.split(/\r?\n/)) {
    const m = line.match(/^\s*([A-Z0-9_]+)\s*=\s*(.*)\s*$/);
    if (!m) continue;
    let v = m[2];
    if ((v.startsWith('"') && v.endsWith('"')) || (v.startsWith("'") && v.endsWith("'"))) v = v.slice(1, -1);
    out[m[1]] = v;
  }
  return out;
}

export function loadEnv() {
  const file = process.env.VIPER_ENV_FILE || path.join(HERE, ".env");
  const vars = { ...(fs.existsSync(file) ? parseDotenv(fs.readFileSync(file, "utf8")) : {}) };
  for (const [k, v] of Object.entries(process.env)) if (/^(DOMAIN|DATA_DIR|ADMIN_|DISCORD_|MODERATOR_|BOT_)/.test(k)) vars[k] = v;

  const domain = vars.DOMAIN || "viper-mods.com";
  const dataDir = vars.DATA_DIR || path.join(HERE, "data");
  fs.mkdirSync(dataDir, { recursive: true });
  const kv = new SqliteKV(path.join(dataDir, "marketplace.sqlite"));
  const site = `https://${domain}`;

  const pick = (keys) => Object.fromEntries(keys.filter((k) => vars[k]).map((k) => [k, vars[k]]));
  return {
    domain,
    kv,
    base: {},
    marketplace: { MARKETPLACE: kv, ...pick(["ADMIN_PASSWORD", "ADMIN_OPS_TOKEN"]) },
    bot: {
      MARKETPLACE: kv,
      MARKETPLACE_URL: site,
      SUGGESTIONS_URL: `${site}/suggestions.json`,
      BOT_USERNAME: vars.BOT_USERNAME || "VIper Mod Suggestions",
      ...pick([
        "ADMIN_TOKEN",
        "BOT_AVATAR_URL",
        "DISCORD_BOT_TOKEN",
        "DISCORD_CHANNEL_ID",
        "DISCORD_THREAD_ID",
        "DISCORD_WEBHOOK_URL",
        "MODERATOR_ROLE_ID",
      ]),
    },
  };
}
