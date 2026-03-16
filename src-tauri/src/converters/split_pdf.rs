use crate::{ConversionOptions, ConversionResult, FileData};
use lopdf::{Document, Object, ObjectId, dictionary};
use std::collections::HashSet;
use std::io::Write;
use zip::write::FileOptions;
use zip::ZipWriter;

/// Split a PDF into individual page files or extract specific page ranges.
///
/// The original implementation created a new document and copied only the
/// page dictionary, discarding all resources (fonts, images, content streams).
/// This rewrite copies ALL objects from the source document into each output
/// document, then builds a minimal page tree pointing at just the target page.
/// Resources are fully intact because every object travels with it.
///
/// Options:
/// - `pages`: Page spec like "1-3,5,7-9" or "all" (default: all)
///
/// Output is a ZIP file containing individual PDFs for each page/range.
pub fn convert(
    file: &FileData,
    output_path: &str,
    options: Option<&ConversionOptions>,
    progress: impl Fn(u8),
) -> Result<ConversionResult, Box<dyn std::error::Error>> {
    progress(5);
    let doc = Document::load_mem(&file.data)?;
    let all_pages = doc.get_pages();
    let total_pages = all_pages.len() as u32;

    if total_pages == 0 {
        return Err("PDF has no pages".into());
    }

    let page_spec = options
        .and_then(|o| o.pages.as_deref())
        .unwrap_or("all");

    let page_nums = parse_page_spec(page_spec, total_pages)?;

    // ── Find structural object IDs to rebuild fresh in each output ────────────
    let src_catalog_id: ObjectId = doc.trailer.get(b"Root")?.as_reference()?;
    let src_pages_id: ObjectId = doc.catalog()?.get(b"Pages")?.as_reference()?;
    let structural: HashSet<ObjectId> = [src_catalog_id, src_pages_id].iter().cloned().collect();

    // Find the highest non-structural object ID so we can place new structural
    // objects above it without colliding.
    let max_content_id: u32 = doc
        .objects
        .keys()
        .filter(|id| !structural.contains(id))
        .map(|(n, _)| *n)
        .max()
        .unwrap_or(0);

    let zip_file = std::fs::File::create(output_path)?;
    let mut zip = ZipWriter::new(zip_file);
    let zip_opts = FileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let base_name = file.name.rsplit_once('.').map(|(n, _)| n).unwrap_or(&file.name);

    for &page_num in &page_nums {
        let page_id = match all_pages.get(&page_num) {
            Some(&id) => id,
            None => continue,
        };

        let mut new_doc = Document::with_version("1.5");

        // ── Copy all non-structural objects, preserving original IDs ──────────
        // Since new_doc starts empty there are no ID conflicts with content objects.
        // The only IDs we insert ourselves are the new Pages + Catalog, placed
        // above max_content_id so they don't collide either.
        for (&id, object) in &doc.objects {
            if structural.contains(&id) {
                continue;
            }
            new_doc.objects.insert(id, object.clone());
        }

        // ── Build new page tree with just this one page ───────────────────────
        let new_pages_id: ObjectId = (max_content_id + 1, 0);
        let new_catalog_id: ObjectId = (max_content_id + 2, 0);

        let pages_dict = dictionary! {
            "Type" => "Pages",
            "Kids" => vec![Object::Reference(page_id)],
            "Count" => 1_i64,
        };
        new_doc.objects.insert(new_pages_id, Object::Dictionary(pages_dict));

        let catalog_dict = dictionary! {
            "Type" => "Catalog",
            "Pages" => Object::Reference(new_pages_id),
        };
        new_doc.objects.insert(new_catalog_id, Object::Dictionary(catalog_dict));

        new_doc.trailer.set("Root", Object::Reference(new_catalog_id));

        // Fix /Parent on this page to point to our new Pages node
        if let Ok(Object::Dictionary(ref mut dict)) = new_doc.get_object_mut(page_id) {
            dict.set("Parent", Object::Reference(new_pages_id));
        }

        // ── Serialize and add to ZIP ──────────────────────────────────────────
        let mut buf = Vec::new();
        new_doc.save_to(&mut buf)?;

        let filename = format!("{}_page_{}.pdf", base_name, page_num);
        zip.start_file(&filename, zip_opts)?;
        zip.write_all(&buf)?;
    }

    zip.finish()?;
    progress(100);

    Ok(ConversionResult {
        success: true,
        output_path: output_path.to_string(),
        message: format!(
            "Split into {} PDF file{} (from {} total pages)",
            page_nums.len(),
            if page_nums.len() > 1 { "s" } else { "" },
            total_pages
        ),
    })
}

/// Parse page specifications like "1-3,5,7-9" or "all"
fn parse_page_spec(spec: &str, total: u32) -> Result<Vec<u32>, Box<dyn std::error::Error>> {
    if spec.trim().eq_ignore_ascii_case("all") || spec.trim().is_empty() {
        return Ok((1..=total).collect());
    }

    let mut pages = Vec::new();

    for part in spec.split(',') {
        let part = part.trim();
        if part.contains('-') {
            let bounds: Vec<&str> = part.split('-').collect();
            if bounds.len() == 2 {
                let start: u32 = bounds[0].trim().parse()
                    .map_err(|_| format!("Invalid page number: '{}'", bounds[0].trim()))?;
                let end: u32 = bounds[1].trim().parse()
                    .map_err(|_| format!("Invalid page number: '{}'", bounds[1].trim()))?;

                if start < 1 || end > total || start > end {
                    return Err(format!(
                        "Invalid range {}-{} (document has {} pages)", start, end, total
                    ).into());
                }

                for p in start..=end {
                    if !pages.contains(&p) {
                        pages.push(p);
                    }
                }
            }
        } else {
            let p: u32 = part.parse()
                .map_err(|_| format!("Invalid page number: '{}'", part))?;
            if p < 1 || p > total {
                return Err(format!(
                    "Page {} out of range (document has {} pages)", p, total
                ).into());
            }
            if !pages.contains(&p) {
                pages.push(p);
            }
        }
    }

    pages.sort();
    Ok(pages)
}
