use crate::{ConversionOptions, ConversionResult, FileData};
use secrecy::{ExposeSecret, SecretString};
use std::io::Write;
use std::path::PathBuf;
use zeroize::Zeroizing;

/// Remove password protection from a PDF.
///
/// Password handling follows the same defense-in-depth as protect_pdf:
///
/// 1. Password held in `SecretString` — `!Debug`, zeroed on drop.
/// 2. Stdin payload built in `Zeroizing<Vec<u8>>` — heap bytes scrubbed on drop.
/// 3. Password passed via stdin (`--password-file=-`) not CLI args — never
///    visible in process listings.
pub fn convert(
    file: &FileData,
    output_path: &str,
    options: Option<&ConversionOptions>,
    qpdf_path: &PathBuf,
    progress: impl Fn(u8),
) -> Result<ConversionResult, Box<dyn std::error::Error>> {
    let raw = options
        .and_then(|o| o.password.as_deref())
        .unwrap_or("");

    if raw.contains('\n') || raw.contains('\r') {
        return Err("Password cannot contain newline characters".into());
    }

    // Wrap in SecretString — !Debug, Zeroize on drop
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

    let temp_dir    = tempfile::tempdir()?;
    let input_path  = temp_dir.path().join("input.pdf");
    let output_temp = temp_dir.path().join("output.pdf");
    std::fs::write(&input_path, &file.data)?;

    progress(30);

    let qpdf_dir = qpdf_path.parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());

    // Build stdin payload in a Zeroizing buffer — scrubbed on drop
    let stdin_payload: Zeroizing<Vec<u8>> = Zeroizing::new({
        let mut v = Vec::new();
        v.extend_from_slice(password.expose_secret().as_bytes());
        v.push(b'\n');
        v
    });

    let result = std::process::Command::new(qpdf_path)
        .current_dir(&qpdf_dir)
        .arg("--decrypt")
        .arg("--password-file=-")
        .arg(&input_path)
        .arg(&output_temp)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn();

    let output = match result {
        Ok(mut child) => {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(stdin_payload.as_slice());
                // stdin closes here — qpdf gets EOF and reads the password
            }
            // stdin_payload drops here — Zeroizing scrubs the heap bytes
            child.wait_with_output()?
        }
        Err(e) => return Err(format!(
            "Could not run qpdf ({}): {}",
            qpdf_path.display(), e
        ).into()),
    };
    // password (SecretString) drops here — heap zeroed

    progress(90);

    if output.status.success() {
        std::fs::copy(&output_temp, output_path)?;
        progress(100);
        Ok(ConversionResult {
            success: true,
            output_path: output_path.to_string(),
            message: "Password protection removed".to_string(),
        })
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let combined = [stderr.trim(), stdout.trim()]
            .iter()
            .filter(|s| !s.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" | ");

        if combined.to_lowercase().contains("password")
            || combined.to_lowercase().contains("invalid") {
            Err("Incorrect password.".into())
        } else if combined.is_empty() {
            Err(format!("qpdf exited with code {:?}", output.status.code()).into())
        } else {
            Err(combined.into())
        }
    }
}
