use crate::FileData;
use lopdf::Document;
use serde_json::json;

/// Get metadata and info about a PDF file.
/// Returns JSON with page count, file size, title, author, etc.
pub fn get_info(file: &FileData) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let doc = Document::load_mem(&file.data)?;

    let pages = doc.get_pages();
    let page_count = pages.len();

    // Extract metadata from the Info dictionary
    let mut title = String::new();
    let mut author = String::new();
    let mut subject = String::new();
    let mut creator = String::new();

    if let Ok(info_ref) = doc.trailer.get(b"Info") {
        if let Ok(info_id) = info_ref.as_reference() {
            if let Ok(lopdf::Object::Dictionary(info)) = doc.get_object(info_id) {
                title = extract_string(info, b"Title");
                author = extract_string(info, b"Author");
                subject = extract_string(info, b"Subject");
                creator = extract_string(info, b"Creator");
            }
        }
    }

    let is_encrypted = doc.is_encrypted();

    // Get page size from first page — walk the parent chain for inherited MediaBox
    let mut page_width = 0.0_f64;
    let mut page_height = 0.0_f64;

    if let Some((&_num, &page_id)) = pages.iter().next() {
        let mut id = page_id;
        'tree: for _ in 0..8 {
            if let Ok(lopdf::Object::Dictionary(ref dict)) = doc.get_object(id) {
                if let Ok(lopdf::Object::Array(ref arr)) = dict.get(b"MediaBox") {
                    if arr.len() >= 4 {
                        let w = obj_to_f64(&arr[2]) - obj_to_f64(&arr[0]);
                        let h = obj_to_f64(&arr[3]) - obj_to_f64(&arr[1]);
                        if w > 0.0 && h > 0.0 {
                            page_width = w;
                            page_height = h;
                            break 'tree;
                        }
                    }
                }
                // Not found here — walk up to parent node
                if let Ok(parent_ref) = dict.get(b"Parent") {
                    if let Ok(parent_id) = parent_ref.as_reference() {
                        id = parent_id;
                        continue;
                    }
                }
            }
            break;
        }
    }

    // Convert PDF points to mm (1 point = 0.353 mm)
    let width_mm = page_width * 0.353;
    let height_mm = page_height * 0.353;

    Ok(json!({
        "pages": page_count,
        "fileSize": file.data.len(),
        "fileSizeFormatted": format_size(file.data.len()),
        "title": title,
        "author": author,
        "subject": subject,
        "creator": creator,
        "encrypted": is_encrypted,
        "pageWidth": width_mm,
        "pageHeight": height_mm,
        "pageSizeLabel": guess_page_size(width_mm, height_mm),
    }))
}

fn extract_string(dict: &lopdf::Dictionary, key: &[u8]) -> String {
    dict.get(key)
        .ok()
        .and_then(|v| match v {
            lopdf::Object::String(bytes, _) => {
                Some(String::from_utf8_lossy(bytes).to_string())
            }
            _ => None,
        })
        .unwrap_or_default()
}

fn obj_to_f64(obj: &lopdf::Object) -> f64 {
    match obj {
        lopdf::Object::Integer(n) => *n as f64,
        lopdf::Object::Real(n) => *n as f64,
        _ => 0.0,
    }
}

fn format_size(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn guess_page_size(w_mm: f64, h_mm: f64) -> String {
    let (w, h) = if w_mm > h_mm { (h_mm, w_mm) } else { (w_mm, h_mm) };

    // Check common sizes (with ~2mm tolerance)
    if (w - 210.0).abs() < 2.0 && (h - 297.0).abs() < 2.0 { return "A4".into(); }
    if (w - 216.0).abs() < 2.0 && (h - 279.0).abs() < 2.0 { return "US Letter".into(); }
    if (w - 216.0).abs() < 2.0 && (h - 356.0).abs() < 2.0 { return "US Legal".into(); }
    if (w - 148.0).abs() < 2.0 && (h - 210.0).abs() < 2.0 { return "A5".into(); }
    if (w - 297.0).abs() < 2.0 && (h - 420.0).abs() < 2.0 { return "A3".into(); }

    format!("{:.0} × {:.0} mm", w, h)
}
