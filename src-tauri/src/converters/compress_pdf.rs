use super::pdf_util;
use crate::{ConversionOptions, ConversionResult, FileData};
use lopdf::Object;

pub fn convert(
    file: &FileData,
    output_path: &str,
    options: Option<&ConversionOptions>,
    progress: impl Fn(u8),
) -> Result<ConversionResult, Box<dyn std::error::Error>> {
    // Guard against OOM — compress works by loading the full document twice
    // (original + recompressed). Reject files over 500MB to prevent OOM.
    const MAX_BYTES: usize = 500 * 1024 * 1024;
    if file.data.len() > MAX_BYTES {
        return Err(format!(
            "File size ({:.0} MB) exceeds the 500 MB compression limit.",
            file.data.len() as f64 / (1024.0 * 1024.0)
        ).into());
    }
    let original_size = file.data.len();
    progress(10);

    let mut doc = pdf_util::load(&file.data)?;
    let level = options.and_then(|o| o.compress_level.as_deref()).unwrap_or("medium");

    progress(25);

    if level == "high" {
        // Strip XMP metadata stream
        let metadata_id = doc.catalog().ok()
            .and_then(|cat| cat.get(b"Metadata").ok())
            .and_then(|v| v.as_reference().ok());
        if let Some(id) = metadata_id {
            if let Ok(lopdf::Object::Stream(ref mut s)) = doc.get_object_mut(id) {
                s.content = b"<?xpacket begin='' id='W5M0MpCehiHzreSzNTczkc9d'?><?xpacket end='w'?>".to_vec();
                s.dict.set("Length", Object::Integer(s.content.len() as i64));
                s.dict.remove(b"Filter");
            }
        }
        doc.trailer.remove(b"Info");
    }

    progress(45);

    for (_id, object) in doc.objects.iter_mut() {
        if let Object::Stream(ref mut stream) = object {
            let _ = stream.decompress();
            let _ = stream.compress();
        }
    }

    progress(75);
    pdf_util::finalize(&mut doc); // must come before renumbering: no dangling references
    doc.renumber_objects();
    doc.compress();

    // Save to a temp file in the same directory as output so rename is atomic.
    // Using tempfile::Builder ensures cleanup on drop if anything fails after this point.
    progress(88);
    let output_dir = std::path::Path::new(output_path)
        .parent()
        .unwrap_or(std::path::Path::new("."));
    let temp_file = tempfile::Builder::new()
        .prefix(".morphpdf_compress_")
        .suffix(".tmp")
        .tempfile_in(output_dir)?;
    let temp_path = temp_file.path().to_path_buf();
    doc.save(&temp_path)?;
    progress(93);

    let new_size = std::fs::metadata(&temp_path)?.len() as usize;

    if new_size >= original_size {
        // Compression made it larger or equal — temp_file drops and cleans itself up
        drop(temp_file);
        std::fs::write(output_path, &file.data)?;
        progress(100);
        return Ok(ConversionResult {
            success: true,
            output_path: output_path.to_string(),
            message: format!(
                "Already optimized — file saved as-is ({})",
                format_size(original_size)
            ),
        });
    }

    // Compressed version is smaller — persist it to the real output path
    temp_file.persist(output_path)
        .map_err(|e| e.error)?;
    progress(100);

    let reduction = (original_size - new_size) as f64 / original_size as f64 * 100.0;

    Ok(ConversionResult {
        success: true,
        output_path: output_path.to_string(),
        message: format!(
            "Compressed: {} → {} ({:.1}% smaller)",
            format_size(original_size),
            format_size(new_size),
            reduction
        ),
    })
}

fn format_size(bytes: usize) -> String {
    if bytes < 1024 { format!("{} B", bytes) }
    else if bytes < 1024 * 1024 { format!("{:.1} KB", bytes as f64 / 1024.0) }
    else { format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0)) }
}
