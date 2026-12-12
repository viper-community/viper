// Server-side check of the /admin credentials, the same ones the admin panel issues: the
// `viper_admin_session` cookie (HMAC-SHA256 of "session:<exp>.<nonce>" under ADMIN_PASSWORD) or
// `Authorization: Bearer <ADMIN_PASSWORD>`. The ops token does not open telemetry.

import crypto from "node:crypto";

const SESSION_COOKIE = "viper_admin_session";

function hmacHex(secret, msg) {
  return crypto.createHmac("sha256", secret).update(msg).digest("hex");
}

function sameHex(a, b) {
  const x = Buffer.from(String(a));
  const y = Buffer.from(String(b));
  return x.length === y.length && crypto.timingSafeEqual(x, y);
}

function cookie(request, name) {
  for (const part of (request.headers.get("Cookie") || "").split(";")) {
    const i = part.indexOf("=");
    if (i !== -1 && part.slice(0, i).trim() === name) return decodeURIComponent(part.slice(i + 1).trim());
  }
  return "";
}

export function isAdmin(request, secret) {
  if (!secret) return false;
  const auth = request.headers.get("Authorization") || "";
  if (auth.startsWith("Bearer ")) {
    const token = auth.slice(7).trim();
    if (token && sameHex(hmacHex(secret, `pw:${token}`), hmacHex(secret, `pw:${secret}`))) return true;
  }
  const c = cookie(request, SESSION_COOKIE);
  const parts = c.split(".");
  if (parts.length !== 3) return false;
  const [exp, nonce, sig] = parts;
  if (!(Number(exp) >= Math.floor(Date.now() / 1000)) || !nonce || !sig) return false;
  return sameHex(sig, hmacHex(secret, `session:${exp}.${nonce}`));
}
