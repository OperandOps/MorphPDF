//! `MorphPDF --self-test [report.txt]` runs the tools that depend on bundled
//! programs, inside the installed app, without opening a window. CI runs it on
//! clean machines because only the installed app proves packaging is right.

use super::*;
use crate::{ConversionOptions, FileData};

pub fn run() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
    let read = |name: &str| -> Result<FileData, String> {
        let data = std::fs::read(dir.path().join(name)).map_err(|e| format!("{name}: {e}"))?;
        Ok(FileData { name: name.into(), data })
    };
    let quiet = |_: u8| {};
    let err = |step: &'static str| move |e: Box<dyn std::error::Error>| format!("{step}: {e}");

    let qpdf = sidecar::locate("qpdf")?;
    let pdftoppm = sidecar::locate("pdftoppm")?;

    // A password with the characters that have caused trouble before.
    let opts = ConversionOptions {
        password: Some("--p@ss \"w\\rd é".into()),
        watermark_text: Some("SELF TEST".into()),
        opacity: Some("1".into()),
        position: Some("center".into()),
        page_count: Some(2),
        ..Default::default()
    };

    create_pdf::create(&path("blank.pdf"), Some(&opts), quiet).map_err(err("create"))?;
    watermark_pdf::convert(&read("blank.pdf")?, &path("text.pdf"), Some(&opts), quiet).map_err(err("watermark"))?;

    // Page tools: the result must open again with the right number of pages.
    let pages = |name: &str| -> Result<usize, String> {
        pdf_util::load(&read(name)?.data).map(|d| d.get_pages().len()).map_err(|e| format!("{name}: {e}"))
    };
    let edit = ConversionOptions { pages: Some("2".into()), page_order: Some("2,0,1".into()), ..Default::default() };
    let text = read("text.pdf")?;
    merge_pdfs::convert(&[text.clone(), text.clone()], &path("merged.pdf"), None, quiet).map_err(err("merge"))?;
    manage_pages::convert(&text, &path("managed.pdf"), Some(&edit), quiet).map_err(err("page manager"))?;
    redact_pdf::convert(&text, &path("redacted.pdf"), Some(&edit), quiet).map_err(err("redact"))?;
    compress_pdf::convert(&text, &path("small.pdf"), None, quiet).map_err(err("compress"))?;
    split_pdf::convert(&text, &path("split.zip"), None, quiet).map_err(err("split"))?;
    for (name, want) in [("merged.pdf", 4), ("managed.pdf", 3), ("redacted.pdf", 2), ("small.pdf", 2)] {
        let got = pages(name)?;
        if got != want {
            return Err(format!("{name}: expected {want} pages, got {got}"));
        }
    }

    protect_pdf::convert(&read("text.pdf")?, &path("locked.pdf"), Some(&opts), &qpdf, quiet).map_err(err("protect"))?;
    if pdf_util::load(&read("locked.pdf")?.data).is_ok() {
        return Err("protect: the output is not encrypted".into());
    }
    unlock_pdf::convert(&read("locked.pdf")?, &path("open.pdf"), Some(&opts), &qpdf, quiet).map_err(err("unlock"))?;
    pdf_util::load(&read("open.pdf")?.data).map_err(err("unlock output"))?;

    pdf_to_images::convert(&read("open.pdf")?, &path("pages.zip"), Some(&opts), &pdftoppm, quiet).map_err(err("images"))?;
    let bytes = read("pages.zip")?.data;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("images zip: {e}"))?;
    if zip.len() != 2 {
        return Err(format!("images: expected 2 pages, got {}", zip.len()));
    }
    let mut png = Vec::new();
    std::io::Read::read_to_end(&mut zip.by_index(0).map_err(|e| e.to_string())?, &mut png).map_err(|e| e.to_string())?;
    let page = ::image::load_from_memory(&png).map_err(|e| format!("images png: {e}"))?.to_luma8();
    // The watermark uses a font that isn't embedded. If the bundled renderer
    // can't find system fonts, the page comes out blank.
    if page.pixels().filter(|p| p.0[0] < 220).count() < 200 {
        return Err("images: the page rendered without its text (no usable fonts)".into());
    }
    Ok(())
}
