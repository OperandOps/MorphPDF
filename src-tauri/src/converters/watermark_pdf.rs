use crate::{ConversionOptions, ConversionResult, FileData};
use lopdf::{Document, Object, ObjectId, dictionary};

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
    let text    = options.and_then(|o| o.watermark_text.as_deref()).unwrap_or("CONFIDENTIAL");
    let opacity: f64 = options.and_then(|o| o.opacity.as_deref()).unwrap_or("0.25")
        .parse::<f64>().unwrap_or(0.25).clamp(0.05, 1.0);
    let position = options.and_then(|o| o.position.as_deref()).unwrap_or("diagonal");

    progress(10);
    // Guard against OOM — reject files over 500MB before loading
    const MAX_BYTES: usize = 500 * 1024 * 1024;
    if file.data.len() > MAX_BYTES {
        return Err(format!(
            "File too large ({:.0} MB). MorphPDF handles files up to 500 MB.",
            file.data.len() as f64 / (1024.0 * 1024.0)
        ).into());
    }
    let mut doc = Document::load_mem(&file.data)?;

    // Add a single shared font + ExtGState to the doc, reused on every page
    let font_id = add_font(&mut doc, b"Helvetica-Bold");
    let gs_id   = add_ext_gstate(&mut doc, opacity);

    let pages: Vec<(u32, ObjectId)> = doc.get_pages()
        .iter().map(|(&n, &id)| (n, id)).collect();

    for (_num, page_id) in pages {
        let (pw, ph) = get_page_dims(&doc, page_id);
        let content = build_watermark_stream(text, position, pw, ph, opacity);
        add_resource_and_stream(&mut doc, page_id, font_id, gs_id, content)?;
    }

    progress(90);
    doc.save(output_path)?;
    progress(100);

    Ok(ConversionResult {
        success: true,
        output_path: output_path.to_string(),
        message: format!("Watermark \"{}\" applied to all pages", text),
    })
}

// ─── PDF Object Helpers ───────────────────────────────────────────────────────

fn add_font(doc: &mut Document, base_font: &[u8]) -> ObjectId {
    doc.add_object(Object::Dictionary(dictionary! {
        "Type"     => Object::Name(b"Font".to_vec()),
        "Subtype"  => Object::Name(b"Type1".to_vec()),
        "BaseFont" => Object::Name(base_font.to_vec()),
        "Encoding" => Object::Name(b"WinAnsiEncoding".to_vec()),
    }))
}

fn add_ext_gstate(doc: &mut Document, opacity: f64) -> ObjectId {
    doc.add_object(Object::Dictionary(dictionary! {
        "Type" => Object::Name(b"ExtGState".to_vec()),
        "ca"   => Object::Real(opacity as f32),
        "CA"   => Object::Real(opacity as f32),
    }))
}

fn get_page_dims(doc: &Document, page_id: ObjectId) -> (f64, f64) {
    let mut id = page_id;
    // Walk up the tree looking for MediaBox (may be inherited)
    for _ in 0..8 {
        if let Ok(Object::Dictionary(dict)) = doc.get_object(id) {
            if let Ok(Object::Array(mb)) = dict.get(b"MediaBox") {
                if mb.len() >= 4 {
                    let w = obj_f64(&mb[2]) - obj_f64(&mb[0]);
                    let h = obj_f64(&mb[3]) - obj_f64(&mb[1]);
                    return (w, h);
                }
            }
            // Try parent
            if let Ok(parent_ref) = dict.get(b"Parent") {
                if let Ok(parent_id) = parent_ref.as_reference() {
                    id = parent_id;
                    continue;
                }
            }
        }
        break;
    }
    (595.0, 842.0) // A4 fallback in points
}

fn obj_f64(o: &Object) -> f64 {
    match o {
        Object::Integer(n) => *n as f64,
        Object::Real(n)    => *n as f64,
        _ => 0.0,
    }
}

