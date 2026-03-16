use crate::{ConversionOptions, ConversionResult, FileData};
use ::image::io::Reader as ImageReader;
use printpdf::{PdfDocument, Mm, Image, ImageTransform};
use std::fs::File;
use std::io::{BufWriter, Cursor};

/// Convert one or more images into a single PDF.
/// Pure Rust — uses the `image` crate for decoding and `printpdf` for PDF creation.
pub fn convert(
    files: &[FileData],
    output_path: &str,
    options: Option<&ConversionOptions>,
    progress: impl Fn(u8),
) -> Result<ConversionResult, Box<dyn std::error::Error>> {
    // Guard against OOM — reject if total image data exceeds 500MB
    const MAX_TOTAL_BYTES: usize = 500 * 1024 * 1024;
    let total_bytes: usize = files.iter().map(|f| f.data.len()).sum();
    if total_bytes > MAX_TOTAL_BYTES {
        return Err(format!(
            "Total image size ({:.0} MB) exceeds the 500 MB limit. \
             Split the images into smaller batches.",
            total_bytes as f64 / (1024.0 * 1024.0)
        ).into());
    }
    let page_size = options
        .and_then(|o| o.page_size.as_deref())
        .unwrap_or("a4");
    let orientation = options
        .and_then(|o| o.orientation.as_deref())
        .unwrap_or("portrait");
    // quality: "high" = full resolution, "medium" = 75%, "low" = 50%
    let quality = options
        .and_then(|o| o.quality.as_deref())
        .unwrap_or("high");

    progress(5);

    let (base_w, base_h): (f64, f64) = match page_size {
        "letter" => (215.9, 279.4),
        "legal" => (215.9, 355.6),
        "fit" => (0.0, 0.0),
        _ => (210.0, 297.0), // A4
    };

    // Load first image to initialize the document
    let first_img = load_and_scale(
        ImageReader::new(Cursor::new(&files[0].data))
            .with_guessed_format()?
            .decode()?,
        quality,
    );

    let (pw, ph) = calc_page_dims(
        first_img.width(), first_img.height(),
        base_w, base_h, orientation,
    );

    let title = files[0].name.rsplit_once('.').map(|(n, _)| n).unwrap_or(&files[0].name);
    let (doc, page1, layer1) = PdfDocument::new(title, Mm(pw), Mm(ph), "Layer 1");

    // Add first image
    embed_image(doc.get_page(page1).get_layer(layer1), &first_img, pw, ph)?;

    // Add remaining images
    for file in files.iter().skip(1) {
        let img = load_and_scale(
            ImageReader::new(Cursor::new(&file.data))
                .with_guessed_format()?
                .decode()?,
            quality,
        );

        let (pw, ph) = calc_page_dims(
            img.width(), img.height(),
            base_w, base_h, orientation,
        );

        let (page, layer) = doc.add_page(Mm(pw), Mm(ph), "Layer 1");
        embed_image(doc.get_page(page).get_layer(layer), &img, pw, ph)?;
    }

    progress(90);
    let out = File::create(output_path)?;
    doc.save(&mut BufWriter::new(out))?;
    progress(100);

    Ok(ConversionResult {
        success: true,
        output_path: output_path.to_string(),
        message: format!(
            "Combined {} image{} into PDF",
            files.len(),
            if files.len() > 1 { "s" } else { "" }
        ),
    })
}

/// Downscale an image based on the quality setting.
/// "high" -> original resolution  "medium" -> 75%  "low" -> 50%
fn load_and_scale(img: ::image::DynamicImage, quality: &str) -> ::image::DynamicImage {
    let (w, h) = (img.width(), img.height());
    match quality {
        "low" => img.resize(
            (w as f64 * 0.5) as u32,
            (h as f64 * 0.5) as u32,
            ::image::imageops::FilterType::Triangle,
        ),
        "medium" => img.resize(
            (w as f64 * 0.75) as u32,
            (h as f64 * 0.75) as u32,
            ::image::imageops::FilterType::Triangle,
        ),
        _ => img,
    }
}

fn calc_page_dims(
    img_w: u32, img_h: u32,
    base_w: f64, base_h: f64,
    orientation: &str,
) -> (f64, f64) {
    if base_w == 0.0 {
        let w = img_w as f64 / 96.0 * 25.4;
        let h = img_h as f64 / 96.0 * 25.4;
        return (w, h);
    }

    let (mut w, mut h) = (base_w, base_h);

    match orientation {
        "landscape" => {
            if h > w { std::mem::swap(&mut w, &mut h); }
        }
        "auto" => {
            let img_landscape = img_w > img_h;
            if img_landscape && h > w { std::mem::swap(&mut w, &mut h); }
            if !img_landscape && w > h { std::mem::swap(&mut w, &mut h); }
        }
        _ => {}
    }

    (w, h)
}

fn embed_image(
    layer: printpdf::PdfLayerReference,
    img: &::image::DynamicImage,
    page_w: f64,
    page_h: f64,
) -> Result<(), Box<dyn std::error::Error>> {
    let (img_w, img_h) = (img.width() as f64, img.height() as f64);

    let margin: f64 = 10.0;
    let usable_w = page_w - margin * 2.0;
    let usable_h = page_h - margin * 2.0;

    let img_w_mm = img_w / 96.0 * 25.4;
    let img_h_mm = img_h / 96.0 * 25.4;

    let scale: f64 = (usable_w / img_w_mm).min(usable_h / img_h_mm).min(1.0);

    let display_w = img_w_mm * scale;
    let display_h = img_h_mm * scale;

    let x = (page_w - display_w) / 2.0;
    let y = (page_h - display_h) / 2.0;

    // With embedded_images feature, we can use from_dynamic_image directly
    let pdf_image = Image::from_dynamic_image(img);

    pdf_image.add_to_layer(
        layer,
        ImageTransform {
            translate_x: Some(Mm(x)),
            translate_y: Some(Mm(y)),
            scale_x: Some(scale),
            scale_y: Some(scale),
            ..Default::default()
        },
    );

    Ok(())
}
