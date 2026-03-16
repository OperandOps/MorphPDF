// ─────────────────────────────────────────────────────────────────────────────
// MorphPDF — All-in-One PDF Converter & Toolkit
// ─────────────────────────────────────────────────────────────────────────────

#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod converters;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

// ─── Shared Types ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct FileRef {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone)]
pub struct FileData {
    pub name: String,
    pub data: Vec<u8>,
}

/// Load files from disk, checking size on disk before reading into memory.
/// This is the real OOM guard — the per-converter checks are a second line of
/// defense but can't prevent the allocation that already happened during load.
fn load_refs(refs: &[FileRef]) -> Result<Vec<FileData>, String> {
    const MAX_BYTES: u64 = 500 * 1024 * 1024; // 500 MB
    refs.iter()
        .map(|r| {
            let meta = std::fs::metadata(&r.path)
                .map_err(|e| format!("Cannot access '{}': {}", r.name, e))?;
            if meta.len() > MAX_BYTES {
                return Err(format!(
                    "'{}' is too large ({:.0} MB). MorphPDF handles files up to 500 MB.",
                    r.name,
                    meta.len() as f64 / (1024.0 * 1024.0)
                ));
            }
            std::fs::read(&r.path)
                .map(|data| FileData { name: r.name.clone(), data })
                .map_err(|e| format!("Could not read '{}': {}", r.name, e))
        })
        .collect()
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ConversionOptions {
    #[serde(default)] pub page_size: Option<String>,
    #[serde(default)] pub orientation: Option<String>,
    #[serde(default)] pub quality: Option<String>,
    #[serde(default)] pub format: Option<String>,
    #[serde(default)] pub dpi: Option<String>,
    #[serde(default)] pub password: Option<String>,
    #[serde(default)] pub pages: Option<String>,
    #[serde(default)] pub rotation: Option<i32>,
    #[serde(default)] pub compress_level: Option<String>,
    #[serde(default)] pub watermark_text: Option<String>,
    #[serde(default)] pub opacity: Option<String>,
    #[serde(default)] pub position: Option<String>,
    #[serde(default)] pub start_number: Option<i32>,
    #[serde(default)] pub template: Option<String>,
    #[serde(default)] pub page_count: Option<i32>,
    #[serde(default)] pub doc_title: Option<String>,
    #[serde(default)] pub page_order: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ConversionResult {
    pub success: bool,
    pub output_path: String,
    pub message: String,
}

// ─── Helpers ──────────────────────────────────────────────────────────────────

fn require_refs(refs: &[FileRef]) -> Result<(), String> {
    if refs.is_empty() { Err("No files provided".into()) } else { Ok(()) }
}

/// Build a progress closure that emits Tauri events to the frontend.
/// Clones the window so the closure is 'static.
fn make_progress(window: &tauri::Window) -> impl Fn(u8) {
    let w = window.clone();
    move |p: u8| { let _ = w.emit("morph-progress", p); }
}

/// Resolve the bundled qpdf binary path.
/// Returns the full PathBuf so callers can also set the working directory
/// to the same folder — required on Windows so DLLs are found.
fn resolve_qpdf(app: &tauri::AppHandle) -> std::path::PathBuf {
    let bin_name = if cfg!(target_os = "windows") { "qpdf.exe" } else { "qpdf" };

    // Check Tauri resource dir (where externalBin lands in production)
    if let Some(path) = app.path_resolver().resolve_resource(format!("binaries/{}", bin_name)) {
        if path.exists() {
            return path;
        }
    }

    // Dev fallback — also check src-tauri/binaries relative to the manifest dir
    let dev_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("binaries")
        .join(format!("qpdf-{}.exe", std::env::consts::ARCH)
            .replace("x86_64", "x86_64-pc-windows-msvc"));

    if dev_path.exists() {
        return dev_path;
    }

    // Last resort: system PATH
    std::path::PathBuf::from(bin_name)
}

/// Resolve the bundled pdftoppm binary path.
/// Same pattern as resolve_qpdf — uses AppHandle for production,
/// falls back to dev binaries dir, then system PATH.
fn resolve_pdftoppm(app: &tauri::AppHandle) -> std::path::PathBuf {
    let bin_name = if cfg!(target_os = "windows") { "pdftoppm.exe" } else { "pdftoppm" };

    // Production: Tauri places externalBin next to the app resource dir
    if let Some(path) = app.path_resolver().resolve_resource(format!("binaries/{}", bin_name)) {
        if path.exists() {
            return path;
        }
    }

    // Dev fallback — src-tauri/binaries with target triple naming
    let triple = if cfg!(target_os = "windows") {
        "x86_64-pc-windows-msvc"
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") { "aarch64-apple-darwin" } else { "x86_64-apple-darwin" }
    } else {
        "x86_64-unknown-linux-gnu"
    };
    let ext = if cfg!(target_os = "windows") { ".exe" } else { "" };
    let dev_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("binaries")
        .join(format!("pdftoppm-{}{}", triple, ext));

    if dev_path.exists() {
        return dev_path;
    }

    // Last resort: system PATH
    std::path::PathBuf::from(bin_name)
}

// ─── Conversion Commands ──────────────────────────────────────────────────────

#[tauri::command]
async fn convert_docx_to_pdf(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    require_refs(&file_refs)?;
    let files = load_refs(&file_refs)?;
    let progress = make_progress(&window);
    converters::docx_to_pdf::convert(&files[0], &output_path, options.as_ref(), progress)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn convert_pdf_to_docx(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    require_refs(&file_refs)?;
    let files = load_refs(&file_refs)?;
    let progress = make_progress(&window);
    converters::pdf_to_docx::convert(&files[0], &output_path, options.as_ref(), progress)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn convert_images_to_pdf(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    require_refs(&file_refs)?;
    let files = load_refs(&file_refs)?;
    let progress = make_progress(&window);
    converters::images_to_pdf::convert(&files, &output_path, options.as_ref(), progress)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn convert_pdf_to_images(
    window: tauri::Window,
    app_handle: tauri::AppHandle,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    require_refs(&file_refs)?;
    let files = load_refs(&file_refs)?;
    let progress = make_progress(&window);
    let pdftoppm_path = resolve_pdftoppm(&app_handle);
    converters::pdf_to_images::convert(&files[0], &output_path, options.as_ref(), &pdftoppm_path, progress)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn merge_pdfs(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    if file_refs.len() < 2 { return Err("Need at least 2 PDF files to merge".into()); }
    let files = load_refs(&file_refs)?;
    let progress = make_progress(&window);
    converters::merge_pdfs::convert(&files, &output_path, options.as_ref(), progress)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn split_pdf(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    require_refs(&file_refs)?;
    let files = load_refs(&file_refs)?;
    let progress = make_progress(&window);
    converters::split_pdf::convert(&files[0], &output_path, options.as_ref(), progress)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn compress_pdf(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    require_refs(&file_refs)?;
    let files = load_refs(&file_refs)?;
    let progress = make_progress(&window);
    converters::compress_pdf::convert(&files[0], &output_path, options.as_ref(), progress)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn rotate_pdf(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    require_refs(&file_refs)?;
    let files = load_refs(&file_refs)?;
    let progress = make_progress(&window);
    converters::rotate_pdf::convert(&files[0], &output_path, options.as_ref(), progress)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn protect_pdf(
    window: tauri::Window,
    app_handle: tauri::AppHandle,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    require_refs(&file_refs)?;
    let files = load_refs(&file_refs)?;
    let qpdf_path = resolve_qpdf(&app_handle);
    let progress = make_progress(&window);
    converters::protect_pdf::convert(&files[0], &output_path, options.as_ref(), &qpdf_path, progress)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn unlock_pdf(
    window: tauri::Window,
    app_handle: tauri::AppHandle,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    require_refs(&file_refs)?;
    let files = load_refs(&file_refs)?;
    let qpdf_path = resolve_qpdf(&app_handle);
    let progress = make_progress(&window);
    converters::unlock_pdf::convert(&files[0], &output_path, options.as_ref(), &qpdf_path, progress)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn create_pdf(
    window: tauri::Window,
    output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    let progress = make_progress(&window);
    converters::create_pdf::create(&output_path, options.as_ref(), progress)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn watermark_pdf(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    require_refs(&file_refs)?;
    let files = load_refs(&file_refs)?;
    let progress = make_progress(&window);
    converters::watermark_pdf::convert(&files[0], &output_path, options.as_ref(), progress)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn redact_pdf(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    require_refs(&file_refs)?;
    let files = load_refs(&file_refs)?;
    let progress = make_progress(&window);
    converters::redact_pdf::convert(&files[0], &output_path, options.as_ref(), progress)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn add_page_numbers(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    require_refs(&file_refs)?;
    let files = load_refs(&file_refs)?;
    let progress = make_progress(&window);
    converters::add_page_numbers::convert(&files[0], &output_path, options.as_ref(), progress)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn manage_pages(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    require_refs(&file_refs)?;
    let files = load_refs(&file_refs)?;
    let progress = make_progress(&window);
    converters::manage_pages::convert(&files[0], &output_path, options.as_ref(), progress)
        .map_err(|e| e.to_string())
}

// ─── Utilities ────────────────────────────────────────────────────────────────

#[tauri::command]
async fn show_in_folder(path: String) -> Result<(), String> {
    let path = PathBuf::from(&path);
    let folder = path.parent().unwrap_or(&path);
    #[cfg(target_os = "windows")]
    { std::process::Command::new("explorer").arg(folder).spawn().map_err(|e| e.to_string())?; }
    #[cfg(target_os = "macos")]
    { std::process::Command::new("open").arg(folder).spawn().map_err(|e| e.to_string())?; }
    #[cfg(target_os = "linux")]
    { std::process::Command::new("xdg-open").arg(folder).spawn().map_err(|e| e.to_string())?; }
    Ok(())
}

#[tauri::command]
async fn get_pdf_info(file_refs: Vec<FileRef>) -> Result<serde_json::Value, String> {
    require_refs(&file_refs)?;
    let files = load_refs(&file_refs)?;
    converters::pdf_info::get_info(&files[0]).map_err(|e| e.to_string())
}

/// Check whether the bundled (or system) qpdf is available.
#[tauri::command]
async fn check_qpdf(app_handle: tauri::AppHandle) -> bool {
    let path = resolve_qpdf(&app_handle);
    let dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    std::process::Command::new(&path)
        .current_dir(&dir)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

// ─── Entry Point ──────────────────────────────────────────────────────────────

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            convert_docx_to_pdf, convert_pdf_to_docx,
            convert_images_to_pdf, convert_pdf_to_images,
            merge_pdfs, split_pdf, compress_pdf, rotate_pdf,
            protect_pdf, unlock_pdf,
            create_pdf, watermark_pdf, redact_pdf, add_page_numbers, manage_pages,
            show_in_folder, get_pdf_info, check_qpdf,
        ])
        .run(tauri::generate_context!())
        .expect("error while running MorphPDF");
}
