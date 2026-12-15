//! Regression tests for the converters. Run with: cargo test
//!
//! Every test here reads the finished file back, because the bugs these guard
//! against all reported success. Tools that need the bundled programs are
//! covered by `self_test`, which CI runs inside the installed app.

use super::*;
use crate::{ConversionOptions, FileData};
use lopdf::{dictionary, Document, Object, Stream};

fn quiet(_: u8) {}

/// A PDF whose pages inherit their size and fonts, where each page has text, a
/// form XObject and an annotation holding secrets named after the page.
fn sample(pages: u32) -> FileData {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" });
    let mut kids: Vec<Object> = vec![];
    for n in 1..=pages {
        let xobj = doc.add_object(Stream::new(
            dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 9.into(), 9.into()] },
            format!("% FORM-{n}").into_bytes(),
        ));
        let annot = doc.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Text", "Contents" => Object::string_literal(format!("NOTE-{n}")) });
        let text = doc.add_object(Stream::new(dictionary! {}, format!("BT /F1 12 Tf 72 700 Td (TEXT-{n}) Tj ET").into_bytes()));
        let contents = doc.add_object(Object::Array(vec![text.into()])); // a reference to an array
        kids.push(
            doc.add_object(dictionary! {
                "Type" => "Page", "Parent" => pages_id, "Contents" => contents,
                "Annots" => vec![annot.into()], "PieceInfo" => dictionary! { "X" => xobj },
            })
            .into(),
        );
    }
    doc.objects.insert(
        pages_id,
        dictionary! {
            "Type" => "Pages", "Count" => pages as i64, "Kids" => kids, "Rotate" => 90,
            "MediaBox" => vec![0.into(), 0.into(), 300.into(), 400.into()],
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
        }
        .into(),
    );
    let info = doc.add_object(dictionary! { "Title" => Object::string_literal("TITLE-SECRET") });
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    doc.trailer.set("Info", info);
    let mut data = Vec::new();
    doc.save_to(&mut data).unwrap();
    FileData { name: "sample.pdf".into(), data }
}

/// Reload a finished file and return it with all of its text, decompressed.
fn reopen(data: &[u8]) -> (Document, String) {
    let doc = Document::load_mem(data).expect("output must be a readable PDF");
    let mut all = String::new();
    for obj in doc.objects.values() {
        all.push_str(&format!("{obj:?}"));
        if let Object::Stream(s) = obj {
            let bytes = s.decompressed_content().unwrap_or_else(|_| s.content.clone());
            all.push_str(&String::from_utf8_lossy(&bytes));
        }
        strings(obj, &mut all);
    }
    (doc, all)
}

fn strings(obj: &Object, out: &mut String) {
    match obj {
        Object::String(s, _) => out.push_str(&String::from_utf8_lossy(s)),
        Object::Array(a) => a.iter().for_each(|o| strings(o, out)),
        Object::Dictionary(d) => d.iter().for_each(|(_, o)| strings(o, out)),
        _ => {}
    }
}

/// Every object must be listed in the cross-reference table, or most readers
/// refuse the file. lopdf itself only finds objects through that table.
fn assert_pages(data: &[u8], expected: usize) {
    let (doc, _) = reopen(data);
    assert_eq!(doc.get_pages().len(), expected);
    for id in doc.get_pages().into_values() {
        let page = doc.get_object(id).unwrap().as_dict().unwrap();
        assert!(page.get(b"MediaBox").is_ok() || pdf_util::inherited(&doc, id, b"MediaBox").is_some());
    }
    let objects = data.windows(5).filter(|w| w == b" obj\n").count();
    assert!(doc.objects.len() + 1 >= objects, "{} of {objects} objects are reachable", doc.objects.len());
}

fn out(dir: &tempfile::TempDir) -> String {
    dir.path().join("out").to_string_lossy().into_owned()
}

fn options() -> ConversionOptions {
    ConversionOptions::default()
}

