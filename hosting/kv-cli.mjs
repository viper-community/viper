// Server-side KV tool (runs next to server.mjs, same SQLite store).
//   node kv-cli.mjs put <key>   < file      (stdin is the value)
//   node kv-cli.mjs put-if <key> <guard-key> <sha256> < file
//                                            put only while <guard-key> still holds bytes with
//                                            that SHA-256 (one transaction); exit 3 otherwise
//   node kv-cli.mjs get <key>   > file
//   node kv-cli.mjs delete <key>
//   node kv-cli.mjs list [prefix]
import { createHash } from "node:crypto";
import { loadEnv } from "./env.mjs";

const [cmd, key, guardKey, guardSha] = process.argv.slice(2);
const { kv } = loadEnv();
const readStdin = async () => {
  const parts = [];
  for await (const c of process.stdin) parts.push(c);
  return Buffer.concat(parts);
};
if (cmd === "put" && key) {
  const buf = await readStdin();
  await kv.put(key, buf);
  console.log(`put ${key} (${buf.length} bytes)`);
} else if (cmd === "put-if" && key && guardKey && /^[0-9a-f]{64}$/.test(guardSha || "")) {
  const buf = await readStdin();
  const db = kv.db;
  db.exec("BEGIN IMMEDIATE");
  try {
    const row = db.prepare("SELECT value FROM kv WHERE key = ?").get(guardKey);
    const have = row ? createHash("sha256").update(Buffer.from(row.value)).digest("hex") : "";
    if (have !== guardSha) {
      db.exec("ROLLBACK");
      console.error(`put-if: ${guardKey} changed; ${key} not written`);
      process.exit(3);
    }
    db.prepare(
      "INSERT INTO kv (key, value, expires) VALUES (?, ?, NULL) ON CONFLICT(key) DO UPDATE SET value = excluded.value, expires = NULL"
    ).run(key, buf);
    db.exec("COMMIT");
  } catch (e) {
    try {
      db.exec("ROLLBACK");
    } catch {}
    throw e;
  }
  console.log(`put ${key} (${buf.length} bytes)`);
} else if (cmd === "get" && key) {
  const v = await kv.get(key, "arrayBuffer");
  if (v == null) process.exit(2);
  process.stdout.write(Buffer.from(v));
} else if (cmd === "delete" && key) {
  await kv.delete(key);
} else if (cmd === "list") {
  let cursor;
  do {
    const r = await kv.list({ prefix: key || "", cursor });
    for (const k of r.keys) console.log(k.name);
    cursor = r.cursor;
  } while (cursor);
} else {
  console.error("usage: kv-cli.mjs put|get|delete <key> | put-if <key> <guard-key> <sha256> | list [prefix]");
  process.exit(1);
}
