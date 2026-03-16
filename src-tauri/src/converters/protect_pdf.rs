use crate::{ConversionOptions, ConversionResult, FileData};
use std::io::Write;
use std::path::PathBuf;

pub fn convert(
    file: &FileData,
    output_path: &str,
    options: Option<&ConversionOptions>,
    qpdf_path: &PathBuf,
    progress: impl Fn(u8),
) -> Result<ConversionResult, Box<dyn std::error::Error>> {
    let password = options
        .and_then(|o| o.password.as_deref())
        .ok_or("Password is required to protect a PDF")?;

    if password.is_empty() {
        return Err("Password cannot be empty".into());
    }

    // Reject passwords containing newlines — they would break stdin protocol
    if password.contains('\n') || password.contains('\r') {
        return Err("Password cannot contain newline characters".into());
    }

    progress(10);

    let temp_dir = tempfile::tempdir()?;
    let input_path = temp_dir.path().join("input.pdf");
    let output_temp = temp_dir.path().join("output.pdf");
    std::fs::write(&input_path, &file.data)?;

    progress(30);

    let qpdf_dir = qpdf_path.parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());

    // Pass password via stdin using --password-file=- (same pattern as unlock_pdf).
    // We send the password once; qpdf uses it for both user and owner password
    // when only one value is provided via --password-file=-.
    // This avoids the fragile @- double-read trick that depends on undocumented qpdf behavior.
    let stdin_payload = format!("{}\n", password);

    let result = std::process::Command::new(qpdf_path)
        .current_dir(&qpdf_dir)
        .arg("--encrypt")
        .arg("--password-file=-")  // read user+owner password from stdin
        .arg("--")                  // end of --encrypt options
        .arg("256")
        .arg("--")
        .arg(&input_path)
        .arg(&output_temp)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn();

    let output = match result {
        Ok(mut child) => {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(stdin_payload.as_bytes());
            }
            child.wait_with_output()?
        }
        Err(e) => return Err(format!(
            "Could not run qpdf ({}): {}",
            qpdf_path.display(), e
        ).into()),
    };

    progress(90);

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
