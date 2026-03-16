use crate::{ConversionOptions, ConversionResult};
use lopdf::{Document, Object, Stream, dictionary};

/// Create a brand-new PDF from scratch — no input file required.
///
/// Templates:
/// - "blank"   — empty pages (default)
/// - "lined"   — horizontal ruled lines (notebook style)
/// - "grid"    — square graph paper grid
/// - "dotgrid" — dot grid (bullet journal style)
pub fn create(
    output_path: &str,
    options: Option<&ConversionOptions>,
    progress: impl Fn(u8),
) -> Result<ConversionResult, Box<dyn std::error::Error>> {
    let template  = options.and_then(|o| o.template.as_deref()).unwrap_or("blank");
    let page_size = options.and_then(|o| o.page_size.as_deref()).unwrap_or("a4");
    let orient    = options.and_then(|o| o.orientation.as_deref()).unwrap_or("portrait");
    let count     = options.and_then(|o| o.page_count).unwrap_or(1).max(1).min(200) as usize;
    let title     = options.and_then(|o| o.doc_title.as_deref()).unwrap_or("MorphPDF Document");

    // Page dimensions in PDF points (1 pt = 1/72 inch)
    let (mut pw, mut ph): (f64, f64) = match page_size {
        "letter" => (612.0, 792.0),
        "legal"  => (612.0, 1008.0),
        "a5"     => (419.5, 595.3),
        "a3"     => (841.9, 1190.6),
        _        => (595.3, 841.9), // A4
    };
    if orient == "landscape" && ph > pw { std::mem::swap(&mut pw, &mut ph); }

    let mut doc = Document::with_version("1.5");

    // Add document info
    let info_id = doc.add_object(Object::Dictionary(dictionary! {
        "Title"    => Object::String(title.as_bytes().to_vec(), lopdf::StringFormat::Literal),
        "Producer" => Object::String(b"MorphPDF".to_vec(), lopdf::StringFormat::Literal),
    }));
    doc.trailer.set("Info", Object::Reference(info_id));

    // Track page IDs for the page tree
    let mut page_ids = Vec::with_capacity(count);

    for _ in 0..count {
        let content_bytes = build_template(template, pw, ph);
        let stream_id = doc.add_object(Object::Stream(Stream::new(
            dictionary! { "Length" => Object::Integer(content_bytes.len() as i64) },
            content_bytes,
        )));

        let page_id = doc.add_object(Object::Dictionary(dictionary! {
            "Type"     => Object::Name(b"Page".to_vec()),
            "MediaBox" => Object::Array(vec![
                Object::Integer(0), Object::Integer(0),
                Object::Real(pw as f32), Object::Real(ph as f32),
            ]),
            "Contents" => Object::Reference(stream_id),
        }));
        page_ids.push(page_id);
    }

    // Build Pages tree
    let kids: Vec<Object> = page_ids.iter().map(|&id| Object::Reference(id)).collect();
    let pages_id = doc.add_object(Object::Dictionary(dictionary! {
        "Type"  => Object::Name(b"Pages".to_vec()),
        "Kids"  => Object::Array(kids),
        "Count" => Object::Integer(count as i64),
    }));

    // Fix Parent on every page
    for &page_id in &page_ids {
        if let Ok(Object::Dictionary(ref mut dict)) = doc.get_object_mut(page_id) {
            dict.set("Parent", Object::Reference(pages_id));
        }
    }

    // Catalog
    let catalog_id = doc.add_object(Object::Dictionary(dictionary! {
        "Type"  => Object::Name(b"Catalog".to_vec()),
        "Pages" => Object::Reference(pages_id),
    }));
    doc.trailer.set("Root", Object::Reference(catalog_id));

    progress(90);
    doc.save(output_path)?;
    progress(100);

    Ok(ConversionResult {
        success: true,
        output_path: output_path.to_string(),
        message: format!(
            "Created \"{}\" — {} page{} ({})",
            title, count,
            if count > 1 { "s" } else { "" },
            template
        ),
    })
}

// ─── Template builders ────────────────────────────────────────────────────────

fn build_template(template: &str, pw: f64, ph: f64) -> Vec<u8> {
    match template {
        "lined"   => build_lined(pw, ph),
        "grid"    => build_grid(pw, ph, false),
        "dotgrid" => build_grid(pw, ph, true),
        _         => Vec::new(), // blank — empty content stream
    }
}

/// Horizontal ruled lines — light blue-grey, 23pt spacing, 40pt margins.
fn build_lined(pw: f64, ph: f64) -> Vec<u8> {
    let margin_x  = 40.0_f64;
    let margin_top = 50.0_f64;
    let margin_bot = 40.0_f64;
    let spacing    = 23.0_f64; // ~8mm

    let mut ops = String::from("q\n0.80 0.85 0.95 RG\n0.4 w\n");

    let mut y = ph - margin_top;
    while y >= margin_bot {
        ops.push_str(&format!("{:.2} {:.2} m {:.2} {:.2} l S\n",
            margin_x, y, pw - margin_x, y));
        y -= spacing;
    }

    ops.push_str("Q\n");
    ops.into_bytes()
}

/// Square grid or dot grid — 14pt spacing (5mm), 28pt margins.
fn build_grid(pw: f64, ph: f64, dots: bool) -> Vec<u8> {
    let margin  = 28.0_f64;
    let spacing = 14.17_f64; // ≈ 5mm at 72dpi
    let dot_r   = 0.6_f64;   // dot radius in points

    let mut ops = String::new();

    if dots {
        ops.push_str("q\n0.60 0.65 0.80 rg\n");
        let mut x = margin;
        while x <= pw - margin {
            let mut y = margin;
            while y <= ph - margin {
                // Tiny diamond as dot (no Bezier needed)
                ops.push_str(&format!(
                    "{:.2} {:.2} m {:.2} {:.2} l {:.2} {:.2} l {:.2} {:.2} l f\n",
                    x,         y + dot_r,
                    x + dot_r, y,
                    x,         y - dot_r,
                    x - dot_r, y,
                ));
                y += spacing;
            }
            x += spacing;
        }
        ops.push_str("Q\n");
    } else {
        ops.push_str("q\n0.82 0.86 0.94 RG\n0.3 w\n");
        // Vertical lines
        let mut x = margin;
        while x <= pw - margin {
            ops.push_str(&format!("{:.2} {:.2} m {:.2} {:.2} l S\n",
                x, margin, x, ph - margin));
            x += spacing;
        }
        // Horizontal lines
        let mut y = margin;
        while y <= ph - margin {
            ops.push_str(&format!("{:.2} {:.2} m {:.2} {:.2} l S\n",
                margin, y, pw - margin, y));
            y += spacing;
        }
        ops.push_str("Q\n");
    }

    ops.into_bytes()
}
