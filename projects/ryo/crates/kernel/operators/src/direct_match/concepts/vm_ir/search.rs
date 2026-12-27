//! Zero-cost `#[repr(transparent)]` kernel wrappers encapsulating third-party search engines.

use aho_corasick::packed::{
    Config as PackedConfig, MatchKind as PackedMatchKind, Searcher as PackedSearcher,
};
use aho_corasick::{AhoCorasick, MatchKind};
use memchr::memmem::Finder;
use regex::Regex as TextRegex;
use regex::bytes::{Captures, Regex as BytesRegex, RegexSet, RegexSetBuilder, SetMatches};
use ryo_language::Flag;
use ryo_table::table::types::Count;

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

/// Result of attempting to capture groups from a byte haystack.
#[derive(Debug)]
pub(crate) enum ByteCaptureMatch<'a> {
    /// Pattern did not match the haystack.
    Absent,
    /// Pattern matched with captured groups.
    Matched(CompiledByteCaptures<'a>),
}

/// Zero-cost wrapper around one byte-regex capture match.
#[repr(transparent)]
#[derive(Debug)]
pub(crate) struct CompiledByteCaptures<'a>(Captures<'a>);

impl<'a> CompiledByteCaptures<'a> {
    /// Look up one numbered capture group without exposing bare `Option`.
    #[inline]
    pub(crate) fn group(&self, index: usize) -> MatchedByteGroup<'a> {
        match self.0.get(index) {
            Some(found) => MatchedByteGroup::Matched {
                start: found.start(),
                end: found.end(),
                bytes: found.as_bytes(),
            },
            None => MatchedByteGroup::Absent,
        }
    }

    /// Report whether a numbered capture group participated in the match.
    #[inline]
    pub(crate) fn has_group(&self, index: usize) -> Flag {
        if self.0.get(index).is_some() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Lookup outcome for a named capture group inside a compiled byte regex.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NamedGroupLookup {
    /// Named group does not exist in the regex.
    Absent,
    /// Named group exists at the given zero-based group index.
    Index(Count),
}

/// Canonical target capture group index shared by byte and UTF-8 text regexes:
/// group `1` when the pattern declares capture groups (`captures_len > 1`),
/// or group `0` (whole match) when the pattern declares none.
#[inline]
const fn primary_capture_group(captures_len: usize) -> usize {
    if captures_len > 1 { 1 } else { 0 }
}

/// Zero-cost wrapper around a compiled byte-oriented regular expression.
#[repr(transparent)]
#[derive(Clone, Debug)]
pub(crate) struct CompiledByteRegex(BytesRegex);

impl CompiledByteRegex {
    /// Compile a byte regular expression pattern.
    pub(crate) fn new(pattern: &str) -> Result<Self, SearchBuildError> {
        match BytesRegex::new(pattern) {
            Ok(compiled) => Ok(Self(compiled)),
            Err(_) => Err(SearchBuildError::Regex),
        }
    }

    /// Report whether the regex matches anywhere in `haystack`.
    #[inline]
    pub(crate) fn is_match(&self, haystack: &[u8]) -> Flag {
        if self.0.is_match(haystack) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Return the original pattern source string.
    #[inline]
    pub(crate) fn as_str(&self) -> &str {
        self.0.as_str()
    }

    /// Return the first capture match in `haystack`, if any.
    #[inline]
    pub(crate) fn captures<'h>(&self, haystack: &'h [u8]) -> ByteCaptureMatch<'h> {
        match self.0.captures(haystack) {
            Some(found) => ByteCaptureMatch::Matched(CompiledByteCaptures(found)),
            None => ByteCaptureMatch::Absent,
        }
    }

    /// Iterate over all non-overlapping capture matches in `haystack`.
    #[inline]
    pub(crate) fn captures_iter<'r, 'h>(
        &'r self,
        haystack: &'h [u8],
    ) -> impl Iterator<Item = CompiledByteCaptures<'h>> + 'r
    where
        'h: 'r,
    {
        self.0.captures_iter(haystack).map(CompiledByteCaptures)
    }

    /// Return the canonical primary capture group index (`1` if grouped, `0` if ungrouped).
    #[inline]
    pub(crate) fn primary_group_index(&self) -> usize {
        primary_capture_group(self.0.captures_len())
    }

    /// Iterate over all non-overlapping matches selecting group 1 when capture groups exist
    /// or group 0 when ungrouped; a non-participating optional group 1 yields `MatchedByteGroup::Absent`.
    #[inline]
    pub(crate) fn primary_captures_iter<'r, 'h>(
        &'r self,
        haystack: &'h [u8],
    ) -> impl Iterator<Item = MatchedByteGroup<'h>> + 'r
    where
        'h: 'r,
    {
        let target = self.primary_group_index();
        self.0
            .captures_iter(haystack)
            .map(move |cap| CompiledByteCaptures(cap).group(target))
    }

    /// Iterate over all non-overlapping matched byte slices in `haystack`.
    #[inline]
    pub(crate) fn find_slices<'r, 'h>(
        &'r self,
        haystack: &'h [u8],
    ) -> impl Iterator<Item = &'h [u8]> + 'r
    where
        'h: 'r,
    {
        self.0.find_iter(haystack).map(|found| found.as_bytes())
    }

    /// Look up the zero-based capture group index for `wanted`.
    pub(crate) fn named_group(&self, wanted: &str) -> NamedGroupLookup {
        self.0
            .capture_names()
            .enumerate()
            .find_map(|(idx, name)| (name == Some(wanted)).then_some(Count(idx)))
            .map_or(NamedGroupLookup::Absent, NamedGroupLookup::Index)
    }
}

