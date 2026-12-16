use super::pdf_util;
use crate::{ConversionOptions, ConversionResult, FileData};
use lopdf::Object;

/// Rotate all pages (or specific pages) of a PDF.
///
/// Options:
/// - `rotation`: Degrees to rotate (90, 180, 270). Default: 90
/// - `pages`: Which pages to rotate ("all", "1-3,5"). Default: all
pub fn convert(
    file: &FileData,
    output_path: &str,
    options: Option<&ConversionOptions>,
    progress: impl Fn(u8),
) -> Result<ConversionResult, Box<dyn std::error::Error>> {
    progress(5);
    let mut doc = pdf_util::load(&file.data)?;

    let rotation = options
        .and_then(|o| o.rotation)
        .unwrap_or(90);

    // Normalize rotation to 0, 90, 180, 270
    let rotation = ((rotation % 360) + 360) % 360;
    if rotation != 0 && rotation != 90 && rotation != 180 && rotation != 270 {
        return Err(format!("Invalid rotation: {}. Use 90, 180, or 270.", rotation).into());
    }

    let pages = doc.get_pages();
    let total_pages = pages.len() as u32;

    // Determine which pages to rotate
    let page_spec = options
        .and_then(|o| o.pages.as_deref())
        .unwrap_or("all");

    let target_pages = crate::converters::page_spec::parse(page_spec, total_pages)?;
    let mut rotated_count = 0_u32;

    for (&page_num, &page_id) in &pages {
        if !target_pages.contains(&page_num) {
            continue;
        }

        let new_rotation = (pdf_util::rotation(&doc, page_id) + rotation as i64).rem_euclid(360);
        doc.get_object_mut(page_id)?.as_dict_mut()?.set("Rotate", Object::Integer(new_rotation));
        rotated_count += 1;
    }

    progress(90);
    pdf_util::save(&mut doc, output_path)?;
    progress(100);

    Ok(ConversionResult {
        success: true,
        output_path: output_path.to_string(),
        message: format!(
            "Rotated {} page{} by {}°",
            rotated_count,
            if rotated_count > 1 { "s" } else { "" },
            rotation
        ),
    })
}
