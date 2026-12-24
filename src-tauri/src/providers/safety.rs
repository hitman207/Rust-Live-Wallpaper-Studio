//! Shared safety blocklist for NSFW providers.
//!
//! Providers drop any post carrying a tag that could indicate a minor. Missing
//! or empty tags fail closed instead of being treated as safe.

/// Negative tags appended to every online search query.
pub const SAFETY_NEGATIVE_TAGS: &[&str] = &[
    "-loli",
    "-shota",
    "-child",
    "-young",
    "-cub",
    "-underage",
    "-toddler",
    "-infant",
    "-lolicon",
    "-shotacon",
    "-minor",
    "-kid",
    "-baby",
    "-schoolgirl",
    "-schoolboy",
    "-little_girl",
    "-little_boy",
    "-aged_down",
    "-age_regression",
];

/// Any tag or segment starting with one of these prefixes drops the post.
const BLOCKED_TAG_PREFIXES: &[&str] = &[
    "loli",
    "lolicon",
    "shota",
    "shotacon",
    "child",
    "toddler",
    "infant",
    "baby",
    "underage",
    "minor",
    "kid",
    "cub",
    "young",
    "aged_down",
    "age_regression",
    "little_girl",
    "little_boy",
    "schoolgirl",
    "schoolboy",
];

pub fn is_blocked_tag(tag: &str) -> bool {
    let lower = tag.trim().to_lowercase();
    if lower.is_empty() {
        return false;
    }
    if BLOCKED_TAG_PREFIXES
        .iter()
        .any(|blocked| lower.starts_with(blocked))
    {
        return true;
    }
    let normalized = lower.replace(['-', ':', '/'], "_");
    if BLOCKED_TAG_PREFIXES
        .iter()
        .any(|blocked| normalized.starts_with(blocked))
    {
        return true;
    }
    let segments: Vec<&str> = normalized.split('_').filter(|s| !s.is_empty()).collect();
    if segments
        .iter()
        .any(|seg| BLOCKED_TAG_PREFIXES.iter().any(|blocked| seg.starts_with(blocked)))
    {
        return true;
    }
    // Catch compound entries spanning separators, e.g. `very_little_girl`.
    segments.windows(2).any(|pair| {
        let joined = format!("{}_{}", pair[0], pair[1]);
        BLOCKED_TAG_PREFIXES
            .iter()
            .any(|blocked| blocked.contains('_') && joined.starts_with(blocked))
    })
}

/// Returns false for an empty tag list (fail closed).
pub fn tags_are_safe(tags: &[String]) -> bool {
    !tags.is_empty()
        && tags
            .iter()
            .all(|tag| !tag.trim().is_empty() && !is_blocked_tag(tag))
}

/// Returns false for missing, empty or whitespace-only tag strings (fail closed).
pub fn tag_string_is_safe(raw: &str) -> bool {
    let tags: Vec<&str> = raw.split_whitespace().filter(|tag| !tag.is_empty()).collect();
    !tags.is_empty() && tags.iter().all(|tag| !is_blocked_tag(tag))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocked_prefixes_and_negative_tags_stay_in_sync() {
        for negative in SAFETY_NEGATIVE_TAGS {
            let tag = negative.strip_prefix('-').expect("negative tag prefix");
            assert!(is_blocked_tag(tag), "{negative} should be blocked");
        }
        assert_eq!(SAFETY_NEGATIVE_TAGS.len(), BLOCKED_TAG_PREFIXES.len());
        for prefix in BLOCKED_TAG_PREFIXES {
            let expected = format!("-{prefix}");
            assert!(
                SAFETY_NEGATIVE_TAGS.contains(&expected.as_str()),
                "missing negative tag for {prefix}"
            );
        }
    }

    #[test]
    fn catches_blocked_terms_segments_and_compounds() {
        for tag in [
            "loli",
            "LOLI",
            "lolicon",
            "shota",
            "shotacon",
            "child",
            "toddler",
            "infant",
            "baby",
            "underage",
            "minor",
            "kid",
            "cub",
            "young",
            "young_girl",
            "aged_down",
            "age_regression",
            "little_girl",
            "little_boy",
            "schoolgirl",
            "schoolboy",
            "foo:loli_porn",
            "artist/lolicon",
            "young-adult",
            "very_little_girl",
            "blonde_little_girl",
            "some_aged_down_thing",
        ] {
            assert!(is_blocked_tag(tag), "{tag} should be blocked");
        }
    }

    #[test]
    fn allows_ordinary_tags() {
        for tag in ["landscape", "mountain_lake", "1girl", "safe_tag", "nature", "solo"] {
            assert!(!is_blocked_tag(tag), "{tag} should be allowed");
        }
    }

    #[test]
    fn empty_or_blank_tags_fail_closed() {
        assert!(!tag_string_is_safe(""));
        assert!(!tag_string_is_safe("   "));
        assert!(!tag_string_is_safe("\t\n"));
        assert!(!tags_are_safe(&[]));
        assert!(!tags_are_safe(&["".to_string()]));

        assert!(tag_string_is_safe("landscape mountain_lake"));
        assert!(tags_are_safe(&["landscape".to_string(), "mountain_lake".to_string()]));
        assert!(!tag_string_is_safe("landscape loli"));
        assert!(!tags_are_safe(&["landscape".to_string(), "Young_girl".to_string()]));
    }
}
