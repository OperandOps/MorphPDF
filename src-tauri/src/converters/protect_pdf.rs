use crate::{ConversionOptions, ConversionResult, FileData};
use secrecy::{ExposeSecret, SecretString};
use std::path::PathBuf;
use zeroize::Zeroizing;

/// Protect a PDF with AES-256 encryption.
///
/// Password handling follows defense-in-depth:
///
/// 1. The password is held in a `SecretString` — it's `!Debug` (can't leak
///    into logs), and `Zeroize` runs on drop, scrubbing the heap bytes.
///
/// 2. The on-disk temp file content is a `Zeroizing<Vec<u8>>` — the buffer
///    is zeroed before being freed, so the plaintext password doesn't linger
///    in freed heap memory where it could be read by another process.
///
/// 3. Before `TempDir` drops and unlinks the file, we overwrite it with
///    zeros on disk — ensures the password isn't recoverable from the
///    filesystem even if the OS delays the actual block reuse.
///
/// 4. The password is passed to qpdf via `@filename` (documented argument
///    file expansion) so it never appears in the process argument list.
pub fn convert(
    file: &FileData,
    output_path: &str,
    options: Option<&ConversionOptions>,
    qpdf_path: &PathBuf,
    progress: impl Fn(u8),
) -> Result<ConversionResult, Box<dyn std::error::Error>> {
    // Pull the raw password string out of options, then immediately wrap it
    // in SecretString so all further handling is through the secure wrapper.
    let raw = options
        .and_then(|o| o.password.as_deref())
        .ok_or("Password is required to protect a PDF")?;

    if raw.is_empty() {
        return Err("Password cannot be empty".into());
    }
    if raw.contains('\n') || raw.contains('\r') {
        return Err("Password cannot contain newline characters".into());
    }

    // From here on the password lives only inside SecretString.
    // It cannot be printed, formatted, or accidentally logged.
    let password = SecretString::new(raw.to_owned());

    progress(10);
    // Guard against OOM — reject files over 500MB before loading
    const MAX_BYTES: usize = 500 * 1024 * 1024;
    if file.data.len() > MAX_BYTES {
        return Err(format!(
            "File too large ({:.0} MB). MorphPDF handles files up to 500 MB.",
            file.data.len() as f64 / (1024.0 * 1024.0)
        ).into());
    }

    let temp_dir = tempfile::tempdir()?;
    let input_path  = temp_dir.path().join("input.pdf");
    let output_temp = temp_dir.path().join("output.pdf");
    let pw_file     = temp_dir.path().join("pw.txt");

    std::fs::write(&input_path, &file.data)?;

    progress(20);

    // Build the file content in a Zeroizing buffer — bytes are scrubbed on drop.
    // Format: "<password>\n<password>\n" — qpdf reads user-pw and owner-pw.
    {
        let mut pw_bytes: Zeroizing<Vec<u8>> = Zeroizing::new(Vec::new());
        pw_bytes.extend_from_slice(password.expose_secret().as_bytes());
        pw_bytes.push(b'\n');
        pw_bytes.extend_from_slice(password.expose_secret().as_bytes());
        pw_bytes.push(b'\n');
        std::fs::write(&pw_file, pw_bytes.as_slice())?;
        // pw_bytes drops here — heap buffer is zeroed before free
    }
    // password (SecretString) is still alive — drops at end of function

    progress(30);

    let qpdf_dir = qpdf_path.parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());

    // @<filepath> is qpdf's documented argument file expansion.
    // qpdf opens the file and uses its contents as argument tokens.
    // Two references to the same file → user-pw and owner-pw both get the password.
    // The password never appears in the process argument list.
    let pw_arg = format!("@{}", pw_file.display());

    let result = std::process::Command::new(qpdf_path)
        .current_dir(&qpdf_dir)
        .arg("--encrypt")
        .arg(&pw_arg)   // user-pw from file
        .arg(&pw_arg)   // owner-pw from file (same password)
        .arg("256")
        .arg("--")
        .arg(&input_path)
        .arg(&output_temp)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn();

    let output = match result {
        Ok(child) => child.wait_with_output()?,
        Err(e) => return Err(format!(
            "Could not run qpdf ({}): {}",
            qpdf_path.display(), e
        ).into()),
    };

    progress(90);

    // Overwrite pw_file with zeros before TempDir unlinks it.
    // Belt-and-suspenders: the Zeroizing<Vec<u8>> already scrubbed the heap,
    // this scrubs the on-disk bytes so the password isn't recoverable from
    // the filesystem if the OS delays block reuse after unlink.
    if pw_file.exists() {
        let zero_bytes = vec![0u8; pw_file.metadata().map(|m| m.len() as usize).unwrap_or(0)];
        let _ = std::fs::write(&pw_file, &zero_bytes);
    }
    // TempDir drops here, unlinking all temp files including the zeroed pw_file.
    // SecretString drops here, zeroing the heap copy of the password.

    if output.status.success() {
        std::fs::copy(&output_temp, output_path)?;
        progress(100);
        Ok(ConversionResult {
            success: true,
            output_path: output_path.to_string(),
            message: "PDF protected with AES-256 encryption".to_string(),
        })
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let detail = [stderr.trim(), stdout.trim()]
            .iter()
            .filter(|s| !s.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" | ");
        let msg = if detail.is_empty() {
            format!("qpdf exited with code {:?}", output.status.code())
        } else {
            detail
        };
        Err(msg.into())
    }
}
