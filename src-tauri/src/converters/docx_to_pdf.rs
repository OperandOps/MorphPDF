use crate::{ConversionOptions, ConversionResult, FileData};
use printpdf::*;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufWriter, Cursor, Read};
use zip::ZipArchive;
use ::image::load_from_memory;

/// Convert DOCX to PDF using pure Rust.
///
/// Handles:
/// - Paragraphs with styles (Heading1/2/3, Title, body)
/// - Bold, italic
/// - Basic lists (numbered and bulleted)
/// - Page breaks
/// - Embedded images (PNG, JPEG, GIF, BMP, TIFF) — scaled to fit page width
pub fn convert(
    file: &FileData,
    output_path: &str,
    _options: Option<&ConversionOptions>,
    progress: impl Fn(u8),
) -> Result<ConversionResult, Box<dyn std::error::Error>> {
    progress(5);

    let cursor = Cursor::new(&file.data);
    let mut archive = ZipArchive::new(cursor)?;

    // ── Parse relationships: rId -> "media/imageX.ext" ────────────────────
    let rels = parse_rels(&mut archive);

    // ── Extract all media files into memory ───────────────────────────────
    // key = "media/image1.png" (relative to word/ directory)
    let images = extract_media(&mut archive, &rels);

    // ── Read document.xml ────────────────────────────────────────────────
    let mut doc_xml = String::new();
    {
        let mut entry = archive.by_name("word/document.xml")?;
        entry.read_to_string(&mut doc_xml)?;
    }

    progress(15);

    let paragraphs = parse_docx_xml(&doc_xml);
    let total = paragraphs.len().max(1);

    // ── Set up PDF ────────────────────────────────────────────────────────
    let page_w_mm   = 210.0_f64;
    let page_h_mm   = 297.0_f64;
    let margin_mm   = 25.0_f64;
    let max_y       = page_h_mm - margin_mm;
    let usable_w    = page_w_mm - margin_mm * 2.0;
    let usable_h    = max_y - margin_mm;

    let (doc, page1, layer1) = PdfDocument::new(
        &file.name, Mm(page_w_mm), Mm(page_h_mm), "Layer 1",
    );

    let font_regular = doc.add_builtin_font(BuiltinFont::Helvetica)?;
    let font_bold    = doc.add_builtin_font(BuiltinFont::HelveticaBold)?;
    let font_italic  = doc.add_builtin_font(BuiltinFont::HelveticaOblique)?;

    let mut current_layer = doc.get_page(page1).get_layer(layer1);
    let mut y_pos = max_y - margin_mm;
    let mut page_count = 1_u32;
    let mut unsupported = 0_usize;

    // ── Render loop ───────────────────────────────────────────────────────
    for (idx, para) in paragraphs.iter().enumerate() {
        // Emit progress 15→90 across paragraphs
        if idx % 20 == 0 {
            progress(15 + (75 * idx / total) as u8);
        }

        // ── Embedded image ────────────────────────────────────────────────
        if let Some(ref rel_id) = para.image_rel_id {
            if let Some(media_path) = rels.get(rel_id) {
                if let Some(img_bytes) = images.get(media_path) {
                    if let Ok(dyn_img) = load_from_memory(img_bytes) {
                        let img_px_w: f64 = dyn_img.width() as f64;
                        let img_px_h: f64 = dyn_img.height() as f64;

                        // Guard against zero dimensions — skip degenerate images
                        if img_px_w == 0.0 || img_px_h == 0.0 {
                            continue;
                        }

                        // Scale image to fit within usable page width, max 80% page height
                        let max_w_mm = usable_w;
                        let max_h_mm = usable_h * 0.8;
                        let img_aspect = img_px_w / img_px_h;

                        let (disp_w, disp_h) = {
                            let by_width_h = max_w_mm / img_aspect;
                            if by_width_h <= max_h_mm {
                                (max_w_mm, by_width_h)
                            } else {
                                (max_h_mm * img_aspect, max_h_mm)
                            }
                        };

                        // Page break if image doesn't fit
                        if y_pos - disp_h < margin_mm {
                            let (np, nl) = doc.add_page(Mm(page_w_mm), Mm(page_h_mm), "Layer 1");
                            current_layer = doc.get_page(np).get_layer(nl);
                            y_pos = max_y - margin_mm;
                            page_count += 1;
                        }

                        let img_y = y_pos - disp_h;

                        // Scale factors: printpdf Image uses pixel -> mm via DPI internally.
                        // We supply explicit scale = display_mm / natural_mm_at_96dpi
                        let natural_w_mm = img_px_w / 96.0 * 25.4;
                        let natural_h_mm = img_px_h / 96.0 * 25.4;
                        let scale_x = disp_w / natural_w_mm;
                        let scale_y = disp_h / natural_h_mm;

                        let pdf_image = Image::from_dynamic_image(&super::images_to_pdf::flatten(&dyn_img));
                        pdf_image.add_to_layer(
                            current_layer.clone(),
                            ImageTransform {
                                translate_x: Some(Mm(margin_mm)),
                                translate_y: Some(Mm(img_y)),
                                scale_x: Some(scale_x),
                                scale_y: Some(scale_y),
                                dpi: Some(96.0),
                                ..Default::default()
                            },
                        );

                        y_pos = img_y - 4.0; // small gap after image
                        continue;
                    }
                }
            }
        }

        // ── Text paragraph ────────────────────────────────────────────────
        let (font_size, spacing_before, spacing_after, is_bold) = match para.style.as_str() {
            "Heading1" | "heading 1" | "Heading 1" => (18.0_f64, 8.0_f64, 4.0_f64, true),
            "Heading2" | "heading 2" | "Heading 2" => (15.0_f64, 6.0_f64, 3.0_f64, true),
            "Heading3" | "heading 3" | "Heading 3" => (13.0_f64, 5.0_f64, 2.0_f64, true),
            "Title"                                 => (22.0_f64, 10.0_f64, 6.0_f64, true),
            _                                       => (11.0_f64, 1.0_f64, 1.5_f64, para.bold),
        };

        if para.page_break || y_pos - spacing_before - font_size * 0.353 < margin_mm {
            let (np, nl) = doc.add_page(Mm(page_w_mm), Mm(page_h_mm), "Layer 1");
            current_layer = doc.get_page(np).get_layer(nl);
            y_pos = max_y - margin_mm;
            page_count += 1;
        }

        y_pos -= spacing_before;

        // The built-in fonts cover Latin text only. Show a visible "?" and tell
        // the user, rather than silently dropping what was there.
        let text = &para
            .text
            .chars()
            .map(|c| match c {
                '◦' => '-',
                c if super::pdf_util::win_ansi(c).is_some() => c,
                _ => { unsupported += 1; '?' }
            })
            .collect::<String>();
        if text.is_empty() { y_pos -= spacing_after; continue; }

        let chars_per_line = (usable_w / (font_size * 0.22)).floor() as usize;
        let lines = word_wrap(text, chars_per_line.max(20));

        let font = if is_bold || para.bold {
            &font_bold
        } else if para.italic {
            &font_italic
        } else {
            &font_regular
        };

        for line in &lines {
            if y_pos < margin_mm {
                let (np, nl) = doc.add_page(Mm(page_w_mm), Mm(page_h_mm), "Layer 1");
                current_layer = doc.get_page(np).get_layer(nl);
                y_pos = max_y - margin_mm;
                page_count += 1;
            }
            current_layer.use_text(line, font_size, Mm(margin_mm), Mm(y_pos), font);
            y_pos -= font_size * 0.353 + 1.2;
        }

        y_pos -= spacing_after;
    }

    progress(92);
    let out_file = File::create(output_path)?;
    doc.save(&mut BufWriter::new(out_file))?;
    progress(100);

    Ok(ConversionResult {
        success: true,
        output_path: output_path.to_string(),
        message: format!(
            "Converted to PDF ({} page{}){}",
            page_count,
            if page_count > 1 { "s" } else { "" },
            if unsupported > 0 {
                format!(". {unsupported} characters aren't supported yet and were replaced with \"?\"")
            } else {
                String::new()
            }
        ),
    })
}

