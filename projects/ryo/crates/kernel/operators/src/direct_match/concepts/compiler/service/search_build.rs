//! Compile-time search automaton and SIMD finder constructors for `vm_search` wrappers.

use super::super::types::PackRegexCache;
use crate::direct_match::concepts::compiler_shape::types::CompilerStr;
use crate::direct_match::concepts::program_ir::schema::RegexPatternKey;
use crate::direct_match::concepts::vm_ir::schema::CompiledNeedle;
use crate::direct_match::concepts::vm_search::schema::{
    BoundedRegexPattern, BoundedRegexPatterns, ByteNeedles, CompiledAsciiCiMultiNeedle,
    CompiledByteFinder, CompiledByteRegex, CompiledByteRegexSet, CompiledMultiNeedle,
    MULTI_NEEDLE_SUB_WIDTH, SearchBuildError, SingleNeedleBytes, UnboundedRegexPattern,
};
use crate::direct_match::errors::DirectCompileError;
use aho_corasick::packed::{
    Config as PackedConfig, MatchKind as PackedMatchKind, Searcher as PackedSearcher,
};
use aho_corasick::{AhoCorasick, MatchKind};
use memchr::memmem::Finder;
use regex::bytes::{Regex as BytesRegex, RegexBuilder as BytesRegexBuilder, RegexSetBuilder};

impl PackRegexCache {
    /// Returns a cached raw `CompiledByteRegex`, compiling once per unique pattern in the pack.
    pub(super) fn compile_raw(
        &mut self,
        pat: CompilerStr<'_>,
    ) -> Result<CompiledByteRegex, DirectCompileError> {
        if let Some(existing) = self.raw.get(pat.0) {
            return Ok(existing.clone());
        }
        let Ok(regex) = build_byte_regex(UnboundedRegexPattern(pat.0)) else {
            return Err(DirectCompileError::InvalidRegex);
        };
        self.raw
            .extend([(RegexPatternKey(Box::from(pat.0)), regex.clone())]);
        Ok(regex)
    }
}

/// Compile a single byte regular expression with default size limits.
pub(super) fn build_byte_regex(
    input: UnboundedRegexPattern<'_>,
) -> Result<CompiledByteRegex, SearchBuildError> {
    match BytesRegex::new(input.0) {
        Ok(compiled) => Ok(CompiledByteRegex(compiled)),
        Err(_) => Err(SearchBuildError::Regex),
    }
}

/// Compile a single byte regular expression with an explicit compiled-automaton byte-size limit.
pub(super) fn build_bounded_byte_regex(
    input: BoundedRegexPattern<'_>,
) -> Result<CompiledByteRegex, SearchBuildError> {
    match BytesRegexBuilder::new(input.pattern)
        .size_limit(input.size_limit)
        .build()
    {
        Ok(compiled) => Ok(CompiledByteRegex(compiled)),
        Err(_) => Err(SearchBuildError::Regex),
    }
}

/// Compile a fused multi-pattern byte `RegexSet` with an explicit compiled-automaton byte-size limit.
pub(super) fn build_byte_regex_set(
    input: BoundedRegexPatterns<'_>,
) -> Result<CompiledByteRegexSet, SearchBuildError> {
    match RegexSetBuilder::new(input.patterns)
        .size_limit(input.size_limit)
        .build()
    {
        Ok(compiled) => Ok(CompiledByteRegexSet(compiled)),
        Err(_) => Err(SearchBuildError::Regex),
    }
}

/// Compile an ASCII case-insensitive standard Aho-Corasick multi-needle automaton.
pub(super) fn build_ascii_ci_multi_needle(
    input: ByteNeedles<'_>,
) -> Result<CompiledAsciiCiMultiNeedle, SearchBuildError> {
    match AhoCorasick::builder()
        .ascii_case_insensitive(true)
        .match_kind(MatchKind::Standard)
        .build(input.0)
    {
        Ok(ac) => Ok(CompiledAsciiCiMultiNeedle(ac)),
        Err(_) => Err(SearchBuildError::MultiNeedle),
    }
}

/// Compile an owned SIMD single-needle substring finder.
#[inline]
pub(super) fn build_byte_finder(needle: SingleNeedleBytes<'_>) -> CompiledByteFinder {
    CompiledByteFinder(Finder::new(needle.0).into_owned())
}

/// Compile a raw byte slice into a compact [`CompiledNeedle`] with a boxed SIMD finder for multi-byte needles.
pub(super) fn build_compiled_needle(needle: SingleNeedleBytes<'_>) -> CompiledNeedle {
    match needle.0 {
        [] => CompiledNeedle::Empty,
        [single] => CompiledNeedle::Byte(*single),
        slice => {
            let finder = build_byte_finder(needle);
            CompiledNeedle::Finder(Box::<[u8]>::from(slice), Box::new(finder))
        }
    }
}

/// Compile a 2-level SIMD Teddy multi-needle index with per-needle `memmem` finders.
pub(super) fn build_multi_needle(
    input: ByteNeedles<'_>,
) -> Result<CompiledMultiNeedle, SearchBuildError> {
    let patterns = input.0;
    let Some(teddy) = PackedConfig::new()
        .match_kind(PackedMatchKind::LeftmostFirst)
        .builder()
        .extend(patterns)
        .build()
    else {
        return Err(SearchBuildError::MultiNeedle);
    };
    let sub_teddies: Box<[PackedSearcher]> = if patterns.len() > MULTI_NEEDLE_SUB_WIDTH {
        let mut built = Vec::with_capacity(patterns.len().div_ceil(MULTI_NEEDLE_SUB_WIDTH));
        for group in patterns.chunks(MULTI_NEEDLE_SUB_WIDTH) {
            let Some(sub) = PackedConfig::new()
                .match_kind(PackedMatchKind::LeftmostFirst)
                .builder()
                .extend(group)
                .build()
            else {
                return Err(SearchBuildError::MultiNeedle);
            };
            built.push(sub);
        }
        built.into_boxed_slice()
    } else {
        Box::new([])
    };
    let finders: Box<[CompiledByteFinder]> = patterns
        .iter()
        .map(|pat| build_byte_finder(SingleNeedleBytes(pat)))
        .collect();
    Ok(CompiledMultiNeedle {
        teddy,
        sub_teddies,
        finders,
    })
}
