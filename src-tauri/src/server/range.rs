#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeParseResult {
    /// No Range header or multi-range fallback -> serve full 200 OK
    NoneOrFallback,
    /// Valid single byte range (inclusive start..=end)
    Single { start: u64, end: u64 },
    /// 416 Range Not Satisfiable
    Unsatisfiable,
}

/// Parse HTTP `Range` header according to RFC 9110 for a known `file_size`.
pub fn parse_range_header(header_val: Option<&str>, file_size: u64) -> RangeParseResult {
    let Some(raw) = header_val else {
        return RangeParseResult::NoneOrFallback;
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return RangeParseResult::NoneOrFallback;
    }

    let Some(spec) = trimmed.strip_prefix("bytes=") else {
        return RangeParseResult::NoneOrFallback;
    };

    // Multi-range (contains comma): fallback to 200 OK per protocol spec
    if spec.contains(',') {
        return RangeParseResult::NoneOrFallback;
    }

    if file_size == 0 {
        return RangeParseResult::Unsatisfiable;
    }

    let Some((start_str, end_str)) = spec.trim().split_once('-') else {
        return RangeParseResult::Unsatisfiable;
    };

    let start_str = start_str.trim();
    let end_str = end_str.trim();

    if start_str.is_empty() {
        // Suffix byte range: bytes=-N (last N bytes)
        let Ok(suffix_len) = end_str.parse::<u64>() else {
            return RangeParseResult::Unsatisfiable;
        };
        if suffix_len == 0 {
            return RangeParseResult::Unsatisfiable;
        }
        let start = file_size.saturating_sub(suffix_len);
        let end = file_size - 1;
        return RangeParseResult::Single { start, end };
    }

    let Ok(start) = start_str.parse::<u64>() else {
        return RangeParseResult::Unsatisfiable;
    };
    if start >= file_size {
        return RangeParseResult::Unsatisfiable;
    }

    if end_str.is_empty() {
        // Open-ended range: bytes=start-
        return RangeParseResult::Single {
            start,
            end: file_size - 1,
        };
    }

    let Ok(end) = end_str.parse::<u64>() else {
        return RangeParseResult::Unsatisfiable;
    };
    if end < start {
        return RangeParseResult::Unsatisfiable;
    }

    let clamped_end = end.min(file_size - 1);
    RangeParseResult::Single {
        start,
        end: clamped_end,
    }
}

pub fn check_if_range_matches(
    if_range: Option<&str>,
    etag: &str,
    last_modified: &str,
) -> bool {
    let Some(raw) = if_range else {
        return true;
    };
    let val = raw.trim();
    if val.is_empty() {
        return true;
    }
    if val.starts_with('"') || val.starts_with("W/\"") {
        return val == etag;
    }
    val == last_modified
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_range_normal() {
        assert_eq!(
            parse_range_header(Some("bytes=0-99"), 1000),
            RangeParseResult::Single { start: 0, end: 99 }
        );
        assert_eq!(
            parse_range_header(Some("bytes=500-2000"), 1000),
            RangeParseResult::Single { start: 500, end: 999 }
        );
    }

    #[test]
    fn test_range_open_and_suffix() {
        assert_eq!(
            parse_range_header(Some("bytes=900-"), 1000),
            RangeParseResult::Single { start: 900, end: 999 }
        );
        assert_eq!(
            parse_range_header(Some("bytes=-100"), 1000),
            RangeParseResult::Single { start: 900, end: 999 }
        );
        assert_eq!(
            parse_range_header(Some("bytes=-5000"), 1000),
            RangeParseResult::Single { start: 0, end: 999 }
        );
    }

    #[test]
    fn test_range_invalid_and_empty() {
        assert_eq!(
            parse_range_header(Some("bytes=1000-"), 1000),
            RangeParseResult::Unsatisfiable
        );
        assert_eq!(
            parse_range_header(Some("bytes=200-100"), 1000),
            RangeParseResult::Unsatisfiable
        );
        assert_eq!(
            parse_range_header(Some("bytes=-0"), 1000),
            RangeParseResult::Unsatisfiable
        );
        assert_eq!(
            parse_range_header(Some("bytes=0-0"), 0),
            RangeParseResult::Unsatisfiable
        );
    }

    #[test]
    fn test_multi_range_fallback() {
        assert_eq!(
            parse_range_header(Some("bytes=0-10, 20-30"), 1000),
            RangeParseResult::NoneOrFallback
        );
    }
}