/// Zero-cost wrapper around a `RegexSet` match bitvector.
#[repr(transparent)]
#[derive(Clone, Debug)]
pub(crate) struct CompiledByteRegexSetMatches(SetMatches);

impl CompiledByteRegexSetMatches {
    /// Report whether at least one pattern in the set matched.
    #[inline]
    pub(crate) fn matched_any(&self) -> Flag {
        if self.0.matched_any() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Iterate over the matched pattern indices in ascending order.
    #[inline]
    pub(crate) fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.iter()
    }
}

/// Zero-cost wrapper around a fused multi-pattern byte `RegexSet`.
#[repr(transparent)]
#[derive(Clone, Debug)]
pub(crate) struct CompiledByteRegexSet(RegexSet);

impl CompiledByteRegexSet {
    /// Compile a multi-pattern byte regex set with an explicit compiled-size ceiling.
    pub(crate) fn build(patterns: &[&str], size_limit: usize) -> Result<Self, SearchBuildError> {
        match RegexSetBuilder::new(patterns)
            .size_limit(size_limit)
            .build()
        {
            Ok(compiled) => Ok(Self(compiled)),
            Err(_) => Err(SearchBuildError::Regex),
        }
    }

    /// Evaluate all patterns in the set against `haystack`.
    #[inline]
    pub(crate) fn matches(&self, haystack: &[u8]) -> CompiledByteRegexSetMatches {
        CompiledByteRegexSetMatches(self.0.matches(haystack))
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

/// Compiled case-sensitive multi-needle automaton pairing mandatory `aho_corasick::packed::Searcher`
/// (Teddy) lead construction with a `MatchKind::Standard` DFA for single-pass overlapping tail scans.
///
/// Zero repository-side fallback: construction fails loudly if `PackedSearcher` cannot be built;
/// `aho-corasick` itself handles sub-minimum-length haystacks internally.
#[derive(Clone, Debug)]
pub(crate) struct CompiledMultiNeedle {
    /// Standard Aho-Corasick DFA supporting single-pass overlapping scans.
    ac: AhoCorasick,
    /// Mandatory `aho_corasick::packed::Searcher` (`LeftmostFirst`, guarantees leftmost match start;
    /// uses SIMD Teddy above minimum haystack length and `aho-corasick`'s internal short-haystack path below it).
    teddy: PackedSearcher,
}

impl CompiledMultiNeedle {
    /// Build a case-sensitive standard multi-needle automaton paired with a mandatory `PackedSearcher` lead searcher.
    pub(crate) fn build_standard_case_sensitive(
        patterns: &[&[u8]],
    ) -> Result<Self, SearchBuildError> {
        let Ok(ac) = AhoCorasick::builder()
            .ascii_case_insensitive(false)
            .match_kind(MatchKind::Standard)
            .build(patterns)
        else {
            return Err(SearchBuildError::MultiNeedle);
        };
        let Some(teddy) = PackedConfig::new()
            .match_kind(PackedMatchKind::LeftmostFirst)
            .builder()
            .extend(patterns)
            .build()
        else {
            return Err(SearchBuildError::MultiNeedle);
        };
        Ok(Self { ac, teddy })
    }

    /// Find the leftmost match in `haystack` via `aho_corasick::packed::Searcher`, returning its
    /// pattern ordinal and exact leftmost start offset for overlapping follow-up scanning.
    #[inline]
    pub(crate) fn find_first(&self, haystack: &[u8]) -> MultiNeedleMatch {
        match self.teddy.find(haystack) {
            Some(found) => MultiNeedleMatch::Found {
                pattern: found.pattern().as_usize(),
                resume_at: found.start(),
            },
            None => MultiNeedleMatch::Absent,
        }
    }

    /// Iterate over zero-based pattern ordinals for every overlapping match in `haystack`
    /// in a single O(N) forward pass.
    #[inline]
    pub(crate) fn overlapping_patterns<'a>(
        &'a self,
        haystack: &'a [u8],
    ) -> impl Iterator<Item = usize> + 'a {
        self.ac
            .find_overlapping_iter(haystack)
            .map(|found| found.pattern().as_usize())
    }
}

