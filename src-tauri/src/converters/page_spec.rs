/// Parse page specifications like "1-3,5,7-9" or "all".
/// Returns a sorted Vec<u32> of 1-indexed page numbers.
/// `total` is the number of pages in the document.
pub fn parse(spec: &str, total: u32) -> Result<Vec<u32>, Box<dyn std::error::Error>> {
    if spec.trim().eq_ignore_ascii_case("all") || spec.trim().is_empty() {
        return Ok((1..=total).collect());
    }

    let mut pages: Vec<u32> = Vec::new();

    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() { continue; }

        if part.contains('-') {
            let bounds: Vec<&str> = part.splitn(2, '-').collect();
            if bounds.len() == 2 {
                let start: u32 = bounds[0].trim().parse()
                    .map_err(|_| format!("Invalid page number: '{}'", bounds[0].trim()))?;
                let end: u32 = bounds[1].trim().parse()
                    .map_err(|_| format!("Invalid page number: '{}'", bounds[1].trim()))?;

                if start < 1 {
                    return Err(format!("Page numbers start at 1, got {}", start).into());
                }
                if end > total {
                    return Err(format!(
                        "Page {} is out of range (document has {} pages)", end, total
                    ).into());
                }
                if start > end {
                    return Err(format!("Invalid range {}-{}", start, end).into());
                }

                for p in start..=end {
                    if !pages.contains(&p) { pages.push(p); }
                }
            }
        } else {
            let p: u32 = part.parse()
                .map_err(|_| format!("Invalid page number: '{}'", part))?;
            if p < 1 || p > total {
                return Err(format!(
                    "Page {} is out of range (document has {} pages)", p, total
                ).into());
            }
            if !pages.contains(&p) { pages.push(p); }
        }
    }

    pages.sort();
    Ok(pages)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all() {
        assert_eq!(parse("all", 5).unwrap(), vec![1,2,3,4,5]);
    }

    #[test]
    fn test_empty_is_all() {
        assert_eq!(parse("", 3).unwrap(), vec![1,2,3]);
    }

    #[test]
    fn test_single_page() {
        assert_eq!(parse("2", 5).unwrap(), vec![2]);
    }

    #[test]
    fn test_range() {
        assert_eq!(parse("2-4", 5).unwrap(), vec![2,3,4]);
    }

    #[test]
    fn test_mixed() {
        assert_eq!(parse("1,3-5,7", 10).unwrap(), vec![1,3,4,5,7]);
    }

    #[test]
    fn test_out_of_range() {
        assert!(parse("10", 5).is_err());
    }

    #[test]
    fn test_inverted_range() {
        assert!(parse("5-2", 10).is_err());
    }

    #[test]
    fn test_dedup() {
        assert_eq!(parse("1,1,2", 5).unwrap(), vec![1,2]);
    }
}