#[test]
fn redact_removes_everything_from_the_page() {
    let dir = tempfile::tempdir().unwrap();
    let opts = ConversionOptions { pages: Some("2".into()), ..options() };
    redact_pdf::convert(&sample(3), &out(&dir), Some(&opts), quiet).unwrap();
    let data = std::fs::read(out(&dir)).unwrap();
    assert_pages(&data, 3);
    let (_, all) = reopen(&data);
    for secret in ["TEXT-2", "FORM-2", "NOTE-2", "TITLE-SECRET"] {
        assert!(!all.contains(secret), "{secret} survived redaction");
    }
    for kept in ["TEXT-1", "TEXT-3", "NOTE-1"] {
        assert!(all.contains(kept), "{kept} should not have been touched");
    }
}

#[test]
fn split_files_hold_only_their_own_page() {
    let dir = tempfile::tempdir().unwrap();
    let opts = ConversionOptions { pages: Some("1,3".into()), ..options() };
    split_pdf::convert(&sample(3), &out(&dir), Some(&opts), quiet).unwrap();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(out(&dir)).unwrap()).unwrap();
    assert_eq!(zip.len(), 2);
    for (i, own, others) in [(0, "TEXT-1", ["-2", "-3"]), (1, "TEXT-3", ["-1", "-2"])] {
        let mut data = Vec::new();
        std::io::Read::read_to_end(&mut zip.by_index(i).unwrap(), &mut data).unwrap();
        assert_pages(&data, 1);
        let (doc, all) = reopen(&data);
        assert!(all.contains(own));
        for other in others {
            for kind in ["TEXT", "FORM", "NOTE"] {
                assert!(!all.contains(&format!("{kind}{other}")), "{kind}{other} leaked into {own}");
            }
        }
        // Inherited settings must come along.
        let id = doc.get_pages()[&1];
        assert_eq!(pdf_util::rotation(&doc, id), 90);
        assert_eq!(pdf_util::media_box(&doc, id), [0.0, 0.0, 300.0, 400.0]);
        assert!(all.contains("Helvetica"));
    }
}

#[test]
fn deleted_pages_are_really_gone() {
    let dir = tempfile::tempdir().unwrap();
    let opts = ConversionOptions { page_order: Some("3,0,1,1".into()), ..options() };
    manage_pages::convert(&sample(3), &out(&dir), Some(&opts), quiet).unwrap();
    let data = std::fs::read(out(&dir)).unwrap();
    assert_pages(&data, 4);
    let (doc, all) = reopen(&data);
    assert!(all.contains("TEXT-1") && all.contains("TEXT-3"));
    assert!(!all.contains("TEXT-2") && !all.contains("NOTE-2"));
    let ids: std::collections::HashSet<_> = doc.get_pages().into_values().collect();
    assert_eq!(ids.len(), 4, "a duplicated page needs its own object");
}

#[test]
fn merge_keeps_every_page() {
    let dir = tempfile::tempdir().unwrap();
    merge_pdfs::convert(&[sample(2), sample(3)], &out(&dir), None, quiet).unwrap();
    let data = std::fs::read(out(&dir)).unwrap();
    assert_pages(&data, 5);
    let (_, all) = reopen(&data);
    assert_eq!(all.matches("TEXT-1) Tj").count(), 2);
    assert!(all.contains("TEXT-3"));
}

#[test]
fn merge_needs_two_readable_files() {
    let dir = tempfile::tempdir().unwrap();
    assert!(merge_pdfs::convert(&[sample(1)], &out(&dir), None, quiet).unwrap_err().to_string().contains('2'));
    let bad = FileData { name: "bad.pdf".into(), data: vec![0; 10] };
    let err = merge_pdfs::convert(&[sample(1), bad], &out(&dir), None, quiet).unwrap_err().to_string();
    assert!(err.contains("bad.pdf"));
}

