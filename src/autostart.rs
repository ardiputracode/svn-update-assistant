/**
 * Purpose: Registering the app in the per-user Windows Run key so it can start
 * after logon.
 * Responsibility: Building the quoted Run command (exe path + `--minimized`),
 * comparing it with the registered value, and creating/updating/removing the
 * HKCU entry without admin rights.
 * Flow: `main.rs` calls `sync_enabled` when the "Start with Windows" setting
 * changes and `heal_if_enabled` at boot so a moved exe rewrites its stale
 * registry value. Registry failures are returned as strings for the log.
 */
use std::path::Path;

/// Per-user Run key that Windows reads for logon startup entries.
pub const RUN_KEY_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Value name shown in Task Manager > Startup apps.
pub const RUN_VALUE_NAME: &str = "SVN Update Assistant";

/// Builds the Run key command for the given executable.
///
/// The path is quoted so locations containing spaces survive the Windows
/// command-line parsing; `--minimized` marks an autostart launch.
pub fn desired_command(exe: &Path) -> String {
    format!("\"{}\" --minimized", exe.display())
}

/// Whether the registered Run value must be rewritten to match `desired`.
///
/// A missing value always needs an update. Comparison ignores surrounding
/// whitespace and ASCII case because Windows paths are case-insensitive.
pub fn needs_update(desired: &str, registered: Option<&str>) -> bool {
    registered.is_none_or(|value| !value.trim().eq_ignore_ascii_case(desired.trim()))
}

/// Enables or disables the Windows autostart entry.
///
/// Enabling writes the current executable command only when it differs from
/// the registered value, which doubles as the moved-exe self-heal.
pub fn sync_enabled(enabled: bool) -> Result<(), String> {
    if enabled {
        let exe = std::env::current_exe()
            .map_err(|err| format!("Cannot locate the application executable: {err}"))?;
        write_command(RUN_KEY_PATH, RUN_VALUE_NAME, &desired_command(&exe))
    } else {
        remove_value(RUN_KEY_PATH, RUN_VALUE_NAME)
    }
}

/// Rewrites the autostart entry at boot when autostart is enabled.
pub fn heal_if_enabled(enabled: bool) -> Result<(), String> {
    if enabled {
        sync_enabled(true)
    } else {
        Ok(())
    }
}

/// Writes `desired` under `value_name` only when the registered value differs.
///
/// Used for both enabling and the boot-time moved-exe self-heal. Registry
/// errors are returned as user-readable strings for the log.
#[cfg(windows)]
fn write_command(key_path: &str, value_name: &str, desired: &str) -> Result<(), String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey_with_flags(key_path, KEY_READ | KEY_WRITE)
        .map_err(|err| format!("Cannot open the Windows startup registry key: {err}"))?;
    let registered: Option<String> = match key.get_value(value_name) {
        Ok(value) => Some(value),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => return Err(format!("Cannot read the Windows startup entry: {err}")),
    };
    if needs_update(desired, registered.as_deref()) {
        key.set_value(value_name, &desired)
            .map_err(|err| format!("Cannot write the Windows startup entry: {err}"))?;
    }
    Ok(())
}

/// Deletes the autostart value. A missing key or value is already disabled, so
/// it is treated as success.
#[cfg(windows)]
fn remove_value(key_path: &str, value_name: &str) -> Result<(), String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    // A missing key or value already means autostart is disabled.
    let key = match hkcu.open_subkey_with_flags(key_path, KEY_READ | KEY_WRITE) {
        Ok(key) => key,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => {
            return Err(format!(
                "Cannot open the Windows startup registry key: {err}"
            ))
        }
    };
    match key.delete_value(value_name) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("Cannot remove the Windows startup entry: {err}")),
    }
}

#[cfg(not(windows))]
fn write_command(_key_path: &str, _value_name: &str, _desired: &str) -> Result<(), String> {
    Err("Windows autostart is only available on Windows.".to_string())
}

#[cfg(not(windows))]
fn remove_value(_key_path: &str, _value_name: &str) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desired_command_quotes_the_exe_path_and_marks_autostart() {
        assert_eq!(
            desired_command(Path::new(r"D:\My Tools\svn-update-assistant.exe")),
            "\"D:\\My Tools\\svn-update-assistant.exe\" --minimized"
        );
    }

    #[test]
    fn needs_update_detects_missing_stale_and_changed_values() {
        let desired = desired_command(Path::new(r"D:\Apps\svn-update-assistant.exe"));
        assert!(needs_update(&desired, None));
        assert!(!needs_update(&desired, Some(&desired)));
        assert!(!needs_update(&desired, Some(&format!("  {desired}  "))));
        assert!(!needs_update(
            &desired,
            Some("\"d:\\apps\\SVN-UPDATE-ASSISTANT.exe\" --minimized")
        ));
        assert!(needs_update(
            &desired,
            Some("\"D:\\Old\\svn-update-assistant.exe\" --minimized")
        ));
        assert!(needs_update(
            &desired,
            Some("\"D:\\Apps\\svn-update-assistant.exe\"")
        ));
    }

    /// Manual registry smoke test. Writes, rewrites (simulating a moved exe),
    /// and removes a test-only value under HKCU Run; the real app value is
    /// never touched.
    #[cfg(windows)]
    #[test]
    #[ignore = "writes to the real HKCU Run key"]
    fn registry_sync_smoke() {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;

        const TEST_VALUE: &str = "SVN Update Assistant (test)";
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);

        // Start clean in case a previous manual run panicked mid-test.
        if let Ok(key) = hkcu.open_subkey_with_flags(RUN_KEY_PATH, winreg::enums::KEY_WRITE) {
            let _ = key.delete_value(TEST_VALUE);
        }

        let first = "\"C:\\Old Location\\svn-update-assistant.exe\" --minimized";
        write_command(RUN_KEY_PATH, TEST_VALUE, first).unwrap();
        let key = hkcu
            .open_subkey_with_flags(RUN_KEY_PATH, winreg::enums::KEY_READ)
            .unwrap();
        assert_eq!(key.get_value::<String, _>(TEST_VALUE).unwrap(), first);

        // Rewriting the same command must be idempotent.
        write_command(RUN_KEY_PATH, TEST_VALUE, first).unwrap();
        assert_eq!(
            key.get_value::<String, _>(TEST_VALUE).unwrap(),
            first,
            "an unchanged command must not be rewritten"
        );

        // A different desired command is the moved-exe heal case.
        let second = "\"D:\\New Location\\svn-update-assistant.exe\" --minimized";
        write_command(RUN_KEY_PATH, TEST_VALUE, second).unwrap();
        assert_eq!(key.get_value::<String, _>(TEST_VALUE).unwrap(), second);

        remove_value(RUN_KEY_PATH, TEST_VALUE).unwrap();
        assert_eq!(
            key.get_value::<String, _>(TEST_VALUE).ok(),
            None,
            "removing the value disables autostart"
        );
    }
}
