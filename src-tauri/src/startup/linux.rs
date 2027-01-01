//! Linux: an XDG autostart entry. A Flatpak can't write to the host's `~/.config/autostart`, so there
//! the Background portal (org.freedesktop.portal.Background) does it; that needs no permission in
//! the manifest. The portal can't be asked for the current state.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::message::Type;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use super::{STARTUP_ARG, program};

const FILE_NAME: &str = "airglow-fm.desktop";
/// The command inside the Flatpak; the portal wraps it in `flatpak run`.
const FLATPAK_COMMAND: &str = "airglow-fm";

pub fn is_enabled() -> Result<Option<bool>, String> {
    if in_flatpak() {
        return Ok(None);
    }
    match fs::read_to_string(entry_path()?) {
        Ok(entry) => Ok(Some(is_entry_on(&entry))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Some(false)),
        Err(e) => Err(e.to_string()),
    }
}

pub fn set_enabled(on: bool, reason: &str) -> Result<(), String> {
    if in_flatpak() {
        let connection = Connection::session().map_err(|e| e.to_string())?;
        return request_background(&connection, on, reason);
    }
    let path = entry_path()?;
    if on { write_entry(&path, &program()?) } else { remove_entry(&path) }.map_err(|e| e.to_string())
}

fn in_flatpak() -> bool {
    env::var_os("FLATPAK_ID").is_some_and(|id| !id.is_empty())
}

fn entry_path() -> Result<PathBuf, String> {
    let config = match env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()) {
        Some(dir) => dir,
        None => env::home_dir().ok_or("no home folder")?.join(".config"),
    };
    Ok(config.join("autostart").join(FILE_NAME))
}

fn write_entry(path: &Path, program: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, entry(program))
}

fn remove_entry(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// `TryExec` makes desktops skip the entry once the app is uninstalled.
fn entry(program: &str) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Airglow FM\n\
         Icon=airglow-fm\n\
         Exec={} {STARTUP_ARG}\n\
         TryExec={}\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n",
        exec_quote(program),
        program.replace('\\', r"\\"),
    )
}

