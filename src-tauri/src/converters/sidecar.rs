//! Finding and running the bundled qpdf and pdftoppm programs.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Tauri installs `externalBin` programs next to the app's own executable on
/// every platform (and copies them there for `tauri dev`). There is no fallback
/// to PATH on purpose: it would hide a broken package on a developer's machine.
pub fn locate(name: &str) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("Could not locate MorphPDF: {e}"))?;
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let path = exe.with_file_name(&file);
    if path.is_file() {
        Ok(path)
    } else {
        Err(format!("MorphPDF's {file} component is missing. Please reinstall MorphPDF."))
    }
}

/// A command for a bundled program, ready for arguments.
pub fn command(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);

    // Stop a console window flashing up behind the app.
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    // The bundled fontconfig looks for settings where it was built, not where
    // it is installed. Without this, text using non-embedded fonts disappears.
    #[cfg(target_os = "macos")]
    if let Some(contents) = program.parent().and_then(Path::parent) {
        let conf = contents.join("Resources/fonts.conf");
        if conf.is_file() {
            cmd.env("FONTCONFIG_FILE", conf);
        }
    }
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("FONTCONFIG_FILE").is_none() && Path::new("/etc/fonts/fonts.conf").is_file() {
            cmd.env("FONTCONFIG_FILE", "/etc/fonts/fonts.conf");
        }
        // The .deb and .rpm install the libraries in different folders, and an
        // AppImage points LD_LIBRARY_PATH at its own copies. Be explicit.
        let usr = program.parent().and_then(Path::parent);
        let dirs = ["lib/morph-pdf/lib", "lib/morph-pdf/binaries/lib"];
        if let Some(lib) = usr.and_then(|u| dirs.iter().map(|d| u.join(d)).find(|d| d.is_dir())) {
            cmd.env("LD_LIBRARY_PATH", lib);
        }
    }
    cmd
}

/// qpdf exits with 3 when it succeeded but had warnings about the input.
pub fn qpdf_succeeded(status: &std::process::ExitStatus) -> bool {
    matches!(status.code(), Some(0) | Some(3))
}
