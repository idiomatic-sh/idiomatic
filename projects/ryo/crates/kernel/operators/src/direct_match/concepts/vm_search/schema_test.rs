//! Unit tests validating `TryFrom` and `From` constructors in `vm_search::schema`.

use super::schema::{
    BoundedRegexPattern, BoundedRegexPatterns, ByteNeedles, CompiledAsciiCiMultiNeedle,
    CompiledByteFinder, CompiledByteRegex, CompiledByteRegexSet, CompiledTextRegex, RegexPattern,
    SearchBuildError, SingleNeedleBytes,
};

#[test]
fn compiled_byte_and_text_regex_validate_patterns() {
    let byte_re = CompiledByteRegex::try_from(RegexPattern("^foo_[0-9]+$")).expect("valid");
    assert!(byte_re.0.is_match(b"foo_42"));
    assert_eq!(
        CompiledByteRegex::try_from(RegexPattern("[unclosed")).unwrap_err(),
        SearchBuildError::Regex
    );

    let bounded = CompiledByteRegex::try_from(BoundedRegexPattern {
        pattern: "abc",
        size_limit: 1024 * 1024,
    })
    .expect("valid bounded");
    assert!(bounded.0.is_match(b"xxabcyy"));
    assert_eq!(
        CompiledByteRegex::try_from(BoundedRegexPattern {
            pattern: "[bad",
            size_limit: 1024,
        })
        .unwrap_err(),
        SearchBuildError::Regex
    );

    let text_re = CompiledTextRegex::try_from(RegexPattern("hello")).expect("valid text");
    assert!(text_re.0.is_match("say hello"));
    assert_eq!(
        CompiledTextRegex::try_from(RegexPattern("(")).unwrap_err(),
        SearchBuildError::Regex
    );
}

#[test]
fn compiled_regex_set_and_multi_needle_validate_inputs() {
    let set = CompiledByteRegexSet::try_from(BoundedRegexPatterns {
        patterns: &["alpha", "beta"],
        size_limit: 1024 * 1024,
    })
    .expect("valid set");
    assert!(set.0.is_match(b"beta"));
    assert_eq!(
        CompiledByteRegexSet::try_from(BoundedRegexPatterns {
            patterns: &["("],
            size_limit: 1024,
        })
        .unwrap_err(),
        SearchBuildError::Regex
    );

    let ci = CompiledAsciiCiMultiNeedle::try_from(ByteNeedles(&[b"alpha"])).expect("ci");
    assert!(ci.0.is_match(b"ALPHA"));

    let finder = CompiledByteFinder::from(SingleNeedleBytes(b"needle"));
    assert!(finder.0.find(b"find needle here").is_some());
}
