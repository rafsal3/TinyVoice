use crate::settings::PasteMethod;
use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use serde::Serialize;
use std::io::Write;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteToolReport {
    pub session_type: String,
    pub desktop: String,
    pub wl_copy: bool,
    pub wtype_usable: bool,
    pub dotool: bool,
    pub ydotool: bool,
    pub portal_ready: bool,
    pub portal_saved_token: bool,
    pub kde_auto_shortcut: bool,
    pub recommended_fallback: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteOutcome {
    pub inserted: bool,
    pub copied_to_clipboard: bool,
    pub message: String,
}

fn cmd_exists(name: &str) -> bool {
    Command::new("which")
        .arg(name)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn is_wayland() -> bool {
    std::env::var("XDG_SESSION_TYPE")
        .map(|v| v.eq_ignore_ascii_case("wayland"))
        .unwrap_or(false)
        || std::env::var_os("WAYLAND_DISPLAY").is_some()
}

fn desktop_env() -> String {
    std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()
}

fn wtype_usable() -> bool {
    if !cmd_exists("wtype") {
        return false;
    }
    let de = desktop_env().to_ascii_lowercase();
    // Known upstream limitation: KDE Plasma and GNOME Wayland reject wtype virtual keyboard.
    !(de.contains("kde") || de.contains("gnome"))
}

pub fn probe_paste_tools() -> PasteToolReport {
    let wayland = is_wayland();
    let de = desktop_env();
    let wl_copy = wayland && cmd_exists("wl-copy");
    let wt = wayland && wtype_usable();
    let dt = cmd_exists("dotool");
    let yt = cmd_exists("ydotool");
    let portal_ready = crate::wayland_paste::is_ready();
    let portal_saved_token = crate::wayland_paste::has_saved_token();
    let kde_auto_shortcut = crate::kde_shortcut::is_kde_plasma();
    let recommended_fallback = if !wayland {
        "X11 direct paste (enigo)".into()
    } else if wt {
        "wtype".into()
    } else if dt {
        "dotool".into()
    } else if yt {
        "ydotool".into()
    } else if portal_ready {
        "Wayland RemoteDesktop Portal (active)".into()
    } else {
        "Wayland RemoteDesktop Portal (click Enable Auto-Paste once — zero sudo)".into()
    };
    PasteToolReport {
        session_type: if wayland { "wayland".into() } else { "x11".into() },
        desktop: if de.is_empty() { "unknown".into() } else { de },
        wl_copy,
        wtype_usable: wt,
        dotool: dt,
        ydotool: yt,
        portal_ready,
        portal_saved_token,
        kde_auto_shortcut,
        recommended_fallback,
    }
}

pub fn write_clipboard(text: &str) -> Result<(), String> {
    if is_wayland() && cmd_exists("wl-copy") {
        let mut child = Command::new("wl-copy")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("spawn wl-copy: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(text.as_bytes())
                .map_err(|e| format!("write wl-copy: {e}"))?;
        }
        let status = child.wait().map_err(|e| format!("wait wl-copy: {e}"))?;
        if status.success() {
            return Ok(());
        }
    }
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("clipboard init: {e}"))?;
    cb.set_text(text.to_string())
        .map_err(|e| format!("clipboard write: {e}"))
}

fn read_clipboard() -> Option<String> {
    if is_wayland() && cmd_exists("wl-paste") {
        let out = Command::new("wl-paste")
            .args(["--no-newline"])
            .stderr(Stdio::null())
            .output()
            .ok()?;
        if out.status.success() {
            return String::from_utf8(out.stdout).ok();
        }
    }
    let mut cb = arboard::Clipboard::new().ok()?;
    cb.get_text().ok()
}

fn write_primary_wayland(text: &str) {
    if is_wayland() && cmd_exists("wl-copy") {
        if let Ok(mut child) = Command::new("wl-copy")
            .arg("--primary")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            let _ = child.wait();
        }
    }
}

