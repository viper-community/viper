//! Reading a runtime's log after the game stopped: what it says about frame generation and GPU
//! failures. Pure text checks, so they are tested on every system.

/// Frame generation a runtime said it turned on in its log (LARP / Vodka / CNF-Larp: `larp_gpu::dlssfg:
/// FSR frame generation: on, ...`, or its settings summary `frame_generation=2x`).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct RuntimeFrameGen {
    /// The line that said it (ANSI colours removed, trimmed).
    pub line: String,
    /// The runtime's `settings.ini` the log names (`%LOCALAPPDATA%\VIper\data\<title id>\settings.ini`
    /// when saves are shared), where its `frame_generation` key lives.
    pub settings_ini: Option<String>,
}

/// The text without ANSI escape sequences (`ESC [ ... letter`), as the runtime colours its log.
pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// Whether the text tells of the GPU failing: device removed / host GPU failure, or the
/// DXGI_ERROR_DEVICE_REMOVED / _HUNG codes.
pub fn gpu_fault(lower: &str) -> bool {
    lower.contains("device removed")
        || lower.contains("host gpu failure")
        || lower.contains("0x887a0005")
        || lower.contains("0x887a0006")
}

/// Frame generation the runtime's log says was on, if any.
pub fn runtime_frame_generation(log: &str) -> Option<RuntimeFrameGen> {
    let log = strip_ansi(log);
    let mut found: Option<RuntimeFrameGen> = None;
    let mut settings_ini = None;
    for line in log.lines() {
        let lower = line.to_ascii_lowercase();
        if settings_ini.is_none() {
            settings_ini = settings_ini_path(line);
        }
        if found.is_none() && (lower.contains("frame generation: on") || settings_frame_generation_on(&lower)) {
            found = Some(RuntimeFrameGen { line: line.trim().to_string(), settings_ini: None });
        }
    }
    found.map(|f| RuntimeFrameGen { settings_ini, ..f })
}

/// `frame_generation=<value>` in the runtime's settings summary, with a value other than off.
fn settings_frame_generation_on(lower: &str) -> bool {
    lower.match_indices("frame_generation=").any(|(i, key)| {
        let rest = &lower[i + key.len()..];
        let value: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        !value.is_empty() && !matches!(value.as_str(), "off" | "0" | "false" | "no" | "none")
    })
}

/// The Windows path ending in `settings.ini` a log line names (`C:\...\settings.ini`), if any.
fn settings_ini_path(line: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    let end = lower.find("settings.ini")? + "settings.ini".len();
    let head = &line[..end];
    // The path starts at the last drive letter (`X:\`) before it; paths may hold spaces.
    let colon = head.rfind(":\\")?;
    let start = colon.checked_sub(1)?;
    head[start..].chars().next().filter(|c| c.is_ascii_alphabetic())?;
    Some(head[start..].to_string())
}

