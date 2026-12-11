/**
 * Purpose: Guarding that the built executable is a GUI-subsystem binary.
 * Responsibility: Reading the PE optional header of the compiled
 * `svn-update-assistant` exe and asserting its Subsystem field is
 * WINDOWS_GUI (2), so double-clicking the exe never opens a terminal.
 * Flow: Cargo sets `CARGO_BIN_EXE_svn-update-assistant` for integration
 * tests; the test only inspects bytes, it never launches the app.
 */
/// Reads a little-endian u16 at `offset`.
fn read_u16(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

/// Reads a little-endian u32 at `offset`.
fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

/// Extracts the PE Subsystem value (offset 68 in both PE32 and PE32+
/// optional headers): 2 = WINDOWS_GUI, 3 = WINDOWS_CUI (console).
fn pe_subsystem(path: &str) -> Option<u16> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 64 || bytes[0] != b'M' || bytes[1] != b'Z' {
        return None;
    }
    let pe_offset = read_u32(&bytes, 0x3C) as usize;
    if bytes.len() < pe_offset + 24 || &bytes[pe_offset..pe_offset + 4] != b"PE\0\0" {
        return None;
    }
    // Optional header starts after the 4-byte signature + 20-byte COFF header.
    let optional_header = pe_offset + 24;
    let subsystem_offset = optional_header + 68;
    if bytes.len() <= subsystem_offset + 1 {
        return None;
    }
    Some(read_u16(&bytes, subsystem_offset))
}

#[test]
fn executable_is_a_windows_gui_binary_not_a_console_binary() {
    let exe = env!("CARGO_BIN_EXE_svn-update-assistant");
    let subsystem =
        pe_subsystem(exe).unwrap_or_else(|| panic!("could not parse PE headers of {exe}"));
    assert_eq!(
        subsystem, 2,
        "{exe} has PE subsystem {subsystem}; expected 2 (WINDOWS_GUI). \
         A console subsystem ({exe} would open a terminal window) is \
         caused by a missing `#![windows_subsystem = \"windows\"]` in src/main.rs."
    );
}
