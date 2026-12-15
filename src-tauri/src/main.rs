// ─────────────────────────────────────────────────────────────────────────────
// MorphPDF — All-in-One PDF Converter & Toolkit
// ─────────────────────────────────────────────────────────────────────────────

#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod converters;

use converters::sidecar;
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

// No Debug: this holds the password, so it must not be printable.
#[derive(Clone, Deserialize, Default)]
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

type ConvertResult = Result<ConversionResult, Box<dyn std::error::Error>>;

/// Run a job on its own thread. A PDF parser that panics on a damaged file then
/// ends this job with an error instead of closing the app, and the large stack
/// leaves room for files with very deeply nested objects.
fn guarded<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, Box<dyn std::error::Error>> + Send + 'static,
) -> Result<T, String> {
    std::thread::Builder::new()
        .stack_size(512 * 1024 * 1024)
        .spawn(move || job().map_err(|e| e.to_string()))
        .map_err(|e| format!("Could not start the job: {e}"))?
        .join()
        .unwrap_or_else(|_| Err("This file could not be processed. It may be damaged.".into()))
}

/// Load the files, then run a converter on them.
fn run_job(
    window: tauri::Window,
    refs: Vec<FileRef>,
    job: impl FnOnce(Vec<FileData>, &dyn Fn(u8)) -> ConvertResult + Send + 'static,
) -> Result<ConversionResult, String> {
    require_refs(&refs)?;
    guarded(move || {
        let files = load_refs(&refs)?;
        job(files, &make_progress(&window))
    })
}

// ─── Conversion Commands ──────────────────────────────────────────────────────

#[tauri::command]
async fn convert_docx_to_pdf(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    run_job(window, file_refs, move |f, p| {
        converters::docx_to_pdf::convert(&f[0], &output_path, options.as_ref(), p)
    })
}

#[tauri::command]
async fn convert_pdf_to_docx(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    run_job(window, file_refs, move |f, p| {
        converters::pdf_to_docx::convert(&f[0], &output_path, options.as_ref(), p)
    })
}

#[tauri::command]
async fn convert_images_to_pdf(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    run_job(window, file_refs, move |f, p| {
        converters::images_to_pdf::convert(&f, &output_path, options.as_ref(), p)
    })
}

#[tauri::command]
async fn merge_pdfs(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    run_job(window, file_refs, move |f, p| {
        converters::merge_pdfs::convert(&f, &output_path, options.as_ref(), p)
    })
}

#[tauri::command]
async fn split_pdf(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    run_job(window, file_refs, move |f, p| {
        converters::split_pdf::convert(&f[0], &output_path, options.as_ref(), p)
    })
}

#[tauri::command]
async fn compress_pdf(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    run_job(window, file_refs, move |f, p| {
        converters::compress_pdf::convert(&f[0], &output_path, options.as_ref(), p)
    })
}

#[tauri::command]
async fn rotate_pdf(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    run_job(window, file_refs, move |f, p| {
        converters::rotate_pdf::convert(&f[0], &output_path, options.as_ref(), p)
    })
}

#[tauri::command]
async fn watermark_pdf(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    run_job(window, file_refs, move |f, p| {
        converters::watermark_pdf::convert(&f[0], &output_path, options.as_ref(), p)
    })
}

#[tauri::command]
async fn redact_pdf(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    run_job(window, file_refs, move |f, p| {
        converters::redact_pdf::convert(&f[0], &output_path, options.as_ref(), p)
    })
}

#[tauri::command]
async fn add_page_numbers(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    run_job(window, file_refs, move |f, p| {
        converters::add_page_numbers::convert(&f[0], &output_path, options.as_ref(), p)
    })
}

#[tauri::command]
async fn manage_pages(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    run_job(window, file_refs, move |f, p| {
        converters::manage_pages::convert(&f[0], &output_path, options.as_ref(), p)
    })
}

