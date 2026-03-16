use crate::{ConversionOptions, ConversionResult, FileData};
use lopdf::{Document, Object, ObjectId, dictionary};

/// Permanently blackout (redact) specified pages of a PDF.
///
/// Options:
/// - `pages`: Page spec "1,3,5-7" — which pages to blackout. Default: all.
///
/// Draws a filled black rectangle covering the entire page on each specified page.
/// This is a permanent, destructive operation — use it only when you mean it.
pub fn convert(
    file: &FileData,
    output_path: &str,
    options: Option<&ConversionOptions>,
    progress: impl Fn(u8),
) -> Result<ConversionResult, Box<dyn std::error::Error>> {
    progress(10);
    let mut doc = Document::load_mem(&file.data)?;

    let all_pages = doc.get_pages();
    let total = all_pages.len() as u32;

    let page_spec = options.and_then(|o| o.pages.as_deref()).unwrap_or("all");
    let target = parse_page_spec(page_spec, total)?;

    let page_ids: Vec<(u32, ObjectId)> = all_pages
        .iter()
        .filter(|(&n, _)| target.contains(&n))
        .map(|(&n, &id)| (n, id))
        .collect();

    let mut redacted = 0u32;

    for (_num, page_id) in page_ids {
        let (pw, ph) = get_page_dims(&doc, page_id);
        let content = build_blackout_stream(pw, ph);
        append_content_stream(&mut doc, page_id, content)?;
        redacted += 1;
    }

    progress(90);
    doc.save(output_path)?;
    progress(100);

    Ok(ConversionResult {
        success: true,
        output_path: output_path.to_string(),
        message: format!(
            "Redacted {} page{} (permanent blackout)",
            redacted,
            if redacted > 1 { "s" } else { "" }
        ),
    })
}

fn build_blackout_stream(pw: f64, ph: f64) -> Vec<u8> {
    // Fill entire page with solid black rectangle
    format!(
        "q\n0 0 0 rg\n0 0 {w:.2} {h:.2} re\nf\nQ\n",
        w = pw, h = ph
    ).into_bytes()
}

fn append_content_stream(
    doc: &mut Document,
    page_id: ObjectId,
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

fn get_page_dims(doc: &Document, page_id: ObjectId) -> (f64, f64) {
    let mut id = page_id;
    for _ in 0..8 {
        if let Ok(Object::Dictionary(dict)) = doc.get_object(id) {
            if let Ok(Object::Array(mb)) = dict.get(b"MediaBox") {
                if mb.len() >= 4 {
                    return (obj_f64(&mb[2]) - obj_f64(&mb[0]), obj_f64(&mb[3]) - obj_f64(&mb[1]));
                }
            }
            if let Ok(ref parent_ref) = dict.get(b"Parent") {
                if let Ok(parent_id) = parent_ref.as_reference() {
                    id = parent_id; continue;
                }
            }
        }
        break;
    }
    (595.0, 842.0)
}

fn obj_f64(o: &Object) -> f64 {
    match o { Object::Integer(n) => *n as f64, Object::Real(n) => *n as f64, _ => 0.0 }
}

fn parse_page_spec(spec: &str, total: u32) -> Result<Vec<u32>, Box<dyn std::error::Error>> {
    if spec.trim().eq_ignore_ascii_case("all") || spec.trim().is_empty() {
        return Ok((1..=total).collect());
    }
    let mut pages = Vec::new();
    for part in spec.split(',') {
        let part = part.trim();
        if part.contains('-') {
            let b: Vec<&str> = part.split('-').collect();
            if b.len() == 2 {
                let s: u32 = b[0].trim().parse()?;
                let e: u32 = b[1].trim().parse()?;
                for p in s..=e.min(total) { if !pages.contains(&p) { pages.push(p); } }
            }
        } else {
            let p: u32 = part.parse()?;
            if p >= 1 && p <= total && !pages.contains(&p) { pages.push(p); }
        }
    }
    Ok(pages)
}
