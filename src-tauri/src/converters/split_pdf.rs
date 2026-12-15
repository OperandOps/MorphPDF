use super::pdf_util;
use crate::{ConversionOptions, ConversionResult, FileData};
use std::io::Write;
use zip::write::FileOptions;
use zip::ZipWriter;

/// Split a PDF into one file per page, delivered as a ZIP.
///
/// Options:
/// - `pages`: Page spec like "1-3,5,7-9" or "all" (default: all)
///
/// Each output holds only what its own page uses. Text and images from the
/// other pages are never copied into it.
pub fn convert(
    file: &FileData,
    output_path: &str,
    options: Option<&ConversionOptions>,
    progress: impl Fn(u8),
) -> Result<ConversionResult, Box<dyn std::error::Error>> {
    progress(5);
    let doc = pdf_util::load(&file.data)?;
    let all_pages = doc.get_pages();
    let total_pages = all_pages.len() as u32;
    if total_pages == 0 {
        return Err("PDF has no pages".into());
    }

    let page_spec = options.and_then(|o| o.pages.as_deref()).unwrap_or("all");
    let page_nums = super::page_spec::parse(page_spec, total_pages)?;

    let mut zip = ZipWriter::new(std::fs::File::create(output_path)?);
    let zip_opts = FileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let base_name = file.name.rsplit_once('.').map(|(n, _)| n).unwrap_or(&file.name);

    for (i, page_num) in page_nums.iter().enumerate() {
        let (mut out, pages_id) = pdf_util::new_document();
        let kids = pdf_util::copy_pages(&doc, &[all_pages[page_num]], &mut out, pages_id)?;
        pdf_util::set_pages(&mut out, pages_id, &kids);

        zip.start_file(format!("{}_page_{}.pdf", base_name, page_num), zip_opts)?;
        zip.write_all(&pdf_util::to_bytes(&mut out)?)?;
        progress((5 + 90 * (i + 1) / page_nums.len()) as u8);
    }

    zip.finish()?;
    progress(100);

    Ok(ConversionResult {
        success: true,
        output_path: output_path.to_string(),
        message: format!(
            "Split into {} PDF file{} (from {} total pages)",
            page_nums.len(),
            if page_nums.len() > 1 { "s" } else { "" },
            total_pages
        ),
    })
}
