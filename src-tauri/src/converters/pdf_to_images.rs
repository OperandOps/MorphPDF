use super::sidecar;
use crate::{ConversionOptions, ConversionResult, FileData};
use std::fs;
use std::io::Write;
use std::path::Path;
use zip::write::FileOptions;
use zip::ZipWriter;

/// Render every page with the bundled pdftoppm and pack the images in a ZIP.
pub fn convert(
    file: &FileData,
    output_path: &str,
    options: Option<&ConversionOptions>,
    pdftoppm_path: &Path,
    progress: impl Fn(u8),
) -> Result<ConversionResult, Box<dyn std::error::Error>> {
    let format = options.and_then(|o| o.format.as_deref()).unwrap_or("png");
    let dpi = options
        .and_then(|o| o.dpi.as_deref())
        .and_then(|d| d.parse::<u32>().ok())
        .unwrap_or(150)
        .clamp(36, 1200);

    progress(10);
    let temp_dir = tempfile::tempdir()?;
    let pdf_path = temp_dir.path().join("input.pdf");
    fs::write(&pdf_path, &file.data)?;
    let images_dir = temp_dir.path().join("pages");
    fs::create_dir_all(&images_dir)?;
    progress(20);

    let output = sidecar::command(pdftoppm_path)
        .arg("-r")
        .arg(dpi.to_string())
        .arg(if format == "jpg" { "-jpeg" } else { "-png" })
        .arg(&pdf_path)
        .arg(images_dir.join("page"))
        .output()
        .map_err(|e| format!("Could not run pdftoppm ({}): {}", pdftoppm_path.display(), e))?;

    let page_count = fs::read_dir(&images_dir)?.count();
    if !output.status.success() || page_count == 0 {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("Incorrect password") {
            return Err("This PDF needs a password. Remove it with Unlock PDF first.".into());
        }
        let first = stderr.lines().find(|l| !l.trim().is_empty()).unwrap_or("no pages were rendered");
        return Err(format!("This PDF could not be converted to images. ({first})").into());
    }

    progress(70);

    // Package all images into a ZIP
    let zip_file = fs::File::create(output_path)?;
    let mut zip = ZipWriter::new(zip_file);
    let zip_opts = FileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let mut entries: Vec<_> = fs::read_dir(&images_dir)?
        .filter_map(|e| e.ok())
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            name.ends_with(".png") || name.ends_with(".jpg") || name.ends_with(".jpeg")
        })
        .collect();
    entries.sort_by_key(|e| e.file_name());

    for entry in &entries {
        let name = entry.file_name().to_string_lossy().to_string();
        let data = fs::read(entry.path())?;
        zip.start_file(&name, zip_opts)?;
        zip.write_all(&data)?;
    }

    zip.finish()?;
    progress(100);

    Ok(ConversionResult {
        success: true,
        output_path: output_path.to_string(),
        message: format!(
            "Extracted {} page{} as {} images",
            page_count,
            if page_count > 1 { "s" } else { "" },
            format.to_uppercase()
        ),
    })
}
