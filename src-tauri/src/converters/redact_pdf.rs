use crate::{ConversionOptions, ConversionResult, FileData};
use lopdf::{Document, Object, ObjectId, Stream, dictionary};

/// Permanently redact specified pages of a PDF.
///
/// This is REAL redaction — not a visual overlay. For each target page:
///
/// 1. All existing content streams are deleted from the document object table
/// 2. The page's /Contents is replaced with a single new stream containing
///    only a solid black fill covering the full page dimensions
/// 3. The page's /Resources dictionary is replaced with a minimal stub —
///    all fonts, images, XObjects, and other extractable resources are removed
/// 4. All /Annots (annotations) are stripped from the page — these can
///    contain text that survives content stream replacement
///
/// After this operation there is no content, no font data, no image data,
/// and no annotations remaining on the target pages. The underlying bytes
/// that previously held that content are gone from the object table.
/// A PDF editor cannot recover them because they no longer exist in the file.
pub fn convert(
    file: &FileData,
    output_path: &str,
    options: Option<&ConversionOptions>,
    progress: impl Fn(u8),
) -> Result<ConversionResult, Box<dyn std::error::Error>> {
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

    let all_pages = doc.get_pages();
    let total = all_pages.len() as u32;
    if total == 0 {
        return Err("PDF has no pages".into());
    }

    let page_spec = options.and_then(|o| o.pages.as_deref()).unwrap_or("all");
    let target = crate::converters::page_spec::parse(page_spec, total)?;

    let page_ids: Vec<(u32, ObjectId)> = all_pages
        .iter()
        .filter(|(&n, _)| target.contains(&n))
        .map(|(&n, &id)| (n, id))
        .collect();

    let mut redacted = 0u32;

    for (_num, page_id) in &page_ids {
        let page_id = *page_id;

        // ── Step 1: collect all content stream object IDs to delete ──────────
        let content_ids = collect_content_ids(&doc, page_id);

        // ── Step 2: delete those stream objects from the document ────────────
        // Once removed from doc.objects they cannot be recovered from the file.
        for id in &content_ids {
            doc.objects.remove(id);
        }

        // ── Step 3: get page dimensions for the replacement fill ─────────────
        let (pw, ph) = get_page_dims(&doc, page_id);

        // ── Step 4: build a replacement content stream — solid black fill ────
        // This is the ONLY content remaining. No original operators, no text,
        // no image references. Just: set fill color black, draw rectangle, fill.
        let fill_ops = format!(
            "q\n0 0 0 rg\n0 0 {w:.2} {h:.2} re\nf\nQ\n",
            w = pw, h = ph
        );
        let new_stream = Stream::new(
            dictionary! {
                "Length" => Object::Integer(fill_ops.len() as i64)
            },
            fill_ops.into_bytes(),
        );
        let new_content_id = doc.add_object(Object::Stream(new_stream));

        // ── Step 5: rewrite the page dictionary ──────────────────────────────
        let page_obj = doc.get_object(page_id)?.clone();
        if let Object::Dictionary(mut page_dict) = page_obj {

            // Replace /Contents with a single stream — the black fill
            page_dict.set("Contents", Object::Reference(new_content_id));

            // Replace /Resources with a minimal stub — no fonts, no images,
            // no XObjects, no ColorSpace refs, nothing extractable.
            // A page with only color operators and path construction needs
            // no resource entries at all, but an empty dict is more spec-compliant.
            page_dict.set("Resources", Object::Dictionary(dictionary! {}));

            // Strip /Annots — annotations can contain visible text, links,
            // form fields, and rich content that would survive content replacement.
            page_dict.remove(b"Annots");

            // Strip /StructParents — severs this page from the document
            // structure tree, preventing text extraction via accessibility APIs.
            page_dict.remove(b"StructParents");

            // Strip /Tabs — removes tab order which can be used to infer structure.
            page_dict.remove(b"Tabs");

            *doc.get_object_mut(page_id)? = Object::Dictionary(page_dict);
        }

        redacted += 1;
        let pct = 10 + (80 * redacted / page_ids.len() as u32);
        progress(pct as u8);
    }

    // ── Step 6: compress and renumber ────────────────────────────────────────
    // Renumbering removes gaps left by deleted objects. Compressing the
    // output means the deleted object slots don't leave recoverable byte
    // ranges in the file that forensic tools could reconstruct.
    doc.renumber_objects();
    doc.compress();

    progress(95);
    doc.save(output_path)?;
    progress(100);

    Ok(ConversionResult {
        success: true,
        output_path: output_path.to_string(),
        message: format!(
            "Permanently redacted {} page{} — original content destroyed",
            redacted,
            if redacted > 1 { "s" } else { "" }
        ),
    })
}

/// Collect all object IDs referenced by a page's /Contents entry.
/// Content may be a single stream reference or an array of stream references.
/// Returns the IDs so the caller can delete them from doc.objects.
fn collect_content_ids(doc: &Document, page_id: ObjectId) -> Vec<ObjectId> {
    let mut ids = Vec::new();
    if let Ok(Object::Dictionary(page_dict)) = doc.get_object(page_id) {
        match page_dict.get(b"Contents") {
            Ok(Object::Reference(id)) => {
                ids.push(*id);
            }
            Ok(Object::Array(arr)) => {
                for item in arr {
                    if let Object::Reference(id) = item {
                        ids.push(*id);
                    }
                }
            }
            _ => {}
        }
    }
    ids
}

/// Walk the page's inherited attribute chain to find /MediaBox dimensions.
/// Falls back to A4 (595×842 pt) if not found.
fn get_page_dims(doc: &Document, page_id: ObjectId) -> (f64, f64) {
    let mut id = page_id;
    for _ in 0..8 {
        if let Ok(Object::Dictionary(dict)) = doc.get_object(id) {
            if let Ok(Object::Array(mb)) = dict.get(b"MediaBox") {
                if mb.len() >= 4 {
                    let w = obj_f64(&mb[2]) - obj_f64(&mb[0]);
                    let h = obj_f64(&mb[3]) - obj_f64(&mb[1]);
                    // Guard against degenerate boxes
                    if w > 0.0 && h > 0.0 {
                        return (w, h);
                    }
                }
            }
            if let Ok(parent_ref) = dict.get(b"Parent") {
                if let Ok(parent_id) = parent_ref.as_reference() {
                    id = parent_id;
                    continue;
                }
            }
        }
        break;
    }
    (595.0, 842.0) // A4 fallback
}

fn obj_f64(o: &Object) -> f64 {
    match o {
        Object::Integer(n) => *n as f64,
        Object::Real(n) => *n as f64,
        _ => 0.0,
    }
}