// ─── Relationship parsing ─────────────────────────────────────────────────────

/// Parse word/_rels/document.xml.rels → HashMap<rId, "media/imageX.ext">
/// Only returns image relationships.
fn parse_rels(archive: &mut ZipArchive<Cursor<&Vec<u8>>>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut xml = String::new();
    if let Ok(mut entry) = archive.by_name("word/_rels/document.xml.rels") {
        let _ = entry.read_to_string(&mut xml);
    }
    // Find every Relationship element that is an image
    let mut pos = 0;
    while let Some(rel_start) = xml[pos..].find("<Relationship") {
        let abs = pos + rel_start;
        let end = xml[abs..].find('>').map(|i| abs + i + 1).unwrap_or(xml.len());
        let chunk = &xml[abs..end];

        if chunk.contains("/image") {
            let id     = attr_value(chunk, "Id");
            let target = attr_value(chunk, "Target");
            if let (Some(id), Some(target)) = (id, target) {
                // Target may be "media/imageX.ext" or "../media/imageX.ext"
                let clean = target.trim_start_matches("../").to_string();
                map.insert(id, clean);
            }
        }
        pos = end;
    }
    map
}

/// Extract all media files referenced by images map.
/// Returns HashMap<"media/imageX.ext", bytes>
fn extract_media(
    archive: &mut ZipArchive<Cursor<&Vec<u8>>>,
    rels: &HashMap<String, String>,
) -> HashMap<String, Vec<u8>> {
    let mut out = HashMap::new();
    let paths: Vec<String> = rels.values().cloned().collect();
    for media_path in paths {
        // In the ZIP they live under word/media/...
        let zip_path = format!("word/{}", media_path);
        if let Ok(mut entry) = archive.by_name(&zip_path) {
            let mut buf = Vec::new();
            if entry.read_to_end(&mut buf).is_ok() {
                out.insert(media_path, buf);
            }
        }
    }
    out
}

