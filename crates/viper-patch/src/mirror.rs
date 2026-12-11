//! Falling back to mirrors when a host can't be reached. Some internet providers break the TLS
//! handshake with `viper-mods.com` (curl then fails with `(35) schannel: ... SEC_E_INVALID_TOKEN`)
//! while GitLab, GitHub and Codeberg still work. Everything the launcher fetches is checked against
//! a signature or a signed SHA-256, never against where it came from, so the same file from a
//! mirror is checked exactly as from the first address.
//!
//! The rule ([`falls_back`]): a connection or TLS failure tries the mirrors; an answer from the
//! server (a 404, a file that fails its check, a refused signature) does not, because the host was
//! reached and said what it had.

/// The GitLab project the release assets and generic packages live in (`viper-mods-group/viper`).
pub const GITLAB_PROJECT_ID: u32 = 89595135;

/// curl exit codes for a connection that broke before the server answered: name resolution (5, 6),
/// connect (7), HTTP/2 framing (16, 92), partial or empty transfers (18, 52, 55, 56), timeouts (28)
/// and every TLS failure (35, 58, 59, 60, 77, 80, 90, 91, 97 ...). (35) is the one a provider that
/// resets the handshake causes; (60) is a provider's block page with its own certificate.
const TRANSPORT_CODES: &[u32] = &[5, 6, 7, 16, 18, 28, 35, 52, 53, 54, 55, 56, 58, 59, 60, 64, 66, 77, 80, 83, 90, 91, 92, 95, 97];

/// The curl exit code in a download error (`... curl: (35) schannel: ...`), the last one when curl
/// retried.
pub fn curl_code(err: &str) -> Option<u32> {
    let at = err.rfind("curl: (")? + "curl: (".len();
    let rest = &err[at..];
    let end = rest.find(')')?;
    rest[..end].parse().ok()
}

/// Whether download error `err` means the connection was blocked, reset or never made (rather than
/// an answer from the server).
pub fn is_blocked(err: &str) -> bool {
    curl_code(err).is_some_and(|c| TRANSPORT_CODES.contains(&c))
        // 451 Unavailable For Legal Reasons: a block page that did come through.
        || err.contains("returned error: 451")
}

/// Whether the mirrors are tried after the first address failed with `err`.
pub fn falls_back(err: &str) -> bool {
    is_blocked(err)
}

/// The host of `url` (`viper-mods.com` for `https://viper-mods.com/mods.json`).
pub fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    let authority = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    authority.split(':').next().unwrap_or(authority)
}

/// The curl part of `err` (from `curl: (` on), or all of it.
fn detail(err: &str) -> &str {
    err.rfind("curl: (").map_or(err, |i| err[i..].trim())
}

/// What the player is told when `url` failed with the blocked-connection error `err` and the
/// mirrors failed with `mirror_errs` (empty: there is no mirror for it).
pub fn blocked_message(url: &str, err: &str, mirror_errs: &[String]) -> String {
    let host = host(url);
    let mut msg = format!(
        "the connection to {host} was blocked or reset ({}); your internet provider, a firewall or \
         antivirus may be interfering with {host} (a VPN usually gets around it)",
        detail(err)
    );
    if mirror_errs.is_empty() {
        msg.push_str("; there is no mirror for this file yet");
    } else {
        let n = mirror_errs.len();
        let shown: Vec<&str> = mirror_errs.iter().map(|e| detail(e)).collect();
        msg.push_str(&format!(
            "; the launcher tried {n} mirror{} too: {}",
            if n == 1 { "" } else { "s" },
            shown.join("; ")
        ));
    }
    msg
}

/// [`blocked_message`] with no mirrors when `err` is a blocked connection, else `err` unchanged.
pub fn explain(url: &str, err: String) -> String {
    if is_blocked(&err) {
        blocked_message(url, &err, &[])
    } else {
        err
    }
}

/// Fetches through `get` from `primary`, then, when that fails in a way `falls_back` accepts, from
/// each of `mirrors` in turn (skipping `primary` again). Returns the first success. `get` does all
/// the checking, so a mirror's file is checked exactly as the primary's.
pub fn first_of<T>(
    primary: &str,
    mirrors: &[String],
    falls_back: impl Fn(&str) -> bool,
    mut get: impl FnMut(&str) -> Result<T, String>,
) -> Result<T, String> {
    let first = match get(primary) {
        Ok(v) => return Ok(v),
        Err(e) => e,
    };
    if !falls_back(&first) {
        return Err(first);
    }
    let mut errs = Vec::new();
    for m in mirrors.iter().filter(|m| m.as_str() != primary) {
        match get(m) {
            Ok(v) => return Ok(v),
            Err(e) => errs.push(e),
        }
    }
    if is_blocked(&first) {
        Err(blocked_message(primary, &first, &errs))
    } else {
        Err(first)
    }
}

