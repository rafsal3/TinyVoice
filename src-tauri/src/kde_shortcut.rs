#[cfg(target_os = "linux")]
mod linux {
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use zbus::blocking::Connection;
    use zbus::zvariant::OwnedObjectPath;

    const DESKTOP_NAME: &str = "dev.shadCT.tinyvoice-toggle.desktop";
    const FRIENDLY_NAME: &str = "TinyVoice Toggle Dictation";

    pub fn is_kde_plasma() -> bool {
        std::env::var("XDG_CURRENT_DESKTOP")
            .map(|v| v.to_ascii_lowercase().contains("kde"))
            .unwrap_or(false)
            || std::env::var("KDE_FULL_SESSION").is_ok()
    }

    fn action_id() -> Vec<&'static str> {
        vec![DESKTOP_NAME, "_launch", FRIENDLY_NAME, FRIENDLY_NAME]
    }

    fn parse_qt_key_code(key: &str) -> Option<i32> {
        let up = key.trim().to_ascii_uppercase();
        if up.len() == 1 {
            let ch = up.chars().next()?;
            if ch.is_ascii_alphanumeric() {
                return Some(ch as i32);
            }
        }
        if let Some(rest) = up.strip_prefix('F') {
            if let Ok(n) = rest.parse::<i32>() {
                if (1..=24).contains(&n) {
                    return Some(0x0100_0030 + (n - 1));
                }
            }
        }
        if let Some(rest) = up.strip_prefix("KEY") {
            if rest.len() == 1 {
                let ch = rest.chars().next()?;
                if ch.is_ascii_alphabetic() {
                    return Some(ch as i32);
                }
            }
        }
        if let Some(rest) = up.strip_prefix("DIGIT") {
            if rest.len() == 1 {
                let ch = rest.chars().next()?;
                if ch.is_ascii_digit() {
                    return Some(ch as i32);
                }
            }
        }
        match up.as_str() {
            "SPACE" => Some(0x20),
            "ENTER" | "RETURN" => Some(0x0100_0004),
            "TAB" => Some(0x0100_0001),
            "BACKSPACE" => Some(0x0100_0003),
            "DELETE" => Some(0x0100_0007),
            "INSERT" => Some(0x0100_0006),
            "HOME" => Some(0x0100_0010),
            "END" => Some(0x0100_0011),
            "PAGEUP" => Some(0x0100_0016),
            "PAGEDOWN" => Some(0x0100_0017),
            "LEFT" | "ARROWLEFT" => Some(0x0100_0012),
            "UP" | "ARROWUP" => Some(0x0100_0013),
            "RIGHT" | "ARROWRIGHT" => Some(0x0100_0014),
            "DOWN" | "ARROWDOWN" => Some(0x0100_0015),
            "PAUSE" => Some(0x0100_0008),
            "PRINTSCREEN" => Some(0x0100_0009),
            "BACKQUOTE" | "`" => Some(0x60),
            "MINUS" | "-" => Some(0x2D),
            "EQUAL" | "=" => Some(0x3D),
            "BRACKETLEFT" | "[" => Some(0x5B),
            "BRACKETRIGHT" | "]" => Some(0x5D),
            "BACKSLASH" | "\\" => Some(0x5C),
            "SEMICOLON" | ";" => Some(0x3B),
            "QUOTE" | "'" => Some(0x27),
            "COMMA" | "," => Some(0x2C),
            "PERIOD" | "." => Some(0x2E),
            "SLASH" | "/" => Some(0x2F),
            _ => None,
        }
    }

    pub fn shortcut_to_qt_key(shortcut: &str) -> Option<i32> {
        let mut mods = 0i32;
        let mut main_key: Option<i32> = None;
        for raw in shortcut.split('+') {
            let tok = raw.trim();
            if tok.is_empty() {
                continue;
            }
            match tok.to_ascii_lowercase().as_str() {
                "shift" => mods |= 0x0200_0000,
                "ctrl" | "control" => mods |= 0x0400_0000,
                "alt" | "option" => mods |= 0x0800_0000,
                "super" | "meta" | "win" | "windows" | "os" | "cmd" | "command" => {
                    mods |= 0x1000_0000
                }
                other => main_key = parse_qt_key_code(other),
            }
        }
        main_key.map(|k| mods | k)
    }

    fn shortcut_to_kde_string(shortcut: &str) -> String {
        let mut parts = Vec::new();
        let mut main = None;
        for raw in shortcut.split('+') {
            let tok = raw.trim();
            if tok.is_empty() {
                continue;
            }
            match tok.to_ascii_lowercase().as_str() {
                "super" | "meta" | "win" | "windows" | "os" | "cmd" | "command" => {
                    if !parts.contains(&"Meta") {
                        parts.push("Meta");
                    }
                }
                "ctrl" | "control" => {
                    if !parts.contains(&"Ctrl") {
                        parts.push("Ctrl");
                    }
                }
                "alt" | "option" => {
                    if !parts.contains(&"Alt") {
                        parts.push("Alt");
                    }
                }
                "shift" => {
                    if !parts.contains(&"Shift") {
                        parts.push("Shift");
                    }
                }
                _ => main = Some(tok.to_string()),
            }
        }
        let mut out: Vec<String> = parts.into_iter().map(str::to_string).collect();
        if let Some(m) = main {
            out.push(m);
        }
        out.join("+")
    }

    fn ensure_desktop_entry() -> Result<PathBuf, String> {
        let apps_dir = dirs::data_local_dir()
            .ok_or_else(|| "cannot resolve user applications dir".to_string())?
            .join("applications");
        std::fs::create_dir_all(&apps_dir)
            .map_err(|e| format!("create {}: {e}", apps_dir.display()))?;
        let path = apps_dir.join(DESKTOP_NAME);
        let exec = std::env::current_exe()
            .ok()
            .and_then(|p| p.to_str().map(str::to_string))
            .unwrap_or_else(|| "tinyvoice".into());
        let content = format!(
            "[Desktop Entry]\nExec={exec} --toggle-dictation\nName={FRIENDLY_NAME}\n\
             NoDisplay=true\nStartupNotify=false\nType=Application\n\
             X-KDE-GlobalAccel-CommandShortcut=true\n"
        );
        let changed = std::fs::read_to_string(&path).ok().as_deref() != Some(content.as_str());
        if changed {
            std::fs::write(&path, content)
                .map_err(|e| format!("write {}: {e}", path.display()))?;
            for tool in ["kbuildsycoca6", "kbuildsycoca5"] {
                if Command::new(tool)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .is_ok_and(|s| s.success())
                {
                    break;
                }
            }
        }
        Ok(path)
    }

    fn persist_kde_config(kde_str: &str) {
        for tool in ["kwriteconfig6", "kwriteconfig5"] {
            let status = if kde_str.is_empty() {
                Command::new(tool)
                    .args([
                        "--file",
                        "kglobalshortcutsrc",
                        "--group",
                        "services",
                        "--group",
                        DESKTOP_NAME,
                        "--key",
                        "_launch",
                        "--delete",
                    ])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
            } else {
                Command::new(tool)
                    .args([
                        "--file",
                        "kglobalshortcutsrc",
                        "--group",
                        "services",
                        "--group",
                        DESKTOP_NAME,
                        "--key",
                        "_launch",
                        kde_str,
                    ])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
            };
            if status.is_ok_and(|s| s.success()) {
                break;
            }
        }
    }

    pub fn sync_shortcut(shortcut: &str) -> Result<bool, String> {
        if !is_kde_plasma() {
            return Ok(false);
        }
        ensure_desktop_entry()?;
        let conn = Connection::session().map_err(|e| format!("session dbus: {e}"))?;
        let trimmed = shortcut.trim();
        if trimmed.is_empty() {
            let _ = conn.call_method(
                Some("org.kde.kglobalaccel"),
                "/kglobalaccel",
                Some("org.kde.KGlobalAccel"),
                "unregister",
                &(DESKTOP_NAME, "_launch"),
            );
            persist_kde_config("");
            return Ok(true);
        }

        let qt_key = shortcut_to_qt_key(trimmed)
            .ok_or_else(|| format!("unsupported shortcut key '{trimmed}'"))?;
        let kde_str = shortcut_to_kde_string(trimmed);
        persist_kde_config(&kde_str);

        conn.call_method(
            Some("org.kde.kglobalaccel"),
            "/kglobalaccel",
            Some("org.kde.KGlobalAccel"),
            "doRegister",
            &(action_id(),),
        )
        .map_err(|e| format!("kglobalaccel doRegister: {e}"))?;

        conn.call_method(
            Some("org.kde.kglobalaccel"),
            "/kglobalaccel",
            Some("org.kde.KGlobalAccel"),
            "setForeignShortcut",
            &(action_id(), vec![qt_key]),
        )
        .map_err(|e| format!("kglobalaccel setForeignShortcut: {e}"))?;

        // Touch component path silently to ensure daemon keeps action live.
        let _comp: Result<zbus::Result<OwnedObjectPath>, _> = conn
            .call_method(
                Some("org.kde.kglobalaccel"),
                "/kglobalaccel",
                Some("org.kde.KGlobalAccel"),
                "getComponent",
                &(DESKTOP_NAME,),
            )
            .map(|m| m.body().deserialize());
        Ok(true)
    }

    pub fn set_paused(paused: bool, shortcut: &str) -> Result<bool, String> {
        if !is_kde_plasma() {
            return Ok(false);
        }
        if paused {
            if let Ok(conn) = Connection::session() {
                let _ = conn.call_method(
                    Some("org.kde.kglobalaccel"),
                    "/kglobalaccel",
                    Some("org.kde.KGlobalAccel"),
                    "unregister",
                    &(DESKTOP_NAME, "_launch"),
                );
            }
            Ok(true)
        } else {
            sync_shortcut(shortcut)
        }
    }

    pub fn write_toggle_entry() -> Result<String, String> {
        let p = ensure_desktop_entry()?;
        Ok(p.to_string_lossy().into_owned())
    }
}

#[cfg(target_os = "linux")]
pub use linux::{is_kde_plasma, set_paused, sync_shortcut, write_toggle_entry};

#[cfg(not(target_os = "linux"))]
pub fn is_kde_plasma() -> bool {
    false
}
#[cfg(not(target_os = "linux"))]
pub fn sync_shortcut(_shortcut: &str) -> Result<bool, String> {
    Ok(false)
}
#[cfg(not(target_os = "linux"))]
pub fn set_paused(_paused: bool, _shortcut: &str) -> Result<bool, String> {
    Ok(false)
}
#[cfg(not(target_os = "linux"))]
pub fn write_toggle_entry() -> Result<String, String> {
    Err("Not applicable on this platform".into())
}
