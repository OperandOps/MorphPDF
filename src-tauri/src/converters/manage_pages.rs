use crate::{ConversionOptions, ConversionResult, FileData};
use lopdf::{Document, Object, ObjectId, dictionary};
use std::collections::HashSet;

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
    // Guard against OOM — reject files over 500MB before loading
    const MAX_BYTES: usize = 500 * 1024 * 1024;
    if file.data.len() > MAX_BYTES {
        return Err(format!(
            "File too large ({:.0} MB). MorphPDF handles files up to 500 MB.",
            file.data.len() as f64 / (1024.0 * 1024.0)
        ).into());
    }
    let page_order_str = options
        .and_then(|o| o.page_order.as_deref())
        .unwrap_or("");

    progress(5);
    let doc = Document::load_mem(&file.data)?;

    let all_pages = doc.get_pages();
    let total = all_pages.len() as u32;

    if total == 0 {
        return Err("PDF has no pages".into());
    }

    // Parse the desired page order
    let order = parse_order(page_order_str, total)?;

    if order.is_empty() {
        return Err("No pages specified".into());
    }

    // ── Find structural IDs to skip ───────────────────────────────────────────
    let src_catalog_id: ObjectId = doc.trailer.get(b"Root")?.as_reference()?;
    let src_pages_id:   ObjectId = doc.catalog()?.get(b"Pages")?.as_reference()?;
    let structural: HashSet<ObjectId> = [src_catalog_id, src_pages_id].iter().cloned().collect();

    let max_content_id: u32 = doc.objects.keys()
        .filter(|id| !structural.contains(id))
        .map(|(n, _)| *n)
        .max().unwrap_or(0);

    // ── Build output document ─────────────────────────────────────────────────
    let mut new_doc = Document::with_version("1.5");

    // Copy all content objects from source (preserving IDs)
    for (&id, object) in &doc.objects {
        if structural.contains(&id) { continue; }
        new_doc.objects.insert(id, object.clone());
    }

    // Structural object IDs go above max content ID
    let new_pages_id:   ObjectId = (max_content_id + 1, 0);
    let new_catalog_id: ObjectId = (max_content_id + 2, 0);

    // We'll track blank page IDs starting from max_content_id + 3
    let mut blank_counter: u32 = max_content_id + 3;

    let mut kids: Vec<Object> = Vec::new();

    for &entry in &order {
        if entry == 0 {
            // Insert a blank page — same size as first page
            let (pw, ph) = {
                let first_id = all_pages.get(&1)
                    .or_else(|| all_pages.values().next())
                    .copied()
                    .unwrap_or((1, 0));
                get_page_dims(&doc, first_id)
            };
            let blank_id: ObjectId = (blank_counter, 0);
            blank_counter += 1;

            let blank = dictionary! {
                "Type"      => Object::Name(b"Page".to_vec()),
                "MediaBox"  => Object::Array(vec![
                    Object::Integer(0), Object::Integer(0),
                    Object::Real(pw as f32), Object::Real(ph as f32),
                ]),
                "Parent"    => Object::Reference(new_pages_id),
            };
            new_doc.objects.insert(blank_id, Object::Dictionary(blank));
            kids.push(Object::Reference(blank_id));
        } else {
            let orig_id = match all_pages.get(&entry) {
                Some(&id) => id,
                None => continue,
            };
            // Fix parent
            if let Ok(Object::Dictionary(ref mut dict)) = new_doc.get_object_mut(orig_id) {
                dict.set("Parent", Object::Reference(new_pages_id));
            }
            kids.push(Object::Reference(orig_id));
        }
    }

    let count = kids.len() as i64;

    // Build page tree + catalog
    new_doc.objects.insert(new_pages_id, Object::Dictionary(dictionary! {
        "Type"  => Object::Name(b"Pages".to_vec()),
        "Kids"  => Object::Array(kids),
        "Count" => Object::Integer(count),
    }));
    new_doc.objects.insert(new_catalog_id, Object::Dictionary(dictionary! {
        "Type"  => Object::Name(b"Catalog".to_vec()),
        "Pages" => Object::Reference(new_pages_id),
    }));
    new_doc.trailer.set("Root", Object::Reference(new_catalog_id));

    progress(90);
    new_doc.save(output_path)?;
    progress(100);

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
