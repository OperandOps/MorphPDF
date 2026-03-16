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
        .unwrap_or("");

    // Reject passwords containing newlines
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

    // Pass password via stdin — not as a CLI arg — to avoid process list exposure.
    // qpdf reads password from stdin line 1 when --password-file=- is used.
    let stdin_payload = format!("{}\n", password);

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

        if combined.to_lowercase().contains("password") || combined.to_lowercase().contains("invalid") {
            Err("Incorrect password.".into())
        } else if combined.is_empty() {
            Err(format!("qpdf exited with code {:?}", output.status.code()).into())
        } else {
            Err(combined.into())
        }
    }
}
