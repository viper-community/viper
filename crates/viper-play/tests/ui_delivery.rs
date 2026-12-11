//! The launcher page must reach WebView2 in a way that works whatever its size.
//!
//! 0.2.26-beta.3 handed its 2.2 MB page to WebView2 inline (wry's `with_html`, which is
//! NavigateToString and refuses more than 2 MB): players got a blank window. The page now loads
//! from the `viper://` protocol; these checks keep it that way and keep the bundle's growth visible.

use std::path::Path;

/// Above this the page still works (it isn't inline), but the growth deserves a look.
const WARN_BYTES: u64 = 1_500_000;
/// Above this something is wrong with the bundle (a stray asset, a duplicated table).
const FAIL_BYTES: u64 = 6 * 1024 * 1024;

fn sources() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "rs") {
            out.push((p.display().to_string(), std::fs::read_to_string(&p).unwrap()));
        }
    }
    assert!(!out.is_empty(), "no sources in {}", dir.display());
    out
}

#[test]
fn the_launcher_page_is_never_handed_to_webview2_inline() {
    let mut found = Vec::new();
    for (path, text) in sources() {
        for (i, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if code.contains(".with_html(") || code.contains("load_html(") {
                found.push(format!("{path}:{}: {}", i + 1, line.trim()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "the launcher page must load from viper:// (with_custom_protocol + with_url), never inline (NavigateToString refuses > 2 MB = a blank window):\n{}",
        found.join("\n")
    );
}

#[test]
fn the_page_loads_through_the_viper_protocol() {
    let ui = sources().into_iter().find(|(p, _)| p.ends_with("ui.rs")).expect("ui.rs").1;
    assert!(ui.contains(".with_custom_protocol(\"viper\""), "ui.rs no longer registers the viper:// protocol");
    assert!(ui.contains(".with_url(UI_URL)"), "ui.rs no longer navigates to UI_URL");
    assert!(ui.contains("const UI_URL: &str = \"viper://localhost/\""));
}

#[test]
fn the_page_bundle_stays_within_budget() {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/dist/index.html");
    let size = std::fs::metadata(&page).unwrap().len();
    if size > WARN_BYTES {
        eprintln!(
            "\n!!! launcher page bundle is {size} bytes ({:.2} MB): above the {WARN_BYTES}-byte warning line. \
             It still loads (viper://), but check what grew.\n",
            size as f64 / 1_048_576.0
        );
    }
    assert!(size <= FAIL_BYTES, "launcher page bundle is {size} bytes, over the {FAIL_BYTES}-byte budget");
}
