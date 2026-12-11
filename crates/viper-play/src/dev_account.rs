//! The Mod Marketplace developer account behind the launcher's "My Mods" tab.
//!
//! The marketplace hands out a developer token (`vpr_` + 64 hex) on a developer's first upload. It
//! is kept in the Windows Credential Manager (generic credential `VIper/marketplace-developer`),
//! which encrypts it for the signed-in Windows user: it is not in the VIper folder, so it is not
//! copied or shared with the game, and survives reinstalling VIper. To use it on another PC, show it
//! in My Mods and paste it there.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::Value;

/// The marketplace's developer API.
pub const API: &str = "https://viper-mods.com/api/dev";
const TARGET: &str = "VIper/marketplace-developer";

/// Whether `t` looks like a developer token.
pub fn is_token(t: &str) -> bool {
    t.len() == 68 && t.starts_with("vpr_") && t[4..].bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The saved token, if any.
pub fn load_token() -> Option<String> {
    use windows_sys::Win32::Security::Credentials::{CredFree, CredReadW, CREDENTIALW, CRED_TYPE_GENERIC};
    let target = wide(TARGET);
    let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: `target` is NUL-terminated; on success `cred` is a valid allocation freed below.
    unsafe {
        if CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred) == 0 || cred.is_null() {
            return None;
        }
        let c = &*cred;
        let blob = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec();
        CredFree(cred as *const _);
        String::from_utf8(blob).ok().filter(|t| is_token(t))
    }
}

/// Saves the token for this Windows user.
pub fn save_token(token: &str) -> Result<(), String> {
    use windows_sys::Win32::Security::Credentials::{CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC};
    if !is_token(token) {
        return Err(tr!("native.devAccount.notToken"));
    }
    let mut target = wide(TARGET);
    let mut user = wide("developer");
    let mut blob = token.as_bytes().to_vec();
    // SAFETY: every pointer refers to a live buffer for the duration of the call.
    let ok = unsafe {
        let mut cred: CREDENTIALW = std::mem::zeroed();
        cred.Type = CRED_TYPE_GENERIC;
        cred.TargetName = target.as_mut_ptr();
        cred.UserName = user.as_mut_ptr();
        cred.CredentialBlobSize = blob.len() as u32;
        cred.CredentialBlob = blob.as_mut_ptr();
        cred.Persist = CRED_PERSIST_LOCAL_MACHINE;
        CredWriteW(&cred, 0)
    };
    if ok == 0 {
        return Err(tr!("native.devAccount.saveFailed", error = std::io::Error::last_os_error()));
    }
    Ok(())
}

/// Forgets the saved token.
pub fn clear_token() {
    use windows_sys::Win32::Security::Credentials::{CredDeleteW, CRED_TYPE_GENERIC};
    let target = wide(TARGET);
    // SAFETY: `target` is NUL-terminated.
    unsafe {
        CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0);
    }
}

/// `s` as one URL path segment.
pub fn url_component(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// A field of a multipart request.
pub enum Field {
    Text(&'static str, String),
    File(&'static str, PathBuf),
}

/// Calls the marketplace with the token. `form` makes it a multipart POST (or `method`, if given).
/// Returns the JSON reply, or the server's message as the error.
pub fn call(method: &str, url: &str, token: &str, form: &[Field]) -> Result<Value, String> {
    let mut cmd = Command::new("curl");
    #[cfg(windows)]
    cmd.arg("--ssl-revoke-best-effort");
    cmd.args(["-sS", "--proto", "=https", "--tlsv1.2", "--connect-timeout", "15", "--max-time", "300"])
        .args(["-X", method])
        // The header comes from stdin, so the token is never on a command line.
        .args(["-H", "@-"])
        .args(["-w", "\n%{http_code}"]);
    for f in form {
        match f {
            // --form-string: a value starting with @ or < is sent as is, never read as a file.
            Field::Text(k, v) => cmd.args(["--form-string", &format!("{k}={v}")]),
            Field::File(k, p) => {
                if !p.is_file() {
                    return Err(tr!("native.devAccount.fileNotFound", path = p.display()));
                }
                cmd.args(["-F", &format!("{k}=@{}", p.display())])
            }
        };
    }
    cmd.arg("--").arg(url).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| tr!("native.devAccount.curlFailed", error = e))?;
    if let Some(mut stdin) = child.stdin.take() {
        if !token.is_empty() {
            let _ = writeln!(stdin, "Authorization: Bearer {token}");
        }
    }
    let out = child.wait_with_output().map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        return Err(tr!("native.devAccount.unreachable", error = String::from_utf8_lossy(&out.stderr).trim()));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let (body, code) = text.rsplit_once('\n').unwrap_or((&text, "0"));
    let status: u16 = code.trim().parse().unwrap_or(0);
    let v: Value = serde_json::from_str(body).map_err(|_| tr!("native.devAccount.unexpectedReply", status = status))?;
    if (200..300).contains(&status) {
        return Ok(v);
    }
    let msg = v.get("message").or_else(|| v.get("error")).and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| tr!("native.devAccount.requestFailed"));
    // "unauthorized: " stays English: the UI matches on it.
    Err(if status == 401 { format!("unauthorized: {msg}") } else { msg })
}

#[cfg(test)]
mod tests {
    use super::is_token;

    #[test]
    fn token_shape() {
        assert!(is_token(&format!("vpr_{}", "0a".repeat(32))));
        assert!(!is_token(&format!("vpr_{}", "0A".repeat(32))));
        assert!(!is_token("vpr_123"));
        assert!(!is_token(&format!("xyz_{}", "0a".repeat(32))));
    }
}
