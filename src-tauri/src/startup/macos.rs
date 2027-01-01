//! macOS: a launch agent, which launchd runs at the next sign-in.

use std::path::PathBuf;
use std::{env, fs, io};

use super::{STARTUP_ARG, program};

const LABEL: &str = "rs.trimedia.apps.airglow-fm";

pub fn is_enabled() -> Result<Option<bool>, String> {
    Ok(Some(agent_path()?.exists()))
}

pub fn set_enabled(on: bool, _reason: &str) -> Result<(), String> {
    let path = agent_path()?;
    if on {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        return fs::write(&path, agent(&program()?)).map_err(|e| e.to_string());
    }
    match fs::remove_file(&path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

fn agent_path() -> Result<PathBuf, String> {
    Ok(env::home_dir().ok_or("no home folder")?.join("Library/LaunchAgents").join(format!("{LABEL}.plist")))
}

fn agent(program: &str) -> String {
    let program = program.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{program}</string>
    <string>{STARTUP_ARG}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>LimitLoadToSessionType</key>
  <string>Aqua</string>
</dict>
</plist>
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_path_is_escaped() {
        let agent = agent("/Applications/Rock & Roll/airglow-fm");
        assert!(agent.contains("<string>/Applications/Rock &amp; Roll/airglow-fm</string>"));
        assert!(agent.contains("<string>--autostart</string>"));
    }
}
