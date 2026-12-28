#[cfg(target_os = "linux")]
mod linux {
    use crate::settings::{config_dir, PasteMethod};
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{mpsc, Mutex, OnceLock};
    use std::thread;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    use zbus::blocking::{Connection, MessageIterator};
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
    use zbus::MatchRule;

    // Linux evdev keycodes (input-event-codes.h)
    const KEY_LEFTCTRL: i32 = 29;
    const KEY_LEFTSHIFT: i32 = 42;
    const KEY_V: i32 = 47;
    const KEY_INSERT: i32 = 110;

    enum PortalCmd {
        Connect {
            reply: mpsc::SyncSender<Result<(), String>>,
        },
        Paste {
            method: PasteMethod,
            reply: mpsc::SyncSender<Result<(), String>>,
        },
    }

    static SENDER: OnceLock<Mutex<Option<mpsc::Sender<PortalCmd>>>> = OnceLock::new();
    static READY: AtomicBool = AtomicBool::new(false);
    static TOKEN_SEQ: AtomicU64 = AtomicU64::new(1);

    fn token_path() -> PathBuf {
        config_dir().join("portal_token")
    }

    fn load_restore_token() -> Option<String> {
        let raw = std::fs::read_to_string(token_path()).ok()?;
        let t = raw.trim().to_string();
        if t.is_empty() { None } else { Some(t) }
    }