fn attr_value(xml_chunk: &str, attr: &str) -> Option<String> {
    let needle = format!("{}=\"", attr);
    let start = xml_chunk.find(&needle)? + needle.len();
    let end   = xml_chunk[start..].find('"')? + start;
    Some(xml_chunk[start..end].to_string())
}

// ─── Document parsing ─────────────────────────────────────────────────────────

#[derive(Debug, Default)]
struct Paragraph {
    text: String,
    style: String,
    bold: bool,
    italic: bool,
    page_break: bool,
    image_rel_id: Option<String>, // set when paragraph contains a drawing
}

fn parse_docx_xml(xml: &str) -> Vec<Paragraph> {
    let mut paragraphs = Vec::new();
    let mut pos = 0;
    while pos < xml.len() {
        if let Some(p_start) = find_tag_start(xml, pos, "w:p") {
            if let Some(p_end) = find_tag_end(xml, p_start, "w:p") {
                paragraphs.push(parse_paragraph(&xml[p_start..p_end]));
                pos = p_end;
            } else {
                pos = p_start + 1;
            }
        } else {
            break;
        }
    }
    paragraphs
}

fn parse_paragraph(xml: &str) -> Paragraph {
    let mut para = Paragraph::default();

    if let Some(style) = extract_attr(xml, "w:pStyle", "w:val") {
        para.style = style;
    }

    if xml.contains("w:br") && xml.contains("type=\"page\"") { para.page_break = true; }
    if xml.contains("<w:pageBreakBefore")                    { para.page_break = true; }
    if xml.contains("<w:b/>") || xml.contains("<w:b ")       { para.bold = true; }
    if xml.contains("<w:i/>") || xml.contains("<w:i ")       { para.italic = true; }

    // ── Image detection ───────────────────────────────────────────────────
    // <w:drawing> contains <a:blip r:embed="rId5"/>
    if xml.contains("<w:drawing") {
        if let Some(embed_id) = extract_embed_id(xml) {
            para.image_rel_id = Some(embed_id);
            return para; // Don't try to parse text from drawing paragraphs
        }
    }

    // ── Text extraction ───────────────────────────────────────────────────
    let mut text_parts: Vec<String> = Vec::new();
    let mut rest = xml;
    while let Some(lt) = rest.find('<') {
        rest = &rest[lt + 1..];
        let Some(gt) = rest.find('>') else { break };
        let (tag, after) = (&rest[..gt], &rest[gt + 1..]);
        rest = after;
        // The full name matters: <w:tab>, <w:tabs> and <w:tbl> also start "w:t".
        let name = tag.trim_end_matches('/').split_whitespace().next().unwrap_or("");
        match name {
            "w:t" if !tag.ends_with('/') => {
                let Some(end) = after.find("</w:t>") else { break };
                text_parts.push(decode_xml_entities(&after[..end]));
                rest = &after[end + 6..];
            }
            // Tab stops are declared as <w:tab w:val=...>; a typed tab has no value.
            "w:tab" if !tag.contains("w:val") => text_parts.push("    ".into()),
            "w:br" | "w:cr" => text_parts.push(" ".into()),
            "w:noBreakHyphen" => text_parts.push("-".into()),
            _ => {}
        }
    }

    if xml.contains("<w:numId") {
        let level = extract_attr(xml, "w:ilvl", "w:val")
            .unwrap_or_default().parse::<usize>().unwrap_or(0);
        let indent = "  ".repeat(level);
        let bullet = if level == 0 { "•" } else { "◦" };
        para.text = format!("{}  {} {}", indent, bullet, text_parts.join(""));
    } else {
        para.text = text_parts.join("");
    }

    para
}

