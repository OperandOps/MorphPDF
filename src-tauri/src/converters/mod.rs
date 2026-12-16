pub mod page_spec;
pub mod pdf_util;
pub mod sidecar;
pub mod self_test;
pub mod docx_to_pdf;
pub mod pdf_to_docx;
pub mod images_to_pdf;
pub mod pdf_to_images;
pub mod merge_pdfs;
pub mod split_pdf;
pub mod compress_pdf;
pub mod rotate_pdf;
pub mod protect_pdf;
pub mod unlock_pdf;
pub mod pdf_info;
// New
pub mod create_pdf;
pub mod watermark_pdf;
pub mod redact_pdf;
pub mod add_page_numbers;
pub mod manage_pages;
// Tests
#[cfg(test)]
mod tests;
