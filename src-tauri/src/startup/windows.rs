//! Windows: a value under the current user's `Run` key. Task Manager and the Settings app turn
//! startup apps off in a second key (`StartupApproved`), which is read too and cleared when the user
//! turns the setting on here.

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{PCWSTR, w};

use super::{STARTUP_ARG, program};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const APPROVED: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
/// The product name: the uninstaller removes the value with this name.
const NAME: PCWSTR = w!("Airglow FM");

pub fn is_enabled() -> Result<Option<bool>, String> {
    let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, None, None) };
    if found == ERROR_FILE_NOT_FOUND {
        return Ok(Some(false));
    }
    check(found)?;
    let mut state = [0u8; 12];
    let mut size = state.len() as u32;
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            APPROVED,
            NAME,
            RRF_RT_REG_BINARY,
            None,
            Some(state.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    // Even first byte: on. Odd: turned off by the user. No value: never touched.
    Ok(Some(found.is_err() || state[0] & 1 == 0))
}

pub fn set_enabled(on: bool, _reason: &str) -> Result<(), String> {
    if !on {
        return delete(RUN);
    }
    let command: Vec<u16> = command(&program()?).encode_utf16().chain([0]).collect();
    check(unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            REG_SZ.0,
            Some(command.as_ptr().cast()),
            size_of_val(command.as_slice()) as u32,
        )
    })?;
    delete(APPROVED)
}

/// Quoted, because the install folder has a space in its name.
fn command(program: &str) -> String {
    format!("\"{program}\" {STARTUP_ARG}")
}

fn delete(key: PCWSTR) -> Result<(), String> {
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, NAME) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        result => check(result),
    }
}

fn check(result: WIN32_ERROR) -> Result<(), String> {
    result.ok().map_err(|e| e.message())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_path_is_quoted() {
        assert_eq!(command(r"C:\Airglow FM\airglow-fm.exe"), r#""C:\Airglow FM\airglow-fm.exe" --autostart"#);
    }
}
