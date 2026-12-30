//! Conversions and UTF-8 validation helpers for shared author value types.

use super::types::{
    ByteSlice, FixedWord, InvalidSequences, SourceRun, SourceRuns, ValidatedSource, ValidatedSpan,
    ValidationState,
};
use crate::author::concepts::symbol_table::types::SymbolText;
use ryo_relations::table::types::NameText;
use std::ops::Range;

/// Four little-endian bytes encoding a 32-bit word (`FixedWord`).
type LeWordBytes = [u8; 4];

/// Empty static string constructed without a string literal for `const fn` helpers.
const EMPTY_STR: &str = match core::str::from_utf8(&[]) {
    Ok(text) => text,
    Err(_) => panic!("empty slice is valid UTF-8"),
};

impl From<LeWordBytes> for FixedWord {
    #[inline]
    fn from(bytes: LeWordBytes) -> Self {
        Self(u32::from_le_bytes(bytes))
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

impl<'a> From<ValidatedSpan<'_, 'a>> for SymbolText<'a> {
    fn from(input: ValidatedSpan<'_, 'a>) -> Self {
        let ValidatedSpan { source, span } = input;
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
