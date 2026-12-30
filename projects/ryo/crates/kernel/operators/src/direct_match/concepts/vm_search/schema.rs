//! Zero-cost `#[repr(transparent)]` kernel wrappers encapsulating third-party search engines.

use aho_corasick::packed::Searcher as PackedSearcher;
use aho_corasick::{AhoCorasick, MatchKind};
use memchr::memmem::Finder;
use regex::Regex as TextRegex;
use regex::bytes::{
    Captures, Regex as BytesRegex, RegexBuilder as BytesRegexBuilder, RegexSet, RegexSetBuilder,
};

/// Sub-chunk width for 2-level zero-collision Slim Teddy screening (8 SIMD buckets = 1 needle/bucket).
pub(crate) const MULTI_NEEDLE_SUB_WIDTH: usize = 8;

/// Kernel-owned compilation error hiding third-party search engine error types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SearchBuildError {
    /// Compiling a byte or UTF-8 regular expression or regex set failed.
    Regex,
    /// Compiling a multi-needle Aho-Corasick automaton failed.
    MultiNeedle,
}

/// Result of matching a single capture group against a byte slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MatchedByteGroup<'a> {
    /// Capture group did not participate in the match.
    Absent,
    /// Capture group matched the slice at `[start..end)`.
    Matched {
        /// Inclusive start byte offset within the searched haystack.
        start: usize,
        /// Exclusive end byte offset within the searched haystack.
        end: usize,
        /// Borrowed matched byte slice.
        bytes: &'a [u8],
    },
}

/// Zero-cost wrapper around one byte-regex capture match.
#[repr(transparent)]
#[derive(Debug)]
pub(crate) struct CompiledByteCaptures<'a>(pub(crate) Captures<'a>);

/// Validated input for compiling a single regular expression pattern without a custom size ceiling.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RegexPattern<'a>(pub(crate) &'a str);

/// Validated input for compiling a single byte regular expression with an explicit size ceiling.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BoundedRegexPattern<'a> {
    /// Regular expression source pattern.
    pub(crate) pattern: &'a str,
    /// Compiled automaton byte-size limit.
    pub(crate) size_limit: usize,
}

/// Validated input for compiling a multi-pattern byte regex set with an explicit size ceiling.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BoundedRegexPatterns<'a> {
    /// Regular expression source patterns.
    pub(crate) patterns: &'a [&'a str],
    /// Compiled automaton byte-size limit.
    pub(crate) size_limit: usize,
}

/// Validated input slice of byte needles for multi-needle automaton compilation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ByteNeedles<'a>(pub(crate) &'a [&'a [u8]]);

/// Borrowed single byte needle input for owned SIMD substring finder compilation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SingleNeedleBytes<'a>(pub(crate) &'a [u8]);

/// Zero-cost wrapper around a compiled byte-oriented regular expression.
#[repr(transparent)]
#[derive(Clone, Debug)]
pub(crate) struct CompiledByteRegex(pub(crate) BytesRegex);

impl TryFrom<RegexPattern<'_>> for CompiledByteRegex {
    type Error = SearchBuildError;

    fn try_from(input: RegexPattern<'_>) -> Result<Self, Self::Error> {
        match BytesRegex::new(input.0) {
            Ok(compiled) => Ok(Self(compiled)),
            Err(_) => Err(SearchBuildError::Regex),
        }
    }
}

impl TryFrom<BoundedRegexPattern<'_>> for CompiledByteRegex {
    type Error = SearchBuildError;

    fn try_from(input: BoundedRegexPattern<'_>) -> Result<Self, Self::Error> {
        match BytesRegexBuilder::new(input.pattern)
            .size_limit(input.size_limit)
            .build()
        {
            Ok(compiled) => Ok(Self(compiled)),
            Err(_) => Err(SearchBuildError::Regex),
        }
    }
}

/// Zero-cost wrapper around a fused multi-pattern byte `RegexSet`.
#[repr(transparent)]
#[derive(Clone, Debug)]
pub(crate) struct CompiledByteRegexSet(pub(crate) RegexSet);