/// Zero-cost wrapper around an ASCII case-insensitive standard Aho-Corasick multi-needle automaton.
#[repr(transparent)]
#[derive(Clone, Debug)]
pub(crate) struct CompiledAsciiCiMultiNeedle(AhoCorasick);

impl CompiledAsciiCiMultiNeedle {
    /// Build an ASCII case-insensitive standard multi-needle automaton supporting overlapping scans.
    pub(crate) fn build(patterns: &[&[u8]]) -> Result<Self, SearchBuildError> {
        match AhoCorasick::builder()
            .ascii_case_insensitive(true)
            .match_kind(MatchKind::Standard)
            .build(patterns)
        {
            Ok(ac) => Ok(Self(ac)),
            Err(_) => Err(SearchBuildError::MultiNeedle),
        }
    }

    /// Report whether any needle matches anywhere in `haystack`.
    #[inline]
    pub(crate) fn is_match(&self, haystack: &[u8]) -> Flag {
        if self.0.is_match(haystack) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Find the first match in `haystack`, returning its pattern ordinal and the earliest byte offset
    /// where any match in the automaton can start.
    #[inline]
    pub(crate) fn find_first(&self, haystack: &[u8], max_pat_len: usize) -> MultiNeedleMatch {
        match self.0.find(haystack) {
            Some(found) => MultiNeedleMatch::Found {
                pattern: found.pattern().as_usize(),
                resume_at: found.end().saturating_sub(max_pat_len),
            },
            None => MultiNeedleMatch::Absent,
        }
    }

    /// Iterate over zero-based pattern ordinals for every overlapping match in `haystack`
    /// in a single O(N) forward pass.
    #[inline]
    pub(crate) fn overlapping_patterns<'a>(
        &'a self,
        haystack: &'a [u8],
    ) -> impl Iterator<Item = usize> + 'a {
        self.0
            .find_overlapping_iter(haystack)
            .map(|found| found.pattern().as_usize())
    }
}

/// Zero-cost wrapper around an owned SIMD single-needle substring finder.
#[repr(transparent)]
#[derive(Clone, Debug)]
pub(crate) struct CompiledByteFinder(Finder<'static>);

impl CompiledByteFinder {
    /// Compile an owned single-needle substring finder for `needle`.
    #[inline]
    pub(crate) fn new(needle: &[u8]) -> Self {
        Self(Finder::new(needle).into_owned())
    }

    /// Report whether `needle` occurs anywhere in `haystack`.
    #[inline]
    pub(crate) fn is_match(&self, haystack: &[u8]) -> Flag {
        if self.0.find(haystack).is_some() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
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
pub(crate) struct CompiledTextRegex(TextRegex);

impl CompiledTextRegex {
    /// Compile a UTF-8 text regular expression pattern.
    pub(crate) fn new(pattern: &str) -> Result<Self, SearchBuildError> {
        match TextRegex::new(pattern) {
            Ok(compiled) => Ok(Self(compiled)),
            Err(_) => Err(SearchBuildError::Regex),
        }
    }

    /// Report whether the regex matches anywhere in `haystack`.
    #[inline]
    pub(crate) fn is_match(&self, haystack: &str) -> Flag {
        if self.0.is_match(haystack) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Capture group 1 when the pattern declares capture groups, or group 0 when it declares none.
    ///
    /// If the pattern declares capture groups (`captures_len() > 1`) and optional group 1 did not
    /// participate in the match, returns `MatchedTextGroup::Absent` rather than falling back to group 0.
    #[inline]
    pub(crate) fn capture_group_or_whole<'h>(&self, haystack: &'h str) -> MatchedTextGroup<'h> {
        let Some(caps) = self.0.captures(haystack) else {
            return MatchedTextGroup::Absent;
        };
        let target = primary_capture_group(self.0.captures_len());
        match caps.get(target) {
            Some(group) => MatchedTextGroup::Text(group.as_str()),
            None => MatchedTextGroup::Absent,
        }
    }
}
