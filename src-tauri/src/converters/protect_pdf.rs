use super::{pdf_util, sidecar};
use crate::{ConversionOptions, ConversionResult, FileData};
use secrecy::{ExposeSecret, SecretString};
use std::path::Path;
use zeroize::Zeroizing;

/// Protect a PDF with AES-256 encryption.
///
/// The password reaches qpdf through an argument file in a private temp folder,
/// so it never shows up in the system's process list. qpdf turns every line of
/// that file into exactly one argument, so the whole `--encrypt ... --` block
/// goes in, one option per line. The `--user-password=` form keeps passwords
/// that begin with `-` or `@` from being read as options.
///
/// The temp file is deleted when the job ends. Overwriting it first is best
/// effort only: SSDs and journaling file systems may keep old blocks.
pub fn convert(
    file: &FileData,
    output_path: &str,
    options: Option<&ConversionOptions>,
    qpdf_path: &Path,
    progress: impl Fn(u8),
) -> Result<ConversionResult, Box<dyn std::error::Error>> {
    let raw = options
        .and_then(|o| o.password.as_deref())
        .ok_or("Password is required to protect a PDF")?;
    if raw.is_empty() {
        return Err("Password cannot be empty".into());
    }
    if raw.contains('\n') || raw.contains('\r') {
        return Err("Password cannot contain newline characters".into());
    }
    let password = SecretString::new(raw.to_owned());

    progress(10);
    if file.data.len() > pdf_util::MAX_BYTES {
        return Err("File too large. MorphPDF handles files up to 500 MB.".into());
    }

    let temp_dir = tempfile::tempdir()?;
    let input_path = temp_dir.path().join("input.pdf");
    let output_temp = temp_dir.path().join("output.pdf");
    let args_file = temp_dir.path().join("args.txt");
    std::fs::write(&input_path, &file.data)?;
    progress(20);

    let args = Zeroizing::new(format!(
        "--encrypt\n--user-password={0}\n--owner-password={0}\n--bits=256\n--\n",
        password.expose_secret()
    ));
    std::fs::write(&args_file, args.as_bytes())?;
    progress(30);

    let output = sidecar::command(qpdf_path)
        .arg(format!("@{}", args_file.display()))
        .arg(&input_path)
        .arg(&output_temp)
        .stdin(std::process::Stdio::null())
        .output();
    let _ = std::fs::write(&args_file, vec![0u8; args.len()]);
    let output = output.map_err(|e| format!("Could not run qpdf ({}): {}", qpdf_path.display(), e))?;
    progress(90);

    if !sidecar::qpdf_succeeded(&output.status) {
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        if stderr.contains("invalid password") {
            return Err("This PDF already has a password. Remove it with Unlock PDF first.".into());
        }
        let first = stderr.lines().find(|l| !l.trim().is_empty()).unwrap_or("unknown error");
        return Err(format!("This PDF could not be protected. ({first})").into());
    }

    std::fs::copy(&output_temp, output_path)?;
    progress(100);
    Ok(ConversionResult {
        success: true,
        output_path: output_path.to_string(),
        message: "PDF protected with AES-256 encryption".to_string(),
    })
}