/// Extract the r:embed relationship ID from a <w:drawing> block.
fn extract_embed_id(xml: &str) -> Option<String> {
    // Look for r:embed="rIdX" anywhere in the drawing XML
    let needle = "r:embed=\"";
    let start = xml.find(needle)? + needle.len();
    let end   = xml[start..].find('"')? + start;
    Some(xml[start..end].to_string())
}

// ─── XML helpers ──────────────────────────────────────────────────────────────

fn find_tag_start(xml: &str, from: usize, tag: &str) -> Option<usize> {
    let p1 = xml[from..].find(&format!("<{} ", tag)).map(|i| from + i);
    let p2 = xml[from..].find(&format!("<{}>", tag)).map(|i| from + i);
    match (p1, p2) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None)    => Some(a),
        (None, Some(b))    => Some(b),
        _                  => None,
    }
}

fn find_tag_end(xml: &str, from: usize, tag: &str) -> Option<usize> {
    let close = format!("</{}>", tag);
    xml[from..].find(&close).map(|i| from + i + close.len())
}

fn extract_attr(xml: &str, tag: &str, attr: &str) -> Option<String> {
    let tag_start = xml.find(&format!("<{}", tag))?;
    let section_end = xml[tag_start..].find('>')? + tag_start;
    let section = &xml[tag_start..section_end];
    let needle = format!("{}=\"", attr);
    let attr_start = section.find(&needle)? + needle.len();
    let attr_end   = section[attr_start..].find('"')? + attr_start;
    Some(section[attr_start..attr_end].to_string())
}

/// Decode XML entities in one pass, so "&amp;lt;" stays the text "&lt;".
fn decode_xml_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let decoded = rest.find(';').and_then(|end| {
            let name = &rest[1..end];
            let c = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let num = name.strip_prefix('#')?;
                    let code = match num.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => num.parse().ok()?,
                    };
                    char::from_u32(code)?
                }
            };
            Some((c, end + 1))
        });
        let (c, used) = decoded.unwrap_or(('&', 1));
        out.push(c);
        rest = &rest[used..];
    }
    out.push_str(rest);
    out
}

fn word_wrap(text: &str, max_chars: usize) -> Vec<String> {
    if text.len() <= max_chars { return vec![text.to_string()]; }
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if current.is_empty() {
            current = word.to_string();
        } else if current.len() + 1 + word.len() <= max_chars {
            current.push(' '); current.push_str(word);
        } else {
            lines.push(current);
            current = word.to_string();
        }
    }
    if !current.is_empty() { lines.push(current); }
    if lines.is_empty() { vec![text.to_string()] } else { lines }
}
