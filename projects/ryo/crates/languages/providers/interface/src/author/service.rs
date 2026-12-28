//! Conversions and UTF-8 validation helpers for shared author value types.

use super::types::{
    ByteSlice, FixedWord, InvalidSequences, InvalidWidth, SourceRun, SourceRuns, ValidatedSource,
    ValidationState,
};
use crate::author::concepts::symbol_table::types::SymbolText;
use ryo_table::table::types::{ByteSpan, NameText};
use std::borrow::Cow;
use std::ops::Range;

/// Four little-endian bytes encoding a 32-bit word (`FixedWord`).
type LeWordBytes = [u8; 4];

/// Empty static string constructed without a string literal for `const fn` fallbacks.
const EMPTY_STR: &str = match core::str::from_utf8(&[]) {
    Ok(text) => text,
    Err(_) => panic!("empty slice is valid UTF-8"),
};

impl FixedWord {
    /// Constructs a `FixedWord` from its four little-endian bytes.
    #[inline]
    #[must_use = "discarding the fixed word drops the handle"]
    pub const fn from_le_bytes(bytes: LeWordBytes) -> Self {
        Self(u32::from_le_bytes(bytes))
    }
}

impl<'a> From<ByteSlice<'a>> for ValidatedSource<'a> {
    fn from(input: ByteSlice<'a>) -> Self {
        if let ValidationState::Validated(source) = input.1 {
            return Self {
                bytes: source.bytes,
                prefix: source.prefix,
                recovery: SourceRuns::Borrowed(source.recovery.as_ref()),
                widths: Cow::Borrowed(&source.widths),
            };
        }
        let bytes = input.0;
        let mut prefix = EMPTY_STR;
        let mut start = 0_usize;
        let mut recovery = Vec::new();
        let mut widths = Vec::new();
        for (index, chunk) in bytes.utf8_chunks().enumerate() {
            let text = chunk.valid();
            match index {
                0 => prefix = text,
                _ if !text.is_empty() => {
                    if recovery.is_empty() {
                        recovery.reserve(4_usize);
                    }
                    recovery.push(SourceRun { start, text });
                }
                _ => {}
            }
            let width = chunk.invalid().len();
            if width > 1 {
                if widths.is_empty() {
                    widths.reserve(index.saturating_add(1_usize));
                }
                widths.resize(index, InvalidWidth(1));
                widths.push(InvalidWidth(if width == 2 { 2 } else { 3 }));
            }
            start += text.len() + width;
        }
        Self {
            bytes,
            prefix,
            recovery: SourceRuns::Owned(recovery),
            widths: Cow::Owned(widths),
        }
    }
}

impl<'a> From<&'a ValidatedSource<'a>> for ByteSlice<'a> {
    fn from(source: &'a ValidatedSource<'a>) -> Self {
        Self(source.bytes, ValidationState::Validated(source))
    }
}

impl PartialEq for ByteSlice<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<'a> AsRef<[SourceRun<'a>]> for ValidatedSource<'a> {
    fn as_ref(&self) -> &[SourceRun<'a>] {
        self.recovery.as_ref()
    }
}

impl<'a> AsRef<[SourceRun<'a>]> for SourceRuns<'a> {
    fn as_ref(&self) -> &[SourceRun<'a>] {
        match self {
            Self::Owned(runs) => runs,
            Self::Borrowed(runs) => runs,
        }
    }
}

impl<'a> From<&'a ValidatedSource<'_>> for InvalidSequences<'a> {
    fn from(source: &'a ValidatedSource<'_>) -> Self {
        Self {
            at: source.prefix.len(),
            end: source.bytes.len(),
            runs: source.as_ref(),
            widths: source.widths.iter(),
        }
    }
}

impl Iterator for InvalidSequences<'_> {
    type Item = Range<usize>;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some((run, rest)) = self.runs.split_first()
            && self.at == run.start
        {
            self.at += run.text.len();
            self.runs = rest;
        }
        if self.at == self.end {
            return None;
        }
        let start = self.at;
        self.at += self.widths.next().map_or(1, |width| usize::from(width.0));
        Some(start..self.at)
    }
}

impl<'a> From<&'a [u8]> for ByteSlice<'a> {
    #[inline]
    fn from(bytes: &'a [u8]) -> Self {
        Self(bytes, ValidationState::Raw)
    }
}

impl<'a> From<&ValidatedSource<'a>> for &'a str {
    fn from(source: &ValidatedSource<'a>) -> Self {
        source.prefix
    }
}

impl<'a> From<(&ValidatedSource<'a>, ByteSpan)> for SymbolText<'a> {
    fn from((source, span): (&ValidatedSource<'a>, ByteSpan)) -> Self {
        let (Ok(start), Ok(end)) = (
            usize::try_from(u32::from(span.start)),
            usize::try_from(u32::from(span.end)),
        ) else {
            return SymbolText::NoBytes;
        };
        if start > end || end > source.bytes.len() {
            return SymbolText::NoBytes;
        }
        let slice = if start == end {
            Some(EMPTY_STR)
        } else if start <= source.prefix.len() {
            source.prefix.get(start..end)
        } else {
            let runs = source.recovery.as_ref();
            let index = runs.partition_point(|run| run.start <= start);
            index
                .checked_sub(1)
                .and_then(|at| runs.get(at))
                .and_then(|run| run.text.get(start - run.start..end - run.start))
        };
        slice.map_or(SymbolText::NotUtf8, |text| {
            SymbolText::Text(NameText::from(text))
        })
    }
}
