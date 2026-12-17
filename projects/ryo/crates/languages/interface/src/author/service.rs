//! Freeze validated provider spellings into the shared registration dictionary.
use super::concepts::symbol_table::types::SymbolText;
use super::schema::CheckedNames;
use super::types::{
    ByteSlice, Bytes, EntryObservation, FixedWord, ManifestName, NameNote, ObservedEntries, Why,
};
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use crate::walk::interface::AuthorServicePort;
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextCount};
use ryo_table::table::types::{NameText, Offset};

use std::sync::Arc;

/// Owned byte buffer backing `Bytes` mutations inside `ryo_language`.
type ByteBuffer = Vec<u8>;

/// Four little-endian bytes encoding a 32-bit word (`NameNote`, `FixedWord`).
type LeWordBytes = [u8; 4];

/// Static byte array passed to `const fn literal` constructors.
type StaticBytes<const N: usize> = &'static [u8; N];

/// Empty static string constructed without a string literal for `const fn` fallbacks.
const EMPTY_STR: &str = match core::str::from_utf8(&[]) {
    Ok(text) => text,
    Err(_) => panic!("empty slice is valid UTF-8"),
};

impl<'a> From<(ByteSlice<'a>, Offset, Offset)> for SymbolText<'a> {
    fn from((source, start, end): (ByteSlice<'a>, Offset, Offset)) -> Self {
        let source = <&[u8]>::from(source);
        let (Ok(from), Ok(to)) = (
            usize::try_from(u32::from(start)),
            usize::try_from(u32::from(end)),
        ) else {
            return SymbolText::NoBytes;
        };
        match source.get(from..to).map(std::str::from_utf8) {
            Some(Ok(spelling)) => SymbolText::Text(NameText::from(spelling)),
            Some(Err(_)) => SymbolText::NotUtf8,
            None => SymbolText::NoBytes,
        }
    }
}
impl<'a> From<SymbolText<'a>> for NameText<'a> {
    fn from(source: SymbolText<'a>) -> Self {
        match source {
            SymbolText::Text(spelling) => spelling,
            SymbolText::NoBytes | SymbolText::NotUtf8 => NameText::default(),
        }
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
impl AsMut<ByteBuffer> for Bytes {
    fn as_mut(&mut self) -> &mut ByteBuffer {
        &mut self.0
    }
}
impl NameNote {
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

impl From<Vec<EntryObservation>> for ObservedEntries {
    /// Sorts `entries` stably by path (retaining duplicate paths and their relative order).
    fn from(mut entries: Vec<EntryObservation>) -> Self {
        entries.sort_by(|left, right| left.path.cmp(&right.path));
        Self(Arc::from(entries))
    }
}
impl AsRef<[EntryObservation]> for ObservedEntries {
    fn as_ref(&self) -> &[EntryObservation] {
        &self.0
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

impl<'n> AsRef<[NameText<'n>]> for CheckedNames<'n> {
    fn as_ref(&self) -> &[NameText<'n>] {
        self.0
    }
}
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
impl<I: Instruments, D: Dictionaries<Instruments = I>> AuthorServicePort for AuthorService<I, D> {
    /// Assigns the empty spelling to slot zero, then interns the validated names in order.
    fn freeze(&self, names: CheckedNames<'_>) -> FrozenDictionary {
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::VocabularyFreeze));
        let mut words = self.dictionaries.layer(&FrozenDictionary::default());
        let _empty = self
            .dictionaries
            .intern(&mut words, TextBytes::from(EMPTY_STR.as_bytes()));
        for &name in names.as_ref() {
            let text: &str = name.into();
            let _id = self
                .dictionaries
                .intern(&mut words, TextBytes::from(text.as_bytes()));
        }
        let base = self.dictionaries.freeze(words);
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Entries),
                value: CountAmount::from(u64::from(TextCount::from(&base))),
            }],
        );
        base
    }
}
