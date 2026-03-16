use crate::{ConversionOptions, ConversionResult, FileData};
use std::io::Write;
use zip::write::FileOptions;
use zip::ZipWriter;

pub fn convert(
    file: &FileData,
    output_path: &str,
    _options: Option<&ConversionOptions>,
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
    let text = pdf_extract::extract_text_from_mem(&file.data)
        .map_err(|e| format!("Failed to extract text from PDF: {}", e))?;

    if text.trim().is_empty() {
        return Err("Could not extract any text from this PDF. It may be a scanned document (image-only).".into());
    }

    progress(50);
    let line_count = text.lines().count();
    let est_pages = (line_count / 45).max(1);

    create_docx_from_text(&text, output_path)?;
    progress(100);

    Ok(ConversionResult {
        success: true,
        output_path: output_path.to_string(),
        message: format!(
            "Converted PDF to DOCX (~{} page{} of text extracted)",
            est_pages, if est_pages > 1 { "s" } else { "" }
        ),
    })
}

fn create_docx_from_text(text: &str, output_path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let file = std::fs::File::create(output_path)?;
    let mut zip = ZipWriter::new(file);
    let opts = FileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    zip.start_file("[Content_Types].xml", opts)?;
    zip.write_all(br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
</Types>"#)?;

    zip.start_file("_rels/.rels", opts)?;
    zip.write_all(br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#)?;

    zip.start_file("word/_rels/document.xml.rels", opts)?;
    zip.write_all(br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
</Relationships>"#)?;

    zip.start_file("word/styles.xml", opts)?;
    zip.write_all(br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults>
    <w:rPrDefault><w:rPr>
      <w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:cs="Calibri"/>
      <w:sz w:val="22"/><w:szCs w:val="22"/><w:lang w:val="en-US"/>
    </w:rPr></w:rPrDefault>
    <w:pPrDefault><w:pPr>
      <w:spacing w:after="160" w:line="259" w:lineRule="auto"/>
    </w:pPr></w:pPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:styleId="Normal" w:default="1">
    <w:name w:val="Normal"/>
  </w:style>
</w:styles>"#)?;

    let mut doc = String::with_capacity(text.len() * 2);
    doc.push_str(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
            xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <w:body>
"#);
    for line in text.lines() {
        let escaped = xml_escape(line);
        doc.push_str("    <w:p><w:r><w:t xml:space=\"preserve\">");
        doc.push_str(&escaped);
        doc.push_str("</w:t></w:r></w:p>\n");
    }
    doc.push_str(r#"    <w:sectPr>
      <w:pgSz w:w="11906" w:h="16838"/>
      <w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>
    </w:sectPr>
  </w:body>
</w:document>"#);

    zip.start_file("word/document.xml", opts)?;
    zip.write_all(doc.as_bytes())?;
    zip.finish()?;
    Ok(())
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