impl TryFrom<BoundedRegexPatterns<'_>> for CompiledByteRegexSet {
    type Error = SearchBuildError;

    fn try_from(input: BoundedRegexPatterns<'_>) -> Result<Self, Self::Error> {
        match RegexSetBuilder::new(input.patterns)
            .size_limit(input.size_limit)
            .build()
        {
            Ok(compiled) => Ok(Self(compiled)),
            Err(_) => Err(SearchBuildError::Regex),
        }
    }
}

/// Match location returned by a single-step multi-needle search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MultiNeedleMatch {
    /// No pattern matched anywhere in the searched haystack.
    Absent,
    /// First match found; `resume_at` is the earliest byte offset where any match in the
    /// automaton can start.
    Found {
        /// Zero-based pattern ordinal inside the compiled automaton.
        pattern: usize,
        /// Earliest possible start offset for overlapping follow-up scanning.
        resume_at: usize,
    },
}

/// Compiled case-sensitive multi-needle SIMD index pairing a mandatory chunk-level `PackedSearcher`
/// (Teddy) with 8-needle zero-collision sub-chunk `PackedSearcher`s and per-needle `CompiledByteFinder`s.
#[derive(Clone, Debug)]
pub(crate) struct CompiledMultiNeedle {
    /// Mandatory chunk-level `aho_corasick::packed::Searcher` (`LeftmostFirst`).
    pub(crate) teddy: PackedSearcher,
    /// Optional 8-needle zero-collision sub-chunk `PackedSearcher`s (populated when `patterns.len() > 8`).
    pub(crate) sub_teddies: Box<[PackedSearcher]>,
    /// Per-pattern owned SIMD `memmem` finders for lazy single-needle verification.
    pub(crate) finders: Box<[CompiledByteFinder]>,
}

/// Zero-cost wrapper around an ASCII case-insensitive standard Aho-Corasick multi-needle automaton.
#[repr(transparent)]
#[derive(Clone, Debug)]
pub(crate) struct CompiledAsciiCiMultiNeedle(pub(crate) AhoCorasick);

impl TryFrom<ByteNeedles<'_>> for CompiledAsciiCiMultiNeedle {
    type Error = SearchBuildError;

    fn try_from(input: ByteNeedles<'_>) -> Result<Self, Self::Error> {
        match AhoCorasick::builder()
            .ascii_case_insensitive(true)
            .match_kind(MatchKind::Standard)
            .build(input.0)
        {
            Ok(ac) => Ok(Self(ac)),
            Err(_) => Err(SearchBuildError::MultiNeedle),
        }
    }
}

/// Zero-cost wrapper around an owned SIMD single-needle substring finder.
#[repr(transparent)]
#[derive(Clone, Debug)]
pub(crate) struct CompiledByteFinder(pub(crate) Finder<'static>);

impl From<SingleNeedleBytes<'_>> for CompiledByteFinder {
    #[inline]
    fn from(needle: SingleNeedleBytes<'_>) -> Self {
        Self(Finder::new(needle.0).into_owned())
    }
}

/// Result of capturing group 1 (or group 0 fallback) from a UTF-8 text regex.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MatchedTextGroup<'a> {
    /// Pattern did not match the input string.
    Absent,
    /// Captured substring slice.
    Text(&'a str),
}

/// Zero-cost wrapper around a compiled UTF-8 text regular expression.
#[repr(transparent)]
#[derive(Clone, Debug)]
pub(crate) struct CompiledTextRegex(pub(crate) TextRegex);

impl TryFrom<RegexPattern<'_>> for CompiledTextRegex {
    type Error = SearchBuildError;

    fn try_from(input: RegexPattern<'_>) -> Result<Self, Self::Error> {
        match TextRegex::new(input.0) {
            Ok(compiled) => Ok(Self(compiled)),
            Err(_) => Err(SearchBuildError::Regex),
        }
    }
}
