//! Integration tests for MorphPDF converters.
//! Run with: cargo test

#[cfg(test)]
mod page_spec_tests {
    use crate::converters::page_spec;

    #[test]
    fn all_returns_every_page() {
        assert_eq!(page_spec::parse("all", 5).unwrap(), vec![1,2,3,4,5]);
    }

    #[test]
    fn empty_string_is_all() {
        assert_eq!(page_spec::parse("", 3).unwrap(), vec![1,2,3]);
    }

    #[test]
    fn single_page() {
        assert_eq!(page_spec::parse("3", 5).unwrap(), vec![3]);
    }

    #[test]
    fn range() {
        assert_eq!(page_spec::parse("2-4", 5).unwrap(), vec![2,3,4]);
    }

    #[test]
    fn mixed_spec() {
        assert_eq!(page_spec::parse("1,3-5,7", 10).unwrap(), vec![1,3,4,5,7]);
    }

    #[test]
    fn deduplicates() {
        assert_eq!(page_spec::parse("1,1,2,2", 5).unwrap(), vec![1,2]);
    }

    #[test]
    fn sorts_output() {
        assert_eq!(page_spec::parse("5,1,3", 5).unwrap(), vec![1,3,5]);
    }

    #[test]
    fn out_of_range_errors() {
        assert!(page_spec::parse("10", 5).is_err());
    }

    #[test]
    fn inverted_range_errors() {
        assert!(page_spec::parse("5-2", 10).is_err());
    }

    #[test]
    fn zero_page_errors() {
        assert!(page_spec::parse("0", 5).is_err());
    }

    #[test]
    fn invalid_string_errors() {
        assert!(page_spec::parse("abc", 5).is_err());
    }
}

#[cfg(test)]
mod merge_tests {
    use crate::{FileData, ConversionOptions};
    use crate::converters::merge_pdfs;

    fn make_simple_pdf(title: &str) -> Vec<u8> {
        // Minimal valid PDF with one blank page
        format!(
            "%PDF-1.4\n\
             1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n\
             2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n\
             3 0 obj<</Type/Page/MediaBox[0 0 612 792]/Parent 2 0 R>>endobj\n\
             xref\n0 4\n0000000000 65535 f\n\
             0000000009 00000 n\n\
             0000000058 00000 n\n\
             0000000115 00000 n\n\
             trailer<</Size 4/Root 1 0 R>>\n\
             startxref\n190\n%%EOF\n",
            title = title
        ).into_bytes()
    }

    #[test]
    fn merge_requires_two_files() {
        let file = FileData { name: "a.pdf".into(), data: make_simple_pdf("A") };
        let result = merge_pdfs::convert(
            &[file], "/tmp/out.pdf", None, |_| {}
        );
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("2"));
    }

    #[test]
    fn merge_rejects_empty_pdf() {
        // An empty PDF data should fail gracefully
        let bad = FileData { name: "bad.pdf".into(), data: vec![0u8; 10] };
        let good = FileData { name: "good.pdf".into(), data: make_simple_pdf("good") };
        let result = merge_pdfs::convert(
            &[good, bad], "/tmp/out_merge.pdf", None, |_| {}
        );
        // Should error, not panic
        assert!(result.is_err());
    }
}

#[cfg(test)]
mod compress_tests {
    use crate::{FileData, ConversionOptions};
    use crate::converters::compress_pdf;

    #[test]
    fn compress_rejects_oversized_input() {
        let huge = FileData {
            name: "huge.pdf".into(),
            // Fake data over 500MB limit
            data: vec![0u8; 501 * 1024 * 1024],
        };
        let result = compress_pdf::convert(&huge, "/tmp/out.pdf", None, |_| {});
        assert!(result.is_err());
        let msg = result.unwrap_err().to_string();
        assert!(msg.contains("500 MB") || msg.contains("limit"));
    }
}

#[cfg(test)]
mod images_to_pdf_tests {
    use crate::{FileData, ConversionOptions};
    use crate::converters::images_to_pdf;

    #[test]
    fn images_to_pdf_rejects_oversized_batch() {
        // Simulate a batch that exceeds 500MB total
        let big_image = FileData {
            name: "img.png".into(),
            data: vec![0u8; 501 * 1024 * 1024],
        };
        let result = images_to_pdf::convert(&[big_image], "/tmp/out.pdf", None, |_| {});
        assert!(result.is_err());
        let msg = result.unwrap_err().to_string();
        assert!(msg.contains("500 MB") || msg.contains("limit"));
    }
}
