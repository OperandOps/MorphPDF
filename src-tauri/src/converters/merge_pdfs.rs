use super::pdf_util;
use crate::{ConversionOptions, ConversionResult, FileData};

/// Merge multiple PDF files into a single PDF, in order.
pub fn convert(
    files: &[FileData],
    output_path: &str,
    _options: Option<&ConversionOptions>,
    progress: impl Fn(u8),
) -> Result<ConversionResult, Box<dyn std::error::Error>> {
    progress(5);
    if files.len() < 2 {
        return Err("Need at least 2 PDF files to merge".into());
    }

    const MAX_TOTAL_BYTES: usize = 1024 * 1024 * 1024;
    let total_bytes: usize = files.iter().map(|f| f.data.len()).sum();
    if total_bytes > MAX_TOTAL_BYTES {
        return Err(format!(
            "Total input size ({:.0} MB) exceeds the 1 GB limit. Split into smaller batches.",
            total_bytes as f64 / (1024.0 * 1024.0)
        )
        .into());
    }

    let (mut merged, pages_id) = pdf_util::new_document();
    let mut kids = Vec::new();
    for (i, file) in files.iter().enumerate() {
        let src = pdf_util::load(&file.data).map_err(|e| format!("'{}': {}", file.name, e))?;
        let pages: Vec<_> = src.get_pages().into_values().collect();
        if pages.is_empty() {
            return Err(format!("'{}' has no pages and cannot be merged", file.name).into());
        }
        kids.extend(pdf_util::copy_pages(&src, &pages, &mut merged, pages_id)?);
        progress((5 + 80 * (i + 1) / files.len()) as u8);
    }
    pdf_util::set_pages(&mut merged, pages_id, &kids);

    progress(90);
    pdf_util::save(&mut merged, output_path)?;
    progress(100);

    Ok(ConversionResult {
        success: true,
        output_path: output_path.to_string(),
        message: format!("Merged {} files into 1 PDF ({} pages)", files.len(), kids.len()),
    })
}
