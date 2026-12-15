use super::pdf_util;
use crate::{ConversionOptions, ConversionResult, FileData};
use lopdf::{dictionary, Object};

/// Add a semi-transparent text watermark to every page of a PDF.
///
/// Options:
/// - `watermark_text`: Text to stamp (default: "CONFIDENTIAL")
/// - `opacity`:        "0.0"–"1.0" (default: "0.25")
/// - `position`:       "diagonal" | "center" | "top" | "bottom" (default: "diagonal")
pub fn convert(
    file: &FileData,
    output_path: &str,
    options: Option<&ConversionOptions>,
    progress: impl Fn(u8),
) -> Result<ConversionResult, Box<dyn std::error::Error>> {
    let text = options
        .and_then(|o| o.watermark_text.as_deref())
        .filter(|t| !t.trim().is_empty())
        .unwrap_or("CONFIDENTIAL");
    let opacity: f64 = options
        .and_then(|o| o.opacity.as_deref())
        .and_then(|o| o.parse().ok())
        .unwrap_or(0.25_f64)
        .clamp(0.05, 1.0);
    let position = options.and_then(|o| o.position.as_deref()).unwrap_or("diagonal");
    let encoded = pdf_util::win_ansi_hex(text)?;

    progress(10);
    let mut doc = pdf_util::load(&file.data)?;
    let font = pdf_util::add_standard_font(&mut doc, "Helvetica-Bold");
    let gs = doc.add_object(dictionary! {
        "Type" => "ExtGState",
        "ca" => Object::Real(opacity as f32),
        "CA" => Object::Real(opacity as f32),
    });

    let pages: Vec<_> = doc.get_pages().into_values().collect();
    for page_id in pages {
        let (w, h, matrix) = pdf_util::upright_space(&doc, page_id);
        let content = matrix + &stamp(&encoded, text.chars().count(), position, w, h);
        pdf_util::overlay(&mut doc, page_id, &[("Font", "MorphWM", font), ("ExtGState", "MorphGS", gs)], content)?;
    }

    progress(90);
    pdf_util::save(&mut doc, output_path)?;
    progress(100);

    Ok(ConversionResult {
        success: true,
        output_path: output_path.to_string(),
        message: format!("Watermark \"{}\" applied to all pages", text),
    })
}

/// Draw the text in upright page space, centred, shrinking it if it won't fit.
fn stamp(encoded: &str, chars: usize, position: &str, w: f64, h: f64) -> String {
    const WIDTH: f64 = 0.65; // average Helvetica-Bold capital, per point of size
    let diagonal = !matches!(position, "center" | "top" | "bottom");
    let room = if diagonal { w.min(h) * 1.2 } else { w * 0.9 };
    let size = (w / 12.0).clamp(12.0, 80.0).max(24.0).min(room / (chars.max(1) as f64 * WIDTH));
    let half = chars as f64 * size * WIDTH / 2.0;

    let (cx, cy, angle) = match position {
        "center" => (w / 2.0, h / 2.0, 0.0_f64),
        "top" => (w / 2.0, h - size * 1.5, 0.0),
        "bottom" => (w / 2.0, size, 0.0),
        _ => (w / 2.0, h / 2.0, 45.0),
    };
    let (sin, cos) = angle.to_radians().sin_cos();
    format!(
        "/MorphGS gs\n0.65 0.65 0.65 rg\nBT\n/MorphWM {size:.2} Tf\n\
         {cos:.4} {sin:.4} {:.4} {cos:.4} {:.2} {:.2} Tm\n{encoded} Tj\nET\n",
        -sin,
        cx - half * cos,
        cy - half * sin,
    )
}
