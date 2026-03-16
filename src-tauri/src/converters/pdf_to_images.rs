use crate::{ConversionOptions, ConversionResult, FileData};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use zip::write::FileOptions;
use zip::ZipWriter;

/// Convert PDF pages to images.
///
/// `pdftoppm_path` is resolved by the caller via `resolve_pdftoppm()` in main.rs
/// using Tauri's AppHandle — same pattern as qpdf. This ensures correct resolution
/// across all platforms including macOS app bundles and Linux installs.
///
/// Strategy (in order of preference):
/// 1. Bundled pdftoppm via resolved path
/// 2. System pdftoppm / mutool / ghostscript — dev / custom installs
/// 3. Embedded image extraction — fallback for image-only PDFs
pub fn convert(
    file: &FileData,
    output_path: &str,
    options: Option<&ConversionOptions>,
    pdftoppm_path: &PathBuf,
    progress: impl Fn(u8),
) -> Result<ConversionResult, Box<dyn std::error::Error>> {
    let format = options.and_then(|o| o.format.as_deref()).unwrap_or("png");
    let dpi: u32 = options
        .and_then(|o| o.dpi.as_deref())
        .unwrap_or("150")
        .parse()
        .unwrap_or(150);

    progress(10);
    let temp_dir = tempfile::tempdir()?;
    let pdf_path = temp_dir.path().join("input.pdf");
    fs::write(&pdf_path, &file.data)?;

    let images_dir = temp_dir.path().join("pages");
    fs::create_dir_all(&images_dir)?;

    progress(20);

    let render_result =
        // 1. Try the AppHandle-resolved bundled binary first
        try_pdftoppm_path(pdftoppm_path, &pdf_path, &images_dir, format, dpi)
        // 2. System PATH pdftoppm
        .or_else(|_| try_pdftoppm_path(&PathBuf::from("pdftoppm"), &pdf_path, &images_dir, format, dpi))
        // 3. mutool
        .or_else(|_| try_mutool(&pdf_path, &images_dir, format, dpi))
        // 4. ghostscript
        .or_else(|_| try_ghostscript(&pdf_path, &images_dir, format, dpi));

    let (page_count, fallback_warning) = match render_result {
        Ok(count) => (count, false),
        Err(_) => {
            // Last resort: extract raw embedded images
            let count = extract_embedded_images(&file.data, &images_dir)?;
            if count == 0 {
                return Err(
                    "Could not render this PDF to images.\n\n\
                     If you built MorphPDF yourself, make sure pdftoppm is placed in \
                     src-tauri/binaries/ (see the README there for download links)."
                        .into(),
                );
            }
            (count, true)
        }
    };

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
        message: if fallback_warning {
            format!(
                "Extracted {} embedded image{} as {} — note: page renderer was unavailable so only \
                 images embedded in the PDF were extracted, not full page renders",
                page_count,
                if page_count > 1 { "s" } else { "" },
                format.to_uppercase()
            )
        } else {
            format!(
                "Extracted {} page{} as {} images",
                page_count,
                if page_count > 1 { "s" } else { "" },
                format.to_uppercase()
            )
        },
    })
}

// ─── Renderer functions ───────────────────────────────────────────────────────

fn try_pdftoppm_path(
    binary: &Path,
    pdf: &Path,
    out_dir: &Path,
    fmt: &str,
    dpi: u32,
) -> Result<usize, Box<dyn std::error::Error>> {
    let prefix = out_dir.join("page");

    // Set working dir to binary's folder so DLLs are found on Windows
    let bin_dir = binary.parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());

    let output = Command::new(binary)
        .current_dir(&bin_dir)
        .arg("-r").arg(dpi.to_string())
        .arg(if fmt == "jpg" { "-jpeg" } else { "-png" })
        .arg(pdf)
        .arg(&prefix)
        .output()?;

    if !output.status.success() {
        return Err(format!(
            "pdftoppm failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ).into());
    }

    count_images(out_dir)
}

fn try_mutool(
    pdf: &Path,
    out_dir: &Path,
    fmt: &str,
    dpi: u32,
) -> Result<usize, Box<dyn std::error::Error>> {
    let pattern = out_dir.join(format!("page-%d.{}", fmt));
    let output = Command::new("mutool")
        .arg("draw")
        .arg("-o").arg(pattern.to_string_lossy().as_ref())
        .arg("-r").arg(dpi.to_string())
        .arg(pdf)
        .output()?;

    if !output.status.success() { return Err("mutool failed".into()); }
    count_images(out_dir)
}

fn try_ghostscript(
    pdf: &Path,
    out_dir: &Path,
    fmt: &str,
    dpi: u32,
) -> Result<usize, Box<dyn std::error::Error>> {
    let device = if fmt == "jpg" { "jpeg" } else { "png16m" };
    let ext    = if fmt == "jpg" { "jpg"  } else { "png" };
    let gs     = if cfg!(target_os = "windows") { "gswin64c" } else { "gs" };
    let pattern = out_dir.join(format!("page-%03d.{}", ext));

    let output = Command::new(gs)
        .args(["-dBATCH", "-dNOPAUSE", "-dQUIET"])
        .arg(format!("-sDEVICE={}", device))
        .arg(format!("-r{}", dpi))
        .arg(format!("-sOutputFile={}", pattern.to_string_lossy()))
        .arg(pdf)
        .output()?;

    if !output.status.success() { return Err("ghostscript failed".into()); }
    count_images(out_dir)
}

fn count_images(dir: &Path) -> Result<usize, Box<dyn std::error::Error>> {
    let count = fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            n.ends_with(".png") || n.ends_with(".jpg") || n.ends_with(".jpeg")
        })
        .count();

    if count == 0 { Err("No images generated".into()) } else { Ok(count) }
}

/// Fallback: extract embedded images directly from PDF stream objects.
fn extract_embedded_images(
    data: &[u8],
    out_dir: &Path,
) -> Result<usize, Box<dyn std::error::Error>> {
    let doc = lopdf::Document::load_mem(data)?;
    let mut count = 0_usize;

    for (_, object) in doc.objects.iter() {
        if let lopdf::Object::Stream(ref stream) = object {
            let dict = &stream.dict;

            let is_image = dict.get(b"Subtype").ok()
                .map(|v| matches!(v, lopdf::Object::Name(n) if n.as_slice() == b"Image"))
                .unwrap_or(false);
            if !is_image { continue; }

            let width  = dict.get(b"Width").ok().and_then(|v| v.as_i64().ok()).unwrap_or(0) as u32;
            let height = dict.get(b"Height").ok().and_then(|v| v.as_i64().ok()).unwrap_or(0) as u32;
            if width == 0 || height == 0 { continue; }

            let cs_name = dict.get(b"ColorSpace").ok().and_then(|v| {
                if let lopdf::Object::Name(n) = v { Some(n.clone()) } else { None }
            });
            let is_gray = cs_name.as_deref() == Some(b"DeviceGray");
            let is_rgb  = cs_name.as_deref() == Some(b"DeviceRGB");
            if !is_gray && !is_rgb { continue; }

            let Ok(raw) = stream.decompressed_content() else { continue; };

            let img_opt: Option<::image::DynamicImage> = if is_gray {
                ::image::GrayImage::from_raw(width, height, raw).map(::image::DynamicImage::ImageLuma8)
            } else {
                ::image::RgbImage::from_raw(width, height, raw).map(::image::DynamicImage::ImageRgb8)
            };

            if let Some(img) = img_opt {
                count += 1;
                img.save(out_dir.join(format!("image-{:03}.png", count)))?;
            }
        }
    }

    Ok(count)
}