/// Append a new content stream + wire up font/GS resources on the page.
fn add_resource_and_stream(
    doc: &mut Document,
    page_id: ObjectId,
    font_id: ObjectId,
    gs_id: ObjectId,
    content: Vec<u8>,
) -> Result<(), Box<dyn std::error::Error>> {
    // 1. Add the new content stream object
    let stream_id = {
        let s = lopdf::Stream::new(
            dictionary! { "Length" => Object::Integer(content.len() as i64) },
            content,
        );
        doc.add_object(Object::Stream(s))
    };

    // 2. Clone page dict, update Resources and Contents, write back
    let page_obj = doc.get_object(page_id)?.clone();
    if let Object::Dictionary(mut page_dict) = page_obj {
        // ── Resources ──
        let mut res = match page_dict.get(b"Resources") {
            Ok(Object::Dictionary(d)) => d.clone(),
            Ok(Object::Reference(id)) => {
                // Inline the inherited resources so we can safely modify them
                if let Ok(Object::Dictionary(d)) = doc.get_object(*id) {
                    d.clone()
                } else { lopdf::Dictionary::new() }
            }
            _ => lopdf::Dictionary::new(),
        };

        // Font dict
        let mut font_dict = match res.get(b"Font") {
            Ok(Object::Dictionary(d)) => d.clone(),
            _ => lopdf::Dictionary::new(),
        };
        font_dict.set("WMF1", Object::Reference(font_id));
        res.set("Font", Object::Dictionary(font_dict));

        // ExtGState dict
        let mut gs_dict = match res.get(b"ExtGState") {
            Ok(Object::Dictionary(d)) => d.clone(),
            _ => lopdf::Dictionary::new(),
        };
        gs_dict.set("WMGS1", Object::Reference(gs_id));
        res.set("ExtGState", Object::Dictionary(gs_dict));

        page_dict.set("Resources", Object::Dictionary(res));

        // ── Contents ──
        let new_contents = match page_dict.get(b"Contents") {
            Ok(Object::Reference(id)) => Object::Array(vec![
                Object::Reference(*id),
                Object::Reference(stream_id),
            ]),
            Ok(Object::Array(arr)) => {
                let mut a = arr.clone();
                a.push(Object::Reference(stream_id));
                Object::Array(a)
            }
            _ => Object::Reference(stream_id),
        };
        page_dict.set("Contents", new_contents);

        *doc.get_object_mut(page_id)? = Object::Dictionary(page_dict);
    }
    Ok(())
}

// ─── Content Stream Builder ───────────────────────────────────────────────────

fn build_watermark_stream(text: &str, position: &str, pw: f64, ph: f64, _opacity: f64) -> Vec<u8> {
    // Estimate text width: ~0.55 * font_size per char for Helvetica-Bold
    let font_size: f64 = (pw / 12.0).clamp(36.0, 80.0);
    let text_w = text.len() as f64 * font_size * 0.55;

    let (tx, ty, angle_deg): (f64, f64, f64) = match position {
        "center" => (pw / 2.0 - text_w / 2.0, ph / 2.0, 0.0),
        "top"    => (pw / 2.0 - text_w / 2.0, ph - font_size * 1.5, 0.0),
        "bottom" => (pw / 2.0 - text_w / 2.0, font_size, 0.0),
        _        => {
            // diagonal — centered rotation
            let cx = pw / 2.0;
            let cy = ph / 2.0;
            let diag = (pw * pw + ph * ph).sqrt();
            let half = diag * 0.38;
            let rad = 45_f64.to_radians();
            (cx - half * rad.cos(), cy - half * rad.sin(), 45.0)
        }
    };

    let rad = angle_deg.to_radians();
    let (cos_a, sin_a) = (rad.cos(), rad.sin());

    // Safe PDF string — escape parentheses
    let safe = text.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)");

    format!(
        "q\n\
         /WMGS1 gs\n\
         0.65 0.65 0.65 rg\n\
         BT\n\
         /WMF1 {fs} Tf\n\
         {a} {b} {c} {d} {tx:.2} {ty:.2} Tm\n\
         ({text}) Tj\n\
         ET\n\
         Q\n",
        fs = font_size as i32,
        a  = format!("{:.4}", cos_a),
        b  = format!("{:.4}", sin_a),
        c  = format!("{:.4}", -sin_a),
        d  = format!("{:.4}", cos_a),
        tx = tx,
        ty = ty,
        text = safe,
    ).into_bytes()
}
