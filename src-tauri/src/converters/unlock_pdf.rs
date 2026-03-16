use crate::{ConversionOptions, ConversionResult, FileData};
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

    progress(10);

    let temp_dir = tempfile::tempdir()?;
    let input_path = temp_dir.path().join("input.pdf");
    let output_temp = temp_dir.path().join("output.pdf");
    std::fs::write(&input_path, &file.data)?;

    progress(30);

    // Set working directory to the qpdf folder so Windows finds the DLLs
    let qpdf_dir = qpdf_path.parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());

    let result = std::process::Command::new(qpdf_path)
        .current_dir(&qpdf_dir)
        .arg("--decrypt")
        .arg(format!("--password={}", password))
        .arg(&input_path)
        .arg(&output_temp)
        .output();

    progress(90);

    match result {
        Ok(output) if output.status.success() => {
            std::fs::copy(&output_temp, output_path)?;
            progress(100);
            Ok(ConversionResult {
                success: true,
                output_path: output_path.to_string(),
                message: "Password protection removed".to_string(),
            })
        }
        Ok(output) => {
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
        Err(e) => Err(format!(
            "Could not run qpdf ({}): {}",
            qpdf_path.display(), e
        ).into()),
    }
}