fn run_key_chord_wayland(method: PasteMethod) -> Result<(), String> {
    if wtype_usable() {
        let args: &[&str] = match method {
            PasteMethod::ShiftInsert => &["-M", "shift", "-k", "Insert", "-m", "shift"],
            PasteMethod::CtrlV => &["-M", "ctrl", "-k", "v", "-m", "ctrl"],
            PasteMethod::CtrlShiftV => &["-M", "ctrl", "-M", "shift", "-k", "v", "-m", "shift", "-m", "ctrl"],
            PasteMethod::CopyOnly => return Ok(()),
        };
        let status = Command::new("wtype")
            .args(args)
            .status()
            .map_err(|e| format!("wtype: {e}"))?;
        if status.success() {
            return Ok(());
        }
    }
    if cmd_exists("dotool") {
        let chord = match method {
            PasteMethod::ShiftInsert => "key shift+insert\n",
            PasteMethod::CtrlV => "key ctrl+v\n",
            PasteMethod::CtrlShiftV => "key ctrl+shift+v\n",
            PasteMethod::CopyOnly => return Ok(()),
        };
        let mut child = Command::new("dotool")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("dotool: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(chord.as_bytes());
        }
        let status = child.wait().map_err(|e| format!("dotool wait: {e}"))?;
        if status.success() {
            return Ok(());
        }
    }
    if cmd_exists("ydotool") {
        // Linux input keycodes: Shift=42, Ctrl=29, Insert=110, V=47
        let args: &[&str] = match method {
            PasteMethod::ShiftInsert => &["key", "42:1", "110:1", "110:0", "42:0"],
            PasteMethod::CtrlV => &["key", "29:1", "47:1", "47:0", "29:0"],
            PasteMethod::CtrlShiftV => &["key", "29:1", "42:1", "47:1", "47:0", "42:0", "29:0"],
            PasteMethod::CopyOnly => return Ok(()),
        };
        let status = Command::new("ydotool")
            .args(args)
            .status()
            .map_err(|e| format!("ydotool: {e}"))?;
        if status.success() {
            return Ok(());
        }
    }
    crate::wayland_paste::send_paste_chord(method)
}

fn run_key_chord_enigo(method: PasteMethod) -> Result<(), String> {
    let mut enigo = Enigo::new(&Settings::default()).map_err(|e| format!("enigo init: {e}"))?;
    match method {
        PasteMethod::ShiftInsert => {
            enigo
                .key(Key::Shift, Direction::Press)
                .map_err(|e| e.to_string())?;
            enigo
                .key(Key::Other(0xFF63), Direction::Click)
                .map_err(|e| e.to_string())?;
            enigo
                .key(Key::Shift, Direction::Release)
                .map_err(|e| e.to_string())?;
        }
        PasteMethod::CtrlV => {
            enigo
                .key(Key::Control, Direction::Press)
                .map_err(|e| e.to_string())?;
            enigo
                .key(Key::Unicode('v'), Direction::Click)
                .map_err(|e| e.to_string())?;
            enigo
                .key(Key::Control, Direction::Release)
                .map_err(|e| e.to_string())?;
        }
        PasteMethod::CtrlShiftV => {
            enigo
                .key(Key::Control, Direction::Press)
                .map_err(|e| e.to_string())?;
            enigo
                .key(Key::Shift, Direction::Press)
                .map_err(|e| e.to_string())?;
            enigo
                .key(Key::Unicode('v'), Direction::Click)
                .map_err(|e| e.to_string())?;
            enigo
                .key(Key::Shift, Direction::Release)
                .map_err(|e| e.to_string())?;
            enigo
                .key(Key::Control, Direction::Release)
                .map_err(|e| e.to_string())?;
        }
        PasteMethod::CopyOnly => {}
    }
    Ok(())
}

/// Insert transcript on dictation stop. Never called during live partials.
pub fn insert_final_text(
    text: &str,
    method: PasteMethod,
    restore_clipboard: bool,
) -> PasteOutcome {
    if text.trim().is_empty() {
        return PasteOutcome {
            inserted: false,
            copied_to_clipboard: false,
            message: "No speech detected.".into(),
        };
    }

    let previous = if restore_clipboard && method != PasteMethod::CopyOnly {
        read_clipboard()
    } else {
        None
    };

    if let Err(err) = write_clipboard(text) {
        return PasteOutcome {
            inserted: false,
            copied_to_clipboard: false,
            message: format!("Could not copy transcript to clipboard: {err}"),
        };
    }
    if method == PasteMethod::ShiftInsert {
        write_primary_wayland(text);
    }

    if method == PasteMethod::CopyOnly {
        return PasteOutcome {
            inserted: false,
            copied_to_clipboard: true,
            message: "Copied transcript to clipboard (copy-only mode).".into(),
        };
    }

    thread::sleep(Duration::from_millis(60));
    let paste_res = if is_wayland() {
        run_key_chord_wayland(method)
    } else {
        run_key_chord_enigo(method)
    };

    match paste_res {
        Ok(()) => {
            if restore_clipboard {
                let expected = text.to_string();
                let prev = previous;
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(220));
                    if read_clipboard().as_deref() == Some(expected.as_str()) {
                        if let Some(old) = prev {
                            let _ = write_clipboard(&old);
                        }
                    }
                });
            }
            PasteOutcome {
                inserted: true,
                copied_to_clipboard: true,
                message: "Transcript inserted.".into(),
            }
        }
        Err(err) => PasteOutcome {
            inserted: false,
            copied_to_clipboard: true,
            message: format!("Copied to clipboard ({err}). Press Ctrl+V or Shift+Insert to paste."),
        },
    }
}
