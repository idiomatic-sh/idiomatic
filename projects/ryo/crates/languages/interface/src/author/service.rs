//! Freeze validated names into the worker's shared base dictionary.
use super::interface::{AuthorServicePort, FrozenVocabulary};
use super::types::{
    ByteSlice, Bytes, EntryObservation, InvalidSequences, InvalidWidth, ObservedEntries, SourceRun,
    SourceRuns, ValidatedSource, ValidationState,
};
use crate::author::concepts::symbol_table::types::SymbolText;
use crate::author::schema::CheckedNames;
use crate::author::types::{FixedWord, ManifestName, NameNote, Why};
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use ryo_table::table::types::{ByteSpan, NameText};
use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextCount};
/// Creates the immutable base shared by fact and named-relation dictionaries at link time.
pub(super) struct AuthorService<I: Instruments, D> {
    /// Opens the shared vocabulary layer.
    dictionaries: D,
    /// Instrument selection of the linking worker.
    instruments: I,
}

impl<I: Instruments, D: Dictionaries<Instruments = I>> AuthorService<I, D> {
    /// Borrows the instruments used by the linked language.
    pub(super) fn new(dictionaries: D, instruments: I) -> Self {
        Self {
            dictionaries,
            instruments,
        }
    }
}
impl<I, D> AuthorServicePort for AuthorService<I, D>
where
    I: Instruments,
    D: Dictionaries<Instruments = I>,
{
    type Dictionaries = D;
    type Instruments = I;
    /// Assigns the empty spelling to slot zero, then interns the validated names in order.
    fn freeze(&self, names: CheckedNames<'_>) -> FrozenVocabulary<D> {
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::VocabularyFreeze));
        let mut words = self.dictionaries.layer(&FrozenDictionary::empty());
        let empty = self
            .dictionaries
            .intern(&mut words, TextBytes::from(&[][..]));
        debug_assert_eq!(
            u32::from(empty),
            0_u32,
            "empty spelling must occupy vocabulary slot zero"
        );
        for (index, &name) in names.as_ref().iter().enumerate() {
            let text: &str = name.into();
            let id = self
                .dictionaries
                .intern(&mut words, TextBytes::from(text.as_bytes()));
            debug_assert_eq!(
                usize::try_from(u32::from(id)).ok(),
                index.checked_add(1_usize),
                "validated fixed names must occupy consecutive slots"
            );
        }
        let base = self.dictionaries.freeze(words);
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Entries),
                value: CountAmount::from(u64::from(TextCount::from(&base))),
            }],
        );
        (base, self.dictionaries.clone())
    }
}

/// Four little-endian bytes encoding a 32-bit word (`NameNote`, `FixedWord`).
type LeWordBytes = [u8; 4];

/// Static byte array passed to `const fn literal` constructors.
type StaticBytes<const N: usize> = &'static [u8; N];

/// Empty static string constructed without a string literal for `const fn` fallbacks.
const EMPTY_STR: &str = match core::str::from_utf8(&[]) {
    Ok(text) => text,
    Err(_) => panic!("empty slice is valid UTF-8"),
};

impl NameNote {
    /// Zero note word.
    pub const ZERO: Self = Self(0);

    /// Constructs a `NameNote` from its four little-endian bytes.
    #[inline]
    #[must_use = "discarding the decoded name note drops the word"]
    pub const fn from_le_bytes(bytes: LeWordBytes) -> Self {
        Self(u32::from_le_bytes(bytes))
    }
}
impl ManifestName {
    /// Constructs a `ManifestName` from a static UTF-8 byte literal.
    ///
    /// # Panics
    ///
    /// Panics if `bytes` is not valid UTF-8.
    #[inline]
    #[must_use = "discarding the manifest name literal drops the identifier"]
    pub const fn literal<const N: usize>(bytes: StaticBytes<N>) -> Self {
        let decoded = core::str::from_utf8(bytes);
        assert!(
            decoded.is_ok(),
            "ManifestName::literal requires valid UTF-8 bytes",
        );
        match decoded {
            Ok(text) => Self(text),
            Err(_) => Self(EMPTY_STR),
        }
    }
}
impl Why {
    /// Constructs a `Why` from a static UTF-8 byte literal.
    ///
    /// # Panics
    ///
    /// Panics if `bytes` is not valid UTF-8.
    #[inline]
    #[must_use = "discarding the reason literal drops the explanation"]
    pub const fn literal<const N: usize>(bytes: StaticBytes<N>) -> Self {
        let decoded = core::str::from_utf8(bytes);
        assert!(decoded.is_ok(), "Why::literal requires valid UTF-8 bytes");
        match decoded {
            Ok(text) => Self(text),
            Err(_) => Self(EMPTY_STR),
        }
    }
}
impl FixedWord {
    /// Constructs a `FixedWord` from its four little-endian bytes.
    #[inline]
    #[must_use = "discarding the fixed word drops the handle"]
    pub const fn from_le_bytes(bytes: LeWordBytes) -> Self {
        Self(u32::from_le_bytes(bytes))
    }
}

impl<'a> From<&'a Bytes> for ByteSlice<'a> {
    fn from(bytes: &'a Bytes) -> Self {
        ByteSlice::from(bytes.0.as_slice())
    }
}
impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        self.0.as_slice()
    }
}
impl From<Vec<EntryObservation>> for ObservedEntries {
    /// Sorts `entries` stably by path (retaining duplicate paths and their relative order).
    fn from(entries: Vec<EntryObservation>) -> Self {
        if entries.len() < 2_usize {
            return Self(Arc::from(entries));
        }
        let mut indexed: Vec<(usize, EntryObservation)> = entries.into_iter().enumerate().collect();
        indexed.sort_unstable_by(|(left_idx, left), (right_idx, right)| {
            left.path
                .cmp(&right.path)
                .then_with(|| left_idx.cmp(right_idx))
        });
        Self(indexed.into_iter().map(|(_, entry)| entry).collect())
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
            // Each chunk before this one ended with exactly one diagnostic.
            // Materialize single-byte widths only before a wider sequence.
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