/// Whether `s` can be used as one segment of a mirror URL as it is.
fn plain_segment(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+'))
}

/// Mirrors of a mod file (a DLL or an asset) with SHA-256 `sha256`, named `name` (only its last
/// path part counts): GitLab's generic package registry, addressed by content as
/// `packages/generic/viper-mods/<sha256>/<name>`, so a mod republished in place never collides.
/// Empty when the name or hash can't form such a URL.
pub fn mod_file_mirrors(name: &str, sha256: &str) -> Vec<String> {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let name = name.split(['?', '#']).next().unwrap_or(name);
    let sha = sha256.to_ascii_lowercase();
    if !plain_segment(name) || sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Vec::new();
    }
    vec![format!(
        "https://gitlab.com/api/v4/projects/{GITLAB_PROJECT_ID}/packages/generic/viper-mods/{sha}/{name}"
    )]
}

/// Where file `name` of release `tag` (`v0.2.25`) is published: viper-mods.com, then the GitHub,
/// GitLab and Codeberg releases of the same tag.
pub fn release_file_urls(tag: &str, name: &str) -> Vec<String> {
    if !plain_segment(tag) || !plain_segment(name) {
        return Vec::new();
    }
    vec![
        format!("https://viper-mods.com/releases/{tag}/{name}"),
        format!("https://github.com/viper-community/viper/releases/download/{tag}/{name}"),
        format!("https://gitlab.com/viper-mods-group/viper/-/releases/{tag}/downloads/{name}"),
        format!("https://codeberg.org/viper-community/viper/releases/download/{tag}/{name}"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const SCHANNEL: &str = "download of https://viper-mods.com/mods.json failed: curl: (35) schannel: next InitializeSecurityContext failed: SEC_E_INVALID_TOKEN (0x80090308) - The token supplied to the function is invalid";

    #[test]
    fn blocked_connections_are_told_apart_from_answers() {
        assert_eq!(curl_code(SCHANNEL), Some(35));
        assert!(is_blocked(SCHANNEL));
        assert!(is_blocked("download of x failed: curl: (6) Could not resolve host: viper-mods.com"));
        assert!(is_blocked("download of x failed: curl: (7) Failed to connect to viper-mods.com port 443"));
        assert!(is_blocked("download of x failed: curl: (28) Connection timed out after 15001 milliseconds"));
        assert!(is_blocked("download of x failed: curl: (56) Recv failure: Connection was reset"));
        assert!(is_blocked("download of x failed: curl: (60) SSL certificate problem: unable to get local issuer certificate"));
        assert!(is_blocked("download of x failed: curl: (22) The requested URL returned error: 451"));
        // Retries: the last code counts.
        assert!(is_blocked("Warning: Problem : timeout. Will retry in 1 seconds.\ncurl: (35) schannel: failed"));

        // The server answered.
        assert!(!is_blocked("https://viper-mods.com/x.dll: not published (404)"));
        assert!(!is_blocked("download of x failed: curl: (22) The requested URL returned error: 500"));
        assert!(!is_blocked("download of x failed: curl: (63) Exceeded the maximum allowed file size"));
        assert!(!is_blocked("https://viper-mods.com/x.dll: the download is not the file that was signed (size or SHA-256 differs)"));
        assert!(!is_blocked("the signature does not match any trusted key"));
        assert!(!is_blocked("the store index is older than one already seen (serial 1 < 2); refusing it"));
        assert!(!is_blocked("x: abandoned: too slow"));
        assert!(!is_blocked("cannot run curl (not found); it comes with Windows 10 and later"));
        assert_eq!(curl_code("curl: (abc) nonsense"), None);
    }

    #[test]
    fn hosts() {
        assert_eq!(host("https://viper-mods.com/mods.json"), "viper-mods.com");
        assert_eq!(host("https://viper-mods.com"), "viper-mods.com");
        assert_eq!(host("http://127.0.0.1:8080/x?y"), "127.0.0.1");
        assert_eq!(host("https://user@gitlab.com/x"), "gitlab.com");
    }

    /// Runs [`first_of`] against `answers` (url -> result), returning the result and the urls tried.
    fn run(primary: &str, mirrors: &[&str], answers: &[(&str, Result<u32, &str>)]) -> (Result<u32, String>, Vec<String>) {
        let tried = RefCell::new(Vec::new());
        let mirrors: Vec<String> = mirrors.iter().map(|s| s.to_string()).collect();
        let r = first_of(primary, &mirrors, falls_back, |u| {
            tried.borrow_mut().push(u.to_string());
            match answers.iter().find(|(a, _)| *a == u) {
                Some((_, Ok(v))) => Ok(*v),
                Some((_, Err(e))) => Err(e.to_string()),
                None => Err(format!("{u}: not published (404)")),
            }
        });
        (r, tried.into_inner())
    }

    #[test]
    fn a_blocked_primary_tries_the_mirrors_in_order() {
        let (r, tried) = run(
            "https://viper-mods.com/a",
            &["https://m1/a", "https://m2/a", "https://m3/a"],
            &[("https://viper-mods.com/a", Err(SCHANNEL)), ("https://m1/a", Err("curl: (7) refused")), ("https://m2/a", Ok(2)), ("https://m3/a", Ok(3))],
        );
        assert_eq!(r, Ok(2));
        assert_eq!(tried, ["https://viper-mods.com/a", "https://m1/a", "https://m2/a"]);
    }

    #[test]
    fn a_working_primary_never_touches_the_mirrors() {
        let (r, tried) = run("https://viper-mods.com/a", &["https://m1/a"], &[("https://viper-mods.com/a", Ok(1))]);
        assert_eq!(r, Ok(1));
        assert_eq!(tried, ["https://viper-mods.com/a"]);
    }

    #[test]
    fn answers_from_the_primary_are_final() {
        for e in [
            "https://viper-mods.com/a: not published (404)",
            "https://viper-mods.com/a: the download is not the file that was signed (size or SHA-256 differs)",
            "the signature does not match any trusted key",
        ] {
            let (r, tried) = run("https://viper-mods.com/a", &["https://m1/a"], &[("https://viper-mods.com/a", Err(e)), ("https://m1/a", Ok(1))]);
            assert_eq!(r, Err(e.to_string()));
            assert_eq!(tried, ["https://viper-mods.com/a"], "{e}");
        }
    }

    #[test]
    fn a_mirror_failing_its_check_is_skipped_not_accepted() {
        // `get` checks: a mirror whose file fails the check is just another failed mirror.
        let (r, _) = run(
            "https://viper-mods.com/a",
            &["https://m1/a", "https://m2/a"],
            &[("https://viper-mods.com/a", Err(SCHANNEL)), ("https://m1/a", Err("the signature does not match any trusted key")), ("https://m2/a", Ok(7))],
        );
        assert_eq!(r, Ok(7));
    }

    #[test]
    fn the_primary_is_not_tried_twice() {
        let (_, tried) = run("https://viper-mods.com/a", &["https://viper-mods.com/a", "https://m1/a"], &[("https://viper-mods.com/a", Err(SCHANNEL))]);
        assert_eq!(tried, ["https://viper-mods.com/a", "https://m1/a"]);
    }

    #[test]
    fn when_everything_fails_the_player_is_told_the_connection_was_blocked() {
        let (r, _) = run(
            "https://viper-mods.com/mods.json",
            &["https://gitlab.com/a", "https://github.com/a"],
            &[("https://viper-mods.com/mods.json", Err(SCHANNEL)), ("https://gitlab.com/a", Err("curl: (7) refused"))],
        );
        let e = r.unwrap_err();
        assert!(e.contains("connection to viper-mods.com was blocked or reset"), "{e}");
        assert!(e.contains("curl: (35) schannel"), "{e}");
        assert!(e.contains("tried 2 mirrors"), "{e}");

        let none = blocked_message("https://viper-mods.com/x.dll", SCHANNEL, &[]);
        assert!(none.contains("no mirror for this file yet"), "{none}");
        assert_eq!(explain("u", "u: not published (404)".into()), "u: not published (404)");
        assert!(explain("https://viper-mods.com/x", SCHANNEL.into()).contains("blocked or reset"));
    }

    #[test]
    fn a_custom_rule_can_fall_back_on_anything() {
        let mirrors = vec!["https://m1/a".to_string()];
        let r = first_of("https://p/a", &mirrors, |_| true, |u| if u == "https://m1/a" { Ok(1) } else { Err(format!("{u}: not published (404)")) });
        assert_eq!(r, Ok(1));
    }

    #[test]
    fn mirror_urls() {
        let sha = "AB".repeat(32);
        assert_eq!(
            mod_file_mirrors("viper_trainer.dll", &sha),
            [format!("https://gitlab.com/api/v4/projects/89595135/packages/generic/viper-mods/{}/viper_trainer.dll", "ab".repeat(32))]
        );
        assert_eq!(mod_file_mirrors("models/duck.glb", &sha)[0].rsplit('/').next(), Some("duck.glb"));
        assert!(mod_file_mirrors("x.dll", "short").is_empty());
        assert!(mod_file_mirrors("..", &sha).is_empty());
        assert!(mod_file_mirrors("a b.dll", &sha).is_empty());
        let r = release_file_urls("v0.2.25", "viper.exe");
        assert_eq!(r.len(), 4);
        assert_eq!(r[0], "https://viper-mods.com/releases/v0.2.25/viper.exe");
        assert!(r.iter().all(|u| u.ends_with("/v0.2.25/viper.exe") || u.ends_with("/v0.2.25/downloads/viper.exe")));
        assert!(release_file_urls("v1/../x", "viper.exe").is_empty());
    }
}