    fn save_restore_token(token: &str) {
        if token.trim().is_empty() {
            return;
        }
        let path = token_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&path, token.trim());
    }

    fn next_token(prefix: &str) -> String {
        let n = TOKEN_SEQ.fetch_add(1, Ordering::Relaxed);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        format!("tinyvoice_{prefix}_{ts}_{n}")
    }

    fn wait_portal_response(
        conn: &Connection,
        request_path: &OwnedObjectPath,
    ) -> Result<(u32, HashMap<String, OwnedValue>), String> {
        let rule = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender("org.freedesktop.portal.Desktop")
            .map_err(|e| e.to_string())?
            .interface("org.freedesktop.portal.Request")
            .map_err(|e| e.to_string())?
            .member("Response")
            .map_err(|e| e.to_string())?
            .path(request_path.as_str())
            .map_err(|e| e.to_string())?
            .build();
        let mut iter = MessageIterator::for_match_rule(rule, conn, Some(16))
            .map_err(|e| format!("portal match rule: {e}"))?;
        let msg = iter
            .next()
            .ok_or_else(|| "portal closed before responding".to_string())?
            .map_err(|e| format!("portal signal error: {e}"))?;
        let (code, results): (u32, HashMap<String, OwnedValue>) = msg
            .body()
            .deserialize()
            .map_err(|e| format!("portal response decode: {e}"))?;
        Ok((code, results))
    }

    fn sender_unique_path_fragment(conn: &Connection) -> Result<String, String> {
        let unique = conn
            .unique_name()
            .ok_or_else(|| "missing D-Bus unique name".to_string())?;
        Ok(unique
            .as_str()
            .trim_start_matches(':')
            .replace('.', "_"))
    }

    fn open_session(conn: &Connection) -> Result<OwnedObjectPath, String> {
        let sender_frag = sender_unique_path_fragment(conn)?;

        // 1. CreateSession
        let handle_tok = next_token("cs");
        let sess_tok = next_token("sess");
        let req_path: OwnedObjectPath =
            format!("/org/freedesktop/portal/desktop/request/{sender_frag}/{handle_tok}")
                .try_into()
                .map_err(|e| format!("req path: {e}"))?;
        let rule = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender("org.freedesktop.portal.Desktop")
            .map_err(|e| e.to_string())?
            .interface("org.freedesktop.portal.Request")
            .map_err(|e| e.to_string())?
            .member("Response")
            .map_err(|e| e.to_string())?
            .path(req_path.as_str())
            .map_err(|e| e.to_string())?
            .build();
        let mut cs_iter = MessageIterator::for_match_rule(rule, conn, Some(16))
            .map_err(|e| format!("portal match rule: {e}"))?;

        let mut opts: HashMap<&str, Value<'_>> = HashMap::new();
        opts.insert("handle_token", Value::from(handle_tok.as_str()));
        opts.insert("session_handle_token", Value::from(sess_tok.as_str()));
        let cs_reply = conn
            .call_method(
                Some("org.freedesktop.portal.Desktop"),
                "/org/freedesktop/portal/desktop",
                Some("org.freedesktop.portal.RemoteDesktop"),
                "CreateSession",
                &(opts,),
            )
            .map_err(|e| format!("CreateSession: {e}"))?;
        let cs_actual_path: OwnedObjectPath = cs_reply
            .body()
            .deserialize()
            .map_err(|e| format!("CreateSession handle: {e}"))?;
        let (cs_code, cs_res) = if cs_actual_path == req_path {
            let msg = cs_iter
                .next()
                .ok_or_else(|| "portal closed during CreateSession".to_string())?
                .map_err(|e| e.to_string())?;
            msg.body()
                .deserialize::<(u32, HashMap<String, OwnedValue>)>()
                .map_err(|e| e.to_string())?
        } else {
            wait_portal_response(conn, &cs_actual_path)?
        };
        if cs_code != 0 {
            return Err("RemoteDesktop session canceled".into());
        }
        let session_handle_str: String = cs_res
            .get("session_handle")
            .and_then(|v| String::try_from(v.clone()).ok())
            .ok_or_else(|| "missing session_handle from portal".to_string())?;
        let session_path: OwnedObjectPath = session_handle_str
            .try_into()
            .map_err(|e| format!("session path: {e}"))?;

        // 2. SelectDevices (keyboard only = 1, persist_mode = 2 to remember approval!)
        let sd_tok = next_token("sd");
        let sd_req_path: OwnedObjectPath =
            format!("/org/freedesktop/portal/desktop/request/{sender_frag}/{sd_tok}")
                .try_into()
                .map_err(|e| format!("sd req path: {e}"))?;
        let sd_rule = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender("org.freedesktop.portal.Desktop")
            .map_err(|e| e.to_string())?
            .interface("org.freedesktop.portal.Request")
            .map_err(|e| e.to_string())?
            .member("Response")
            .map_err(|e| e.to_string())?
            .path(sd_req_path.as_str())
            .map_err(|e| e.to_string())?
            .build();
        let mut sd_iter = MessageIterator::for_match_rule(sd_rule, conn, Some(16))
            .map_err(|e| format!("portal sd match: {e}"))?;

        let restore_token = load_restore_token();
        let mut sd_opts: HashMap<&str, Value<'_>> = HashMap::new();
        sd_opts.insert("handle_token", Value::from(sd_tok.as_str()));
        sd_opts.insert("types", Value::from(1u32)); // keyboard only
        sd_opts.insert("persist_mode", Value::from(2u32)); // persistent until revoked
        if let Some(ref rt) = restore_token {
            sd_opts.insert("restore_token", Value::from(rt.as_str()));
        }
        let sd_reply = conn
            .call_method(
                Some("org.freedesktop.portal.Desktop"),
                "/org/freedesktop/portal/desktop",
                Some("org.freedesktop.portal.RemoteDesktop"),
                "SelectDevices",
                &(&session_path, sd_opts),
            )
            .map_err(|e| format!("SelectDevices: {e}"))?;
        let sd_actual: OwnedObjectPath = sd_reply
            .body()
            .deserialize()
            .map_err(|e| format!("SelectDevices handle: {e}"))?;
        let (sd_code, _) = if sd_actual == sd_req_path {
            let msg = sd_iter
                .next()
                .ok_or_else(|| "portal closed during SelectDevices".to_string())?
                .map_err(|e| e.to_string())?;
            msg.body()
                .deserialize::<(u32, HashMap<String, OwnedValue>)>()
                .map_err(|e| e.to_string())?
        } else {
            wait_portal_response(conn, &sd_actual)?
        };
        if sd_code != 0 {
            return Err("Keyboard permission denied".into());
        }

        // 3. Start (asks user once if no valid restore_token; remembers permanently!)
        let st_tok = next_token("st");
        let st_req_path: OwnedObjectPath =
            format!("/org/freedesktop/portal/desktop/request/{sender_frag}/{st_tok}")
                .try_into()
                .map_err(|e| format!("st req path: {e}"))?;
        let st_rule = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender("org.freedesktop.portal.Desktop")
            .map_err(|e| e.to_string())?
            .interface("org.freedesktop.portal.Request")
            .map_err(|e| e.to_string())?
            .member("Response")
            .map_err(|e| e.to_string())?
            .path(st_req_path.as_str())
            .map_err(|e| e.to_string())?
            .build();
        let mut st_iter = MessageIterator::for_match_rule(st_rule, conn, Some(16))
            .map_err(|e| format!("portal st match: {e}"))?;

        let mut st_opts: HashMap<&str, Value<'_>> = HashMap::new();
        st_opts.insert("handle_token", Value::from(st_tok.as_str()));
        let st_reply = conn
            .call_method(
                Some("org.freedesktop.portal.Desktop"),
                "/org/freedesktop/portal/desktop",
                Some("org.freedesktop.portal.RemoteDesktop"),
                "Start",
                &(&session_path, "", st_opts),
            )
            .map_err(|e| format!("Start: {e}"))?;
        let st_actual: OwnedObjectPath = st_reply
            .body()
            .deserialize()
            .map_err(|e| format!("Start handle: {e}"))?;
        let (st_code, st_res) = if st_actual == st_req_path {
            let msg = st_iter
                .next()
                .ok_or_else(|| "portal closed during Start".to_string())?
                .map_err(|e| e.to_string())?;
            msg.body()
                .deserialize::<(u32, HashMap<String, OwnedValue>)>()
                .map_err(|e| e.to_string())?
        } else {
            wait_portal_response(conn, &st_actual)?
        };
        if st_code != 0 {
            return Err("Auto-paste permission was canceled".into());
        }
        if let Some(new_tok) = st_res
            .get("restore_token")
            .and_then(|v| String::try_from(v.clone()).ok())
        {
            save_restore_token(&new_tok);
        }

        Ok(session_path)
    }

    fn key_event(
        conn: &Connection,
        session: &OwnedObjectPath,
        keycode: i32,
        pressed: bool,
    ) -> Result<(), String> {
        let opts: HashMap<&str, Value<'_>> = HashMap::new();
        let state: u32 = if pressed { 1 } else { 0 };
        conn.call_method(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.portal.RemoteDesktop"),
            "NotifyKeyboardKeycode",
            &(session, opts, keycode, state),
        )
        .map_err(|e| format!("NotifyKeyboardKeycode: {e}"))?;
        Ok(())
    }

    fn send_chord(
        conn: &Connection,
        session: &OwnedObjectPath,
        method: PasteMethod,
    ) -> Result<(), String> {
        let seq: &[(i32, bool)] = match method {
            PasteMethod::ShiftInsert => &[
                (KEY_LEFTSHIFT, true),
                (KEY_INSERT, true),
                (KEY_INSERT, false),
                (KEY_LEFTSHIFT, false),
            ],
            PasteMethod::CtrlV => &[
                (KEY_LEFTCTRL, true),
                (KEY_V, true),
                (KEY_V, false),
                (KEY_LEFTCTRL, false),
            ],
            PasteMethod::CtrlShiftV => &[
                (KEY_LEFTCTRL, true),
                (KEY_LEFTSHIFT, true),
                (KEY_V, true),
                (KEY_V, false),
                (KEY_LEFTSHIFT, false),
                (KEY_LEFTCTRL, false),
            ],
            PasteMethod::CopyOnly => return Ok(()),
        };
        for &(code, pressed) in seq {
            key_event(conn, session, code, pressed)?;
            thread::sleep(Duration::from_millis(8));
        }
        Ok(())
    }

    fn ensure_worker() -> Result<mpsc::Sender<PortalCmd>, String> {
        let slot = SENDER.get_or_init(|| Mutex::new(None));
        let mut guard = slot.lock().map_err(|_| "portal mutex poisoned")?;
        if let Some(tx) = guard.as_ref() {
            return Ok(tx.clone());
        }
        let (tx, rx) = mpsc::channel::<PortalCmd>();
        thread::Builder::new()
            .name("tinyvoice-portal-paste".into())
            .spawn(move || {
                let mut conn: Option<Connection> = None;
                let mut session: Option<OwnedObjectPath> = None;
                while let Ok(cmd) = rx.recv() {
                    if conn.is_none() {
                        match Connection::session() {
                            Ok(c) => conn = Some(c),
                            Err(e) => {
                                let msg = format!("session dbus: {e}");
                                match cmd {
                                    PortalCmd::Connect { reply }
                                    | PortalCmd::Paste { reply, .. } => {
                                        let _ = reply.send(Err(msg));
                                    }
                                }
                                continue;
                            }
                        }
                    }
                    let c = conn.as_ref().expect("conn initialized");
                    match cmd {
                        PortalCmd::Connect { reply } => {
                            if session.is_some() {
                                let _ = reply.send(Ok(()));
                                continue;
                            }
                            match open_session(c) {
                                Ok(s) => {
                                    session = Some(s);
                                    READY.store(true, Ordering::Relaxed);
                                    let _ = reply.send(Ok(()));
                                }
                                Err(e) => {
                                    READY.store(false, Ordering::Relaxed);
                                    let _ = reply.send(Err(e));
                                }
                            }
                        }
                        PortalCmd::Paste { method, reply } => {
                            if session.is_none() {
                                match open_session(c) {
                                    Ok(s) => {
                                        session = Some(s);
                                        READY.store(true, Ordering::Relaxed);
                                    }
                                    Err(e) => {
                                        READY.store(false, Ordering::Relaxed);
                                        let _ = reply.send(Err(e));
                                        continue;
                                    }
                                }
                            }
                            let s = session.as_ref().expect("session initialized");
                            match send_chord(c, s, method) {
                                Ok(()) => {
                                    let _ = reply.send(Ok(()));
                                }
                                Err(e) => {
                                    // Session may have been revoked; drop it so next call re-negotiates.
                                    session = None;
                                    READY.store(false, Ordering::Relaxed);
                                    let _ = reply.send(Err(e));
                                }
                            }
                        }
                    }
                }
            })
            .map_err(|e| format!("spawn portal thread: {e}"))?;
        *guard = Some(tx.clone());
        Ok(tx)
    }

    pub fn is_ready() -> bool {
        READY.load(Ordering::Relaxed)
    }

    pub fn has_saved_token() -> bool {
        load_restore_token().is_some()
    }

    pub fn connect_portal() -> Result<(), String> {
        let tx = ensure_worker()?;
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        tx.send(PortalCmd::Connect { reply: reply_tx })
            .map_err(|_| "portal thread closed".to_string())?;
        reply_rx
            .recv_timeout(Duration::from_secs(60))
            .map_err(|_| "timed out waiting for auto-paste permission".to_string())?
    }

    pub fn send_paste_chord(method: PasteMethod) -> Result<(), String> {
        let tx = ensure_worker()?;
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        tx.send(PortalCmd::Paste {
            method,
            reply: reply_tx,
        })
        .map_err(|_| "portal thread closed".to_string())?;
        reply_rx
            .recv_timeout(Duration::from_secs(45))
            .map_err(|_| "timed out waiting for Wayland paste".to_string())?
    }
}

#[cfg(target_os = "linux")]
pub use linux::{connect_portal, has_saved_token, is_ready, send_paste_chord};

#[cfg(not(target_os = "linux"))]
pub fn is_ready() -> bool {
    false
}
#[cfg(not(target_os = "linux"))]
pub fn has_saved_token() -> bool {
    false
}
#[cfg(not(target_os = "linux"))]
pub fn connect_portal() -> Result<(), String> {
    Ok(())
}
#[cfg(not(target_os = "linux"))]
pub fn send_paste_chord(_method: crate::settings::PasteMethod) -> Result<(), String> {
    Err("not applicable".into())
}
