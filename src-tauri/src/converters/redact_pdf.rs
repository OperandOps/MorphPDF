use super::pdf_util;
use crate::{ConversionOptions, ConversionResult, FileData};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use std::collections::HashSet;

/// Permanently redact whole pages.
///
/// Each chosen page is replaced by a new, solid black page of the same size.
/// Nothing from the old page dictionary is kept. Anything only that page used
/// (text, images, form XObjects, annotations, fonts) becomes unreachable and is
/// then removed from the file by `pdf_util::finalize`.
///
/// Page content can also be repeated at document level, so bookmarks, the
/// accessibility tree, attachments, scripts, XFA data and metadata are removed
/// from the whole document, along with the values of form fields that appear on
/// a redacted page.
pub fn convert(
    file: &FileData,
    output_path: &str,
    options: Option<&ConversionOptions>,
    progress: impl Fn(u8),
) -> Result<ConversionResult, Box<dyn std::error::Error>> {
    progress(10);
    let mut doc = pdf_util::load(&file.data)?;
    let all_pages = doc.get_pages();
    let total = all_pages.len() as u32;
    if total == 0 {
        return Err("PDF has no pages".into());
    }

    let page_spec = options.and_then(|o| o.pages.as_deref()).unwrap_or("all");
    let target = super::page_spec::parse(page_spec, total)?;
    if target.is_empty() {
        return Err("No pages specified".into());
    }

    let page_ids: Vec<ObjectId> = target.iter().map(|n| all_pages[n]).collect();
    for page_id in &page_ids {
        remove_annotations(&mut doc, *page_id);
    }
    for (i, page_id) in page_ids.iter().enumerate() {
        black_out(&mut doc, *page_id)?;
        progress((10 + 70 * (i + 1) / page_ids.len()) as u8);
    }
    strip_document_level_content(&mut doc)?;

    progress(90);
    pdf_util::save(&mut doc, output_path)?;
    progress(100);

    Ok(ConversionResult {
        success: true,
        output_path: output_path.to_string(),
        message: format!(
            "Permanently redacted {} page{}. Bookmarks, tags, attachments and document properties were also removed.",
            page_ids.len(),
            if page_ids.len() > 1 { "s" } else { "" }
        ),
    })
}

fn black_out(doc: &mut Document, page_id: ObjectId) -> Result<(), Box<dyn std::error::Error>> {
    let b = pdf_util::media_box(doc, page_id);
    let rotate = pdf_util::rotation(doc, page_id);
    let visible = pdf_util::visible_box(doc, page_id);
    let parent = doc.get_object(page_id)?.as_dict()?.get(b"Parent")?.clone();

    let fill = format!("0 0 0 rg\n{:.2} {:.2} {:.2} {:.2} re\nf\n", b[0], b[1], b[2], b[3]);
    let content = doc.add_object(Stream::new(dictionary! {}, fill.into_bytes()));
    *doc.get_object_mut(page_id)? = Object::Dictionary(dictionary! {
        "Type" => "Page",
        "Parent" => parent,
        "MediaBox" => pdf_util::box_array(b),
        "CropBox" => pdf_util::box_array(visible),
        "Rotate" => rotate,
        "Resources" => dictionary! {},
        "Contents" => Object::Reference(content),
    });
    Ok(())
}

/// Delete a page's annotations outright. The document's form also points at
/// them, so dropping the page's own list is not enough.
fn remove_annotations(doc: &mut Document, page_id: ObjectId) {
    let Some(Object::Array(annots)) = pdf_util::inherited(doc, page_id, b"Annots") else { return };
    for annot in annots {
        let (id, mut next) = match &annot {
            Object::Reference(id) => (Some(*id), parent_of(doc, *id)),
            Object::Dictionary(d) => (None, d.get(b"Parent").ok().and_then(|p| p.as_reference().ok())),
            _ => continue,
        };
        // Clear the value on every parent field: it repeats what was typed.
        let mut seen = HashSet::new();
        while let Some(field) = next {
            if !seen.insert(field) {
                break;
            }
            if let Some(Object::Dictionary(d)) = doc.objects.get_mut(&field) {
                for key in [&b"V"[..], b"DV", b"RV", b"Opt", b"TU", b"AA", b"A"] {
                    d.remove(key);
                }
            }
            next = parent_of(doc, field);
        }
        if let Some(id) = id {
            doc.objects.remove(&id);
        }
    }
}

fn parent_of(doc: &Document, id: ObjectId) -> Option<ObjectId> {
    doc.objects.get(&id)?.as_dict().ok()?.get(b"Parent").ok()?.as_reference().ok()
}

fn strip_document_level_content(doc: &mut Document) -> Result<(), Box<dyn std::error::Error>> {
    doc.trailer.remove(b"Info");
    let root = doc.trailer.get(b"Root")?.as_reference()?;
    let old = doc.get_object(root)?.as_dict()?.clone();

    let mut catalog = Dictionary::new();
    for key in ["Type", "Pages", "Version", "Lang", "PageLayout", "ViewerPreferences", "OCProperties"] {
        if let Ok(v) = old.get(key.as_bytes()) {
            catalog.set(key, v.clone());
        }
    }
    if let Some(mut form) = old.get(b"AcroForm").ok().and_then(|f| pdf_util::resolve_dict(doc, f)) {
        form.remove(b"XFA");
        catalog.set("AcroForm", Object::Dictionary(form));
    }
    *doc.get_object_mut(root)? = Object::Dictionary(catalog);

    // Surviving pages may still point into the removed structure tree.
    for id in doc.get_pages().into_values() {
        if let Ok(page) = doc.get_object_mut(id).and_then(|o| o.as_dict_mut()) {
            for key in [&b"StructParents"[..], b"B", b"PieceInfo", b"Metadata", b"Thumb"] {
                page.remove(key);
            }
        }
    }
    Ok(())
}
