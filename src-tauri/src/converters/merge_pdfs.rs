use crate::{ConversionOptions, ConversionResult, FileData};
use lopdf::{Document, Object, ObjectId};
use std::collections::HashSet;

/// Merge multiple PDF files into a single PDF.
///
/// The original implementation only copied the page dictionary, leaving all
/// referenced resources (fonts, images, content streams) pointing into the
/// source document's object table — producing blank or corrupt pages for
/// anything beyond plain text with built-in fonts.
///
/// This rewrite copies ALL objects from each source document into the merged
/// document using an ID-offset strategy to avoid collisions, then re-wires
/// the page tree. Every page's resources come along for the ride.
pub fn convert(
    files: &[FileData],
    output_path: &str,
    _options: Option<&ConversionOptions>,
    progress: impl Fn(u8),
) -> Result<ConversionResult, Box<dyn std::error::Error>> {
    progress(5);

    // Guard against OOM — reject batches over 1GB total
    const MAX_TOTAL_BYTES: usize = 1024 * 1024 * 1024;
    const MAX_SINGLE_BYTES: usize = 500 * 1024 * 1024;
    let total_bytes: usize = files.iter().map(|f| f.data.len()).sum();
    if total_bytes > MAX_TOTAL_BYTES {
        return Err(format!(
            "Total input size ({:.0} MB) exceeds the 1 GB limit. Split into smaller batches.",
            total_bytes as f64 / (1024.0 * 1024.0)
        ).into());
    }
    for f in files {
        if f.data.len() > MAX_SINGLE_BYTES {
            return Err(format!(
                "'{}' is too large ({:.0} MB). Individual files must be under 500 MB.",
                f.name,
                f.data.len() as f64 / (1024.0 * 1024.0)
            ).into());
        }
    }
    let mut merged = Document::load_mem(&files[0].data)?;

    for (i, file) in files.iter().enumerate().skip(1) {
        progress(5 + (80 * i / files.len()) as u8);
        let other = Document::load_mem(&file.data)
            .map_err(|e| format!("Failed to read '{}': {}", file.name, e))?;

        merge_into(&mut merged, &other)
            .map_err(|e| format!("Failed to merge '{}': {}", file.name, e))?;
    }

    progress(90);
    merged.save(output_path)?;
    progress(100);
    let total_pages = merged.get_pages().len();

    Ok(ConversionResult {
        success: true,
        output_path: output_path.to_string(),
        message: format!(
            "Merged {} files into 1 PDF ({} pages)",
            files.len(),
            total_pages
        ),
    })
}

/// Copy all content objects from `src` into `dest`, then append src's pages
/// to dest's page tree. Uses an ID offset so there are no collisions.
fn merge_into(
    dest: &mut Document,
    src: &Document,
) -> Result<(), Box<dyn std::error::Error>> {
    // ── Find structural objects to skip ──────────────────────────────────────
    // We don't want the source catalog or its page tree root — we'll rewire
    // pages into dest's own page tree instead.
    let src_catalog_id: ObjectId = src.trailer.get(b"Root")?.as_reference()?;
    let src_pages_id: ObjectId = src.catalog()?.get(b"Pages")?.as_reference()?;
    let skip: HashSet<ObjectId> = [src_catalog_id, src_pages_id].iter().cloned().collect();

    // ── Compute ID offset ─────────────────────────────────────────────────────
    // All source object IDs are shifted up by this amount so they don't
    // collide with any existing object in dest.
    let offset: u32 = dest.objects.keys().map(|(n, _)| *n).max().unwrap_or(0) + 1;

    // ── Copy all non-structural objects with shifted IDs ──────────────────────
    for (&id, object) in &src.objects {
        if skip.contains(&id) {
            continue;
        }
        let new_id = (id.0 + offset, id.1);
        let shifted = shift_refs(object, offset);
        dest.objects.insert(new_id, shifted);
    }

    // ── Validate that source has at least one page before wiring ─────────────
    let src_pages = src.get_pages();
    if src_pages.is_empty() {
        return Err("Source PDF has no pages and cannot be merged".into());
    }
    let dest_pages_id: ObjectId = {
        let catalog = dest.catalog()?;
        catalog.get(b"Pages")?.as_reference()?
    };

    // ── Append source pages to dest's page tree ───────────────────────────────
    let mut page_nums: Vec<u32> = src_pages.keys().cloned().collect();
    page_nums.sort();

    for page_num in page_nums {
        if let Some(&old_id) = src_pages.get(&page_num) {
            let new_page_id = (old_id.0 + offset, old_id.1);

            // Fix the page's /Parent to point into dest's tree
            if let Ok(Object::Dictionary(ref mut dict)) = dest.get_object_mut(new_page_id) {
                dict.set("Parent", Object::Reference(dest_pages_id));
            }

            // Append to /Kids and bump /Count
            if let Ok(Object::Dictionary(ref mut dict)) = dest.get_object_mut(dest_pages_id) {
                if let Ok(Object::Array(ref mut kids)) = dict.get_mut(b"Kids") {
                    kids.push(Object::Reference(new_page_id));
                }
                if let Ok(Object::Integer(ref mut count)) = dict.get_mut(b"Count") {
                    *count += 1;
                }
            }
        }
    }

    Ok(())
}

/// Recursively walk an Object and add `offset` to every Reference's object number.
/// This keeps all internal cross-references valid after the ID shift.
fn shift_refs(obj: &Object, offset: u32) -> Object {
    match obj {
        Object::Reference((n, g)) => Object::Reference((n + offset, *g)),
        Object::Array(arr) => {
            Object::Array(arr.iter().map(|o| shift_refs(o, offset)).collect())
        }
        Object::Dictionary(dict) => {
            let mut new_dict = lopdf::Dictionary::new();
            for (k, v) in dict.iter() {
                new_dict.set(k.clone(), shift_refs(v, offset));
            }
            Object::Dictionary(new_dict)
        }
        Object::Stream(stream) => {
            let mut new_dict = lopdf::Dictionary::new();
            for (k, v) in stream.dict.iter() {
                new_dict.set(k.clone(), shift_refs(v, offset));
            }
            let mut new_stream = stream.clone();
            new_stream.dict = new_dict;
            Object::Stream(new_stream)
        }
        _ => obj.clone(),
    }
}
