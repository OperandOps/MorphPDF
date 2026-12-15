use super::pdf_util;
use crate::{ConversionOptions, ConversionResult, FileData};
use lopdf::{dictionary, Object};

/// Reorder, delete, duplicate, or insert blank pages into a PDF.
///
/// Options:
/// - `page_order`: Comma-separated list of page numbers specifying the new order.
///   - Positive integer: original page number (1-indexed)
///   - 0: insert a blank page
///   Example: "3,1,0,2" → page 3 first, page 1 second, blank page, page 2 last
///
/// If page_order is empty or "all", returns the PDF unchanged (useful for no-op check).
pub fn convert(
    file: &FileData,
    output_path: &str,
    options: Option<&ConversionOptions>,
    progress: impl Fn(u8),
) -> Result<ConversionResult, Box<dyn std::error::Error>> {
    progress(5);
    let doc = pdf_util::load(&file.data)?;
    let all_pages = doc.get_pages();
    let total = all_pages.len() as u32;
    if total == 0 {
        return Err("PDF has no pages".into());
    }

    let order = parse_order(options.and_then(|o| o.page_order.as_deref()).unwrap_or(""), total)?;
    if order.is_empty() {
        return Err("No pages specified".into());
    }

    // Copy the pages that were kept. Deleted pages are never copied, so their
    // content is not left behind in the saved file.
    let kept: Vec<_> = order.iter().filter(|n| **n != 0).map(|n| all_pages[n]).collect();
    let (mut out, pages_id) = pdf_util::new_document();
    let mut copied = pdf_util::copy_pages(&doc, &kept, &mut out, pages_id)?.into_iter();
    progress(70);

    // Blank pages match the first page's size as it appears on screen.
    let (w, h, _) = pdf_util::upright_space(&doc, all_pages[&1]);
    let mut kids = Vec::with_capacity(order.len());
    for entry in &order {
        kids.push(if *entry == 0 {
            out.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => Object::Reference(pages_id),
                "MediaBox" => pdf_util::box_array([0.0, 0.0, w, h]),
                "Resources" => dictionary! {},
            })
        } else {
            copied.next().ok_or("Page copy failed")?
        });
    }
    pdf_util::set_pages(&mut out, pages_id, &kids);

    progress(90);
    pdf_util::save(&mut out, output_path)?;
    progress(100);

    let count = kids.len();
    Ok(ConversionResult {
        success: true,
        output_path: output_path.to_string(),
        message: format!("Saved PDF with {} page{}", count, if count > 1 { "s" } else { "" }),
    })
}

/// Parse "3,1,0,2" into a Vec<u32> where 0 = blank page.
fn parse_order(spec: &str, total: u32) -> Result<Vec<u32>, Box<dyn std::error::Error>> {
    if spec.trim().is_empty() {
        return Ok((1..=total).collect());
    }
    let mut out = Vec::new();
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() { continue; }
        let n: u32 = part.parse()
            .map_err(|_| format!("Invalid page entry: '{}'", part))?;
        if n > total {
            return Err(format!("Page {} out of range (document has {} pages)", n, total).into());
        }
        out.push(n); // 0 = blank, 1..=total = real pages
    }
    Ok(out)
}