/// Quotes one `Exec` argument. The value is unescaped twice, first as a desktop entry string and then
/// as a quoted argument, so a backslash doubles twice; `%` starts a field code.
fn exec_quote(arg: &str) -> String {
    let mut quoted = String::from("\"");
    for c in arg.chars() {
        match c {
            '\\' => quoted.push_str(r"\\\\"),
            '"' | '`' | '$' => {
                quoted.push_str(r"\\");
                quoted.push(c);
            }
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

/// Desktops' startup settings turn an entry off with one of these keys instead of deleting it.
fn is_entry_on(entry: &str) -> bool {
    !entry.lines().any(|line| {
        let Some((key, value)) = line.split_once('=') else { return false };
        matches!((key.trim(), value.trim()), ("Hidden", "true") | ("X-GNOME-Autostart-enabled", "false"))
    })
}

/// Asks the portal to start the app at sign-in (or not to) and waits for its answer, which may
/// take as long as the user needs to answer the desktop's question.
fn request_background(connection: &Connection, on: bool, reason: &str) -> Result<(), String> {
    request(connection, on, reason).map_err(|e| e.to_string())?.then_some(()).ok_or_else(String::new)
}

/// Returns whether the desktop did what was asked.
fn request(connection: &Connection, on: bool, reason: &str) -> zbus::Result<bool> {
    // Listen before asking, so a quick answer isn't missed.
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface("org.freedesktop.portal.Request")?
        .member("Response")?
        .build();
    let answers = MessageIterator::for_match_rule(rule, connection, None)?;
    let portal = Proxy::new(
        connection,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Background",
    )?;
    let options = HashMap::from([
        ("reason", Value::from(reason)),
        ("autostart", Value::from(on)),
        ("commandline", Value::from(vec![FLATPAK_COMMAND, STARTUP_ARG])),
        ("dbus-activatable", Value::from(false)),
    ]);
    let handle: OwnedObjectPath = portal.call("RequestBackground", &("", options))?;
    for message in answers {
        let message = message?;
        if message.header().path().is_none_or(|p| p.as_str() != handle.as_str()) {
            continue;
        }
        let (code, results): (u32, HashMap<String, OwnedValue>) = message.body().deserialize()?;
        let autostart = results.get("autostart").and_then(|v| bool::try_from(v).ok()).unwrap_or(false);
        return Ok(code == 0 && autostart == on);
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;
    use std::thread;

    #[test]
    fn exec_survives_spaces_and_special_characters() {
        assert_eq!(exec_quote("/opt/Airglow FM/app"), "\"/opt/Airglow FM/app\"");
        assert_eq!(exec_quote("/a$b%c"), r#""/a\\$b%%c""#);
        assert_eq!(exec_quote(r"/a\b"), r#""/a\\\\b""#);
    }

    #[test]
    fn an_entry_turned_off_by_the_desktop_is_off() {
        let on = entry("/usr/bin/airglow-fm");
        assert!(on.contains("Exec=\"/usr/bin/airglow-fm\" --autostart\n"));
        assert!(is_entry_on(&on));
        assert!(!is_entry_on(&on.replace("enabled=true", "enabled=false")));
        assert!(!is_entry_on(&format!("{on}Hidden=true\n")));
    }

    #[test]
    fn writes_and_removes_the_entry() {
        let root = env::temp_dir().join(format!("airglow-startup-{}", std::process::id()));
        let path = root.join("autostart").join(FILE_NAME);
        remove_entry(&path).unwrap();
        write_entry(&path, "/usr/bin/airglow-fm").unwrap();
        assert!(is_entry_on(&fs::read_to_string(&path).unwrap()));
        remove_entry(&path).unwrap();
        assert!(!path.exists());
        fs::remove_dir_all(root).unwrap();
    }

    /// Stands in for the desktop: answers with `code` and whether the app may start at sign-in.
    struct Portal {
        code: u32,
        allow: bool,
    }

    #[zbus::interface(name = "org.freedesktop.portal.Background")]
    impl Portal {
        async fn request_background(
            &self,
            _parent: &str,
            options: HashMap<String, OwnedValue>,
            #[zbus(connection)] connection: &zbus::Connection,
        ) -> OwnedObjectPath {
            let command = Vec::<String>::try_from(options["commandline"].try_clone().unwrap()).unwrap();
            assert_eq!(command, ["airglow-fm", "--autostart"]);
            let autostart = self.allow && bool::try_from(&options["autostart"]).unwrap();
            // Another app's answer first, and both before the call returns.
            for (path, autostart) in [("/request/other", !autostart), ("/request/ours", autostart)] {
                let results = HashMap::from([("autostart", Value::from(autostart))]);
                connection
                    .emit_signal(
                        None::<&str>,
                        path,
                        "org.freedesktop.portal.Request",
                        "Response",
                        &(self.code, results),
                    )
                    .await
                    .unwrap();
            }
            OwnedObjectPath::try_from("/request/ours").unwrap()
        }
    }

    fn ask(portal: Portal, on: bool) -> Result<(), String> {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let server = thread::spawn(move || {
            zbus::blocking::connection::Builder::unix_stream(theirs)
                .server(zbus::Guid::generate())
                .unwrap()
                .p2p()
                .serve_at("/org/freedesktop/portal/desktop", portal)
                .unwrap()
                .build()
                .unwrap()
        });
        let client = zbus::blocking::connection::Builder::unix_stream(ours).p2p().build().unwrap();
        let _server = server.join().unwrap();
        request_background(&client, on, "why")
    }

    #[test]
    fn the_portal_answer_decides() {
        assert_eq!(ask(Portal { code: 0, allow: true }, true), Ok(()));
        assert_eq!(ask(Portal { code: 0, allow: true }, false), Ok(()));
        assert!(ask(Portal { code: 0, allow: false }, true).is_err());
        assert!(ask(Portal { code: 1, allow: true }, true).is_err());
    }
}