#[tauri::command]
async fn convert_pdf_to_images(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    let program = sidecar::locate("pdftoppm")?;
    run_job(window, file_refs, move |f, p| {
        converters::pdf_to_images::convert(&f[0], &output_path, options.as_ref(), &program, p)
    })
}

#[tauri::command]
async fn protect_pdf(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    let program = sidecar::locate("qpdf")?;
    run_job(window, file_refs, move |f, p| {
        converters::protect_pdf::convert(&f[0], &output_path, options.as_ref(), &program, p)
    })
}

#[tauri::command]
async fn unlock_pdf(
    window: tauri::Window,
    file_refs: Vec<FileRef>, output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    let program = sidecar::locate("qpdf")?;
    run_job(window, file_refs, move |f, p| {
        converters::unlock_pdf::convert(&f[0], &output_path, options.as_ref(), &program, p)
    })
}

#[tauri::command]
async fn create_pdf(
    window: tauri::Window,
    output_path: String, options: Option<ConversionOptions>,
) -> Result<ConversionResult, String> {
    guarded(move || {
        converters::create_pdf::create(&output_path, options.as_ref(), make_progress(&window))
    })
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
    guarded(move || converters::pdf_info::get_info(&load_refs(&file_refs)?[0]))
}

// ─── Updates ──────────────────────────────────────────────────────────────────
// Nothing here runs by itself. MorphPDF only goes online when the user clicks
// the update button.

#[derive(Debug, Serialize)]
struct UpdateInfo {
    available: bool,
    version: String,
    /// False for .deb and .rpm installs, which Tauri cannot update in place.
    can_install: bool,
}

fn updater(app: &tauri::AppHandle) -> tauri::updater::UpdateBuilder<tauri::Wry> {
    let builder = app.updater();
    // latest.json lists both Windows installers. Ask for the one this copy came
    // from, or the update would be installed next to it as a second copy.
    #[cfg(target_os = "windows")]
    let builder = {
        let nsis = std::env::current_exe().is_ok_and(|exe| exe.with_file_name("uninstall.exe").is_file());
        builder.target(if nsis { "windows-x86_64-nsis" } else { "windows-x86_64-msi" })
    };
    builder
}

#[tauri::command]
async fn check_for_update(app_handle: tauri::AppHandle) -> Result<UpdateInfo, String> {
    let update = updater(&app_handle).check().await.map_err(|e| e.to_string())?;
    Ok(UpdateInfo {
        available: update.is_update_available(),
        version: update.latest_version().to_string(),
        can_install: !cfg!(target_os = "linux") || std::env::var_os("APPIMAGE").is_some(),
    })
}

#[tauri::command]
async fn install_update(app_handle: tauri::AppHandle) -> Result<(), String> {
    let update = updater(&app_handle).check().await.map_err(|e| e.to_string())?;
    if update.is_update_available() {
        update.download_and_install().await.map_err(|e| e.to_string())?;
        app_handle.restart();
    }
    Ok(())
}

// ─── Entry Point ──────────────────────────────────────────────────────────────

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--self-test") {
        let result = guarded(|| converters::self_test::run().map_err(Into::into));
        let report = match &result {
            Ok(()) => "SELF-TEST PASSED".to_string(),
            Err(e) => format!("SELF-TEST FAILED: {e}"),
        };
        println!("{report}");
        // Windows builds have no console, so CI reads the report from a file.
        if let Some(path) = args.get(2) {
            let _ = std::fs::write(path, &report);
        }
        std::process::exit(result.is_err() as i32);
    }

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            convert_docx_to_pdf, convert_pdf_to_docx,
            convert_images_to_pdf, convert_pdf_to_images,
            merge_pdfs, split_pdf, compress_pdf, rotate_pdf,
            protect_pdf, unlock_pdf,
            create_pdf, watermark_pdf, redact_pdf, add_page_numbers, manage_pages,
            show_in_folder, get_pdf_info,
            check_for_update, install_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running MorphPDF");
}
