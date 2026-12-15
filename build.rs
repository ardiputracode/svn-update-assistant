/**
 * Purpose: Embedding the custom app icon and version information into the
 * built Windows executable so Explorer, the taskbar, and the installer show
 * the SVN Update Assistant branding.
 * Responsibility: Configuring `winresource` with `assets/app.ico` and the
 * product/file version strings derived from the crate version.
 * Flow: Cargo runs this script before compiling; on Windows it generates and
 * links the resource file, on other platforms it does nothing.
 */

/// Packs a `major.minor.patch` crate version into the 64-bit version value
/// Windows expects (`major.minor.patch.0`).
fn packed_version() -> u64 {
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string());
    let mut parts = [0u64; 4];
    for (index, part) in version.split('.').take(3).enumerate() {
        parts[index] = part.parse().unwrap_or(0);
    }
    ((parts[0] & 0xffff) << 48)
        | ((parts[1] & 0xffff) << 32)
        | ((parts[2] & 0xffff) << 16)
        | (parts[3] & 0xffff)
}

fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() != "windows" {
        return;
    }

    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("assets/app.ico")
        .set("ProductName", "SVN Update Assistant")
        .set("FileDescription", "SVN Update Assistant")
        .set("InternalName", "svn-update-assistant.exe")
        .set("OriginalFilename", "svn-update-assistant.exe")
        .set("LegalCopyright", "Copyright (c) 2026 Ardi Putra")
        .set_version_info(winresource::VersionInfo::FILEVERSION, packed_version())
        .set_version_info(winresource::VersionInfo::PRODUCTVERSION, packed_version());
    if let Err(err) = resource.compile() {
        // A missing resource compiler must not break the build on machines
        // without the Windows SDK; the icon/version info is then absent.
        println!("cargo:warning=winresource compile failed: {err}");
    }
}
