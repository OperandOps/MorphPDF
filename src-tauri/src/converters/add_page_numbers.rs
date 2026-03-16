use crate::{ConversionOptions, ConversionResult, FileData};
use lopdf::{Document, Object, ObjectId, dictionary};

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
    let position     = options.and_then(|o| o.position.as_deref()).unwrap_or("bottom-center");
    let start_number = options.and_then(|o| o.start_number).unwrap_or(1);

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

    let font_id = add_font(&mut doc, b"Helvetica");

    let mut pages: Vec<(u32, ObjectId)> = doc.get_pages()
        .iter().map(|(&n, &id)| (n, id)).collect();
    pages.sort_by_key(|(n, _)| *n);

    let total = pages.len() as i32;

    for (i, (_num, page_id)) in pages.iter().enumerate() {
        let page_number = start_number + i as i32;
        let (pw, ph) = get_page_dims(&doc, *page_id);
        let content = build_number_stream(page_number, total, position, pw, ph);
        add_resource_and_stream(&mut doc, *page_id, font_id, content)?;
    }

    progress(90);
    doc.save(output_path)?;
    progress(100);

    Ok(ConversionResult {
        success: true,
        output_path: output_path.to_string(),
        message: format!(
            "Added page numbers to {} pages (starting at {})",
            total, start_number
        ),
    })
}

fn build_number_stream(num: i32, total: i32, position: &str, pw: f64, ph: f64) -> Vec<u8> {
    let font_size = 10.0_f64;
    let margin = 18.0_f64;
    let label = format!("{} / {}", num, total);
    let text_w = label.len() as f64 * font_size * 0.5;

    let (tx, ty) = match position {
        "bottom-left"  => (margin,                 margin),
        "bottom-right" => (pw - margin - text_w,   margin),
        "top-left"     => (margin,                 ph - margin - font_size),
        "top-right"    => (pw - margin - text_w,   ph - margin - font_size),
        "top-center"   => (pw / 2.0 - text_w / 2.0, ph - margin - font_size),
        _              => (pw / 2.0 - text_w / 2.0, margin), // bottom-center
    };

    format!(
        "q\n0.4 0.4 0.4 rg\nBT\n/PNF1 {fs} Tf\n{tx:.2} {ty:.2} Td\n({label}) Tj\nET\nQ\n",
        fs = font_size as i32, tx = tx, ty = ty, label = label,
    ).into_bytes()
}

fn add_font(doc: &mut Document, base_font: &[u8]) -> ObjectId {
    doc.add_object(Object::Dictionary(dictionary! {
        "Type"     => Object::Name(b"Font".to_vec()),
        "Subtype"  => Object::Name(b"Type1".to_vec()),
        "BaseFont" => Object::Name(base_font.to_vec()),
        "Encoding" => Object::Name(b"WinAnsiEncoding".to_vec()),
    }))
}

fn add_resource_and_stream(
    doc: &mut Document,
    page_id: ObjectId,
    font_id: ObjectId,
    content: Vec<u8>,
) -> Result<(), Box<dyn std::error::Error>> {
    let stream_id = {
        let s = lopdf::Stream::new(
            dictionary! { "Length" => Object::Integer(content.len() as i64) },
            content,
        );
        doc.add_object(Object::Stream(s))
    };

    let page_obj = doc.get_object(page_id)?.clone();
    if let Object::Dictionary(mut page_dict) = page_obj {
        // Resources
        let mut res = match page_dict.get(b"Resources") {
            Ok(Object::Dictionary(d)) => d.clone(),
            Ok(Object::Reference(id)) => {
                if let Ok(Object::Dictionary(d)) = doc.get_object(*id) { d.clone() }
                else { lopdf::Dictionary::new() }
            }
            _ => lopdf::Dictionary::new(),
        };

        let mut font_dict = match res.get(b"Font") {
            Ok(Object::Dictionary(d)) => d.clone(),
            _ => lopdf::Dictionary::new(),
        };
        font_dict.set("PNF1", Object::Reference(font_id));
        res.set("Font", Object::Dictionary(font_dict));
        page_dict.set("Resources", Object::Dictionary(res));

        // Contents
        let new_contents = match page_dict.get(b"Contents") {
            Ok(Object::Reference(id)) => Object::Array(vec![
                Object::Reference(*id),
                Object::Reference(stream_id),
            ]),
            Ok(Object::Array(arr)) => {
                let mut a = arr.clone(); a.push(Object::Reference(stream_id)); Object::Array(a)
            }
            _ => Object::Reference(stream_id),
        };
        page_dict.set("Contents", new_contents);
        *doc.get_object_mut(page_id)? = Object::Dictionary(page_dict);
    }
    Ok(())
}

fn get_page_dims(doc: &Document, page_id: ObjectId) -> (f64, f64) {
    let mut id = page_id;
    for _ in 0..8 {
        if let Ok(Object::Dictionary(dict)) = doc.get_object(id) {
            if let Ok(Object::Array(mb)) = dict.get(b"MediaBox") {
                if mb.len() >= 4 {
                    return (obj_f64(&mb[2]) - obj_f64(&mb[0]), obj_f64(&mb[3]) - obj_f64(&mb[1]));
                }
            }
            if let Ok(ref pr) = dict.get(b"Parent") {
                if let Ok(pid) = pr.as_reference() { id = pid; continue; }
            }
        }
        break;
    }
    (595.0, 842.0)
}

fn obj_f64(o: &Object) -> f64 {
    match o { Object::Integer(n) => *n as f64, Object::Real(n) => *n as f64, _ => 0.0 }
}