#[test]
fn stamping_keeps_the_original_text_and_fonts() {
    let dir = tempfile::tempdir().unwrap();
    let opts = ConversionOptions { start_number: Some(5), watermark_text: Some("Café (€)".into()), ..options() };
    watermark_pdf::convert(&sample(2), &out(&dir), Some(&opts), quiet).unwrap();
    let marked = FileData { name: "m.pdf".into(), data: std::fs::read(out(&dir)).unwrap() };
    add_page_numbers::convert(&marked, &out(&dir), Some(&opts), quiet).unwrap();
    let data = std::fs::read(out(&dir)).unwrap();
    assert_pages(&data, 2);
    let (doc, all) = reopen(&data);
    assert!(all.contains("TEXT-1") && all.contains("(5 / 6)") && all.contains("(6 / 6)"));
    for id in doc.get_pages().into_values() {
        let Some(Object::Dictionary(res)) = pdf_util::inherited(&doc, id, b"Resources") else { panic!() };
        let fonts = pdf_util::resolve_dict(&doc, res.get(b"Font").unwrap()).unwrap();
        for name in [&b"F1"[..], b"MorphWM", b"MorphPN"] {
            assert!(fonts.get(name).is_ok(), "font {} is missing", String::from_utf8_lossy(name));
        }
    }
    let cjk = ConversionOptions { watermark_text: Some("機密".into()), ..options() };
    assert!(watermark_pdf::convert(&sample(1), &out(&dir), Some(&cjk), quiet).is_err());
}

#[test]
fn rotate_adds_to_inherited_rotation() {
    let dir = tempfile::tempdir().unwrap();
    let opts = ConversionOptions { rotation: Some(90), pages: Some("1".into()), ..options() };
    rotate_pdf::convert(&sample(2), &out(&dir), Some(&opts), quiet).unwrap();
    let (doc, _) = reopen(&std::fs::read(out(&dir)).unwrap());
    let pages = doc.get_pages();
    assert_eq!((pdf_util::rotation(&doc, pages[&1]), pdf_util::rotation(&doc, pages[&2])), (180, 90));
}

#[test]
fn compress_keeps_every_page() {
    let dir = tempfile::tempdir().unwrap();
    let opts = ConversionOptions { compress_level: Some("high".into()), ..options() };
    compress_pdf::convert(&sample(3), &out(&dir), Some(&opts), quiet).unwrap();
    let data = std::fs::read(out(&dir)).unwrap();
    assert_pages(&data, 3);
    assert!(reopen(&data).1.contains("TEXT-3"));
}

#[test]
fn encrypted_input_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut doc = Document::load_mem(&sample(1).data).unwrap();
    doc.trailer.set("Encrypt", dictionary! { "Filter" => "Standard" });
    let mut data = Vec::new();
    doc.save_to(&mut data).unwrap();
    let file = FileData { name: "locked.pdf".into(), data };
    for result in [
        compress_pdf::convert(&file, &out(&dir), None, quiet),
        split_pdf::convert(&file, &out(&dir), None, quiet),
        redact_pdf::convert(&file, &out(&dir), None, quiet),
        watermark_pdf::convert(&file, &out(&dir), None, quiet),
        rotate_pdf::convert(&file, &out(&dir), None, quiet),
    ] {
        assert!(result.unwrap_err().to_string().contains("encrypted"));
    }
}

#[test]
fn docx_tabs_and_entities() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("word/document.xml", zip::write::FileOptions::default()).unwrap();
    zip.write_all("<w:p><w:pPr><w:tabs><w:tab w:val=\"left\"/></w:tabs></w:pPr><w:r><w:t>AA</w:t><w:tab/><w:t>&amp;lt; &#8364;</w:t></w:r></w:p><w:p><w:r><w:t>日本</w:t></w:r></w:p>".as_bytes()).unwrap();
    let file = FileData { name: "t.docx".into(), data: zip.finish().unwrap().into_inner() };
    let done = docx_to_pdf::convert(&file, &out(&dir), None, quiet).unwrap();
    assert!(done.message.contains("2 characters"));
    let text = pdf_extract::extract_text(out(&dir)).unwrap();
    assert!(text.contains("&lt; €") && text.contains("AA") && !text.contains("w:t"), "{text}");
}

#[test]
fn images_fill_the_page() {
    let dir = tempfile::tempdir().unwrap();
    let mut png = std::io::Cursor::new(Vec::new());
    ::image::DynamicImage::ImageRgba8(::image::RgbaImage::new(960, 960)).write_to(&mut png, ::image::ImageOutputFormat::Png).unwrap();
    let file = FileData { name: "i.png".into(), data: png.into_inner() };
    images_to_pdf::convert(&[file], &out(&dir), None, quiet).unwrap();
    let (_, all) = reopen(&std::fs::read(out(&dir)).unwrap());
    assert!(all.contains("DeviceRGB") && !all.contains("DeviceN"));
}