/// What to tell the player when the GPU failed while the runtime's frame generation was on.
pub fn runtime_frame_generation_hint(fg: &RuntimeFrameGen) -> String {
    let file = fg
        .settings_ini
        .as_deref()
        .unwrap_or(r"%LOCALAPPDATA%\VIper\data\<title id>\settings.ini");
    format!(
        "The graphics card failed (\"device removed\") while the runtime's frame generation was on:\n  {}\n\
         Turn frame generation off and try again: in the runtime's settings file\n  {file}\n\
         set the frame_generation line to frame_generation = off (or turn it off in the runtime's own \
         in-game menu). Frame generation on cards or drivers that cannot keep up with it crashes the driver.",
        fg.line
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // Trimmed from a player's launcher.log (Vodka runtime, FSR frame generation from settings.ini,
    // device removed ~80 s later), ANSI colours as written.
    const PHANTOM: &str = "VIper 0.2.25 launcher log started\n\
        \u{1b}[2m2026-12-11T02:32:34.636845Z\u{1b}[0m \u{1b}[33m WARN\u{1b}[0m \u{1b}[2mlarp_hle::settings\u{1b}[0m\u{1b}[2m:\u{1b}[0m settings: D:\\Games\\VIper\\data\\7952987A\\settings.ini line 19: resolution is given at the launch (LARP_RESOLUTION), not in this file; ignored\n\
        2026-12-11T02:32:36.306987Z  INFO larp_gpu::streamline: Streamline: not set up (no C:\\GTA_6_vodka\\.viper-rt-ec8328b7f1b684c2-86cebc6035116288\\streamline\\sl.interposer.dll); no DLSS frame generation, Reflex is the driver's own, the swap chain the system's\n\
        \u{1b}[2m2026-12-11T02:32:38.896111Z\u{1b}[0m \u{1b}[32m INFO\u{1b}[0m \u{1b}[2mlarp_gpu::dlssfg\u{1b}[0m\u{1b}[2m:\u{1b}[0m FSR frame generation: on, 1 generated to each frame of the title (2x) \u{1b}[3mgenerated_each\u{1b}[0m\u{1b}[2m=\u{1b}[0m1\n\
        2026-12-11T02:33:56.078534Z  WARN larp_gpu::host: host buffers: no buffer in the card's memory that the CPU maps error=Die GPU-Geräteinstanz wurde angehalten. Verwenden Sie GetDeviceRemovedReason, um die erforderliche Aktion zu bestimmen. (0x887A0005) size=262144\n\
        larp: host GPU failure: host GPU device removed after 1 submissions sent ahead of 8 lists; no breadcrumbs\n";

    #[test]
    fn fsr_frame_generation_on_in_the_runtime_log() {
        let fg = runtime_frame_generation(PHANTOM).expect("frame generation seen");
        assert!(fg.line.contains("FSR frame generation: on, 1 generated to each frame of the title (2x)"));
        assert!(!fg.line.contains('\u{1b}'));
        assert_eq!(
            fg.settings_ini.as_deref(),
            Some(r"D:\Games\VIper\data\7952987A\settings.ini")
        );
        assert!(gpu_fault(&PHANTOM.to_ascii_lowercase()));
        let hint = runtime_frame_generation_hint(&fg);
        assert!(hint.contains(r"D:\Games\VIper\data\7952987A\settings.ini"));
        assert!(hint.contains("frame_generation = off"));
    }

    #[test]
    fn settings_summary_names_frame_generation() {
        let log = r"settings       D:\Games\LARP Community\data\7952987A\settings.ini: 5 of 114 options set: language=de, upscaler=dlss, upscaler_mode=performance, frame_generation=2x, texture_detail=1 level down";
        let fg = runtime_frame_generation(log).expect("frame generation seen");
        assert_eq!(
            fg.settings_ini.as_deref(),
            Some(r"D:\Games\LARP Community\data\7952987A\settings.ini")
        );
        assert!(runtime_frame_generation(&log.replace("frame_generation=2x", "frame_generation=off")).is_none());
    }

    #[test]
    fn frame_generation_off_or_unavailable_is_not_on() {
        let log = "INFO larp_gpu::streamline: Streamline: not set up; no DLSS frame generation\n\
            dlss           frame generation by DLSS not there: frame generation is not available\n\
            dlss           frame generation by FSR available: at most 1 generated to each frame of the title (2x)\n\
            INFO larp_gpu::dlssfg: FSR frame generation: off\n";
        assert_eq!(runtime_frame_generation(log), None);
    }

    #[test]
    fn dlss_frame_generation_on_without_a_settings_path() {
        let fg = runtime_frame_generation("INFO larp_gpu::dlssfg: DLSS frame generation: on, 2 generated to each frame (3x)")
            .expect("frame generation seen");
        assert_eq!(fg.settings_ini, None);
        assert!(runtime_frame_generation_hint(&fg).contains(r"%LOCALAPPDATA%\VIper\data\<title id>\settings.ini"));
    }

    #[test]
    fn no_gpu_fault_in_a_clean_log() {
        assert!(!gpu_fault("info larp_gpu::byteviews: a view past 4 gib is refused by microsoft's runtime, which removes the device"));
    }
}
