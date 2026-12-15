use super::pdf_util;
use crate::{ConversionOptions, ConversionResult, FileData};

/// Add page numbers to every page of a PDF.
///
/// Options:
/// - `position`:     "bottom-center" | "bottom-left" | "bottom-right"
///                   | "top-center" | "top-left" | "top-right" (default: "bottom-center")
/// - `start_number`: Starting number (default: 1)
pub fn convert(
    file: &FileData,
    output_path: &str,
    options: Option<&ConversionOptions>,
    progress: impl Fn(u8),
) -> Result<ConversionResult, Box<dyn std::error::Error>> {
    let position = options.and_then(|o| o.position.as_deref()).unwrap_or("bottom-center");
    let start = options.and_then(|o| o.start_number).unwrap_or(1) as i64;

    progress(10);
    let mut doc = pdf_util::load(&file.data)?;
    let font = pdf_util::add_standard_font(&mut doc, "Helvetica");
    let pages: Vec<_> = doc.get_pages().into_values().collect();
    let last = start + pages.len() as i64 - 1;

    for (i, page_id) in pages.iter().enumerate() {
        let (w, h, matrix) = pdf_util::upright_space(&doc, *page_id);
        let label = format!("{} / {}", start + i as i64, last);
        let content = matrix + &number(&label, position, w, h);
        pdf_util::overlay(&mut doc, *page_id, &[("Font", "MorphPN", font)], content)?;
    }

    progress(90);
    pdf_util::save(&mut doc, output_path)?;
    progress(100);

    Ok(ConversionResult {
        success: true,
        output_path: output_path.to_string(),
        message: format!("Added page numbers to {} pages (starting at {})", pages.len(), start),
    })
}

fn number(label: &str, position: &str, w: f64, h: f64) -> String {
    const SIZE: f64 = 10.0;
    const MARGIN: f64 = 18.0;
    let text_w = label.len() as f64 * SIZE * 0.5;
    let x = if position.ends_with("left") {
        MARGIN
    } else if position.ends_with("right") {
        w - MARGIN - text_w
    } else {
        (w - text_w) / 2.0
    };
    let y = if position.starts_with("top") { h - MARGIN - SIZE } else { MARGIN };
    format!("0.4 0.4 0.4 rg\nBT\n/MorphPN {SIZE} Tf\n{x:.2} {y:.2} Td\n({label}) Tj\nET\n")
}
