//! Entry service for the language author library and const helpers for `kinds!`.

use super::concepts::builders::service::BuildersService;
use super::concepts::decoded::service::DecodedService;
use super::concepts::element_reads::service::ElementReadsService;
use super::concepts::expansion_marks::service::ExpansionMarksService;
use super::concepts::files::service::FilesService;
use super::concepts::flow::service::FlowService;
use super::concepts::keys::service::KeysService;
use super::concepts::names::service::NamesService;
use super::concepts::notes::service::NotesService;
use super::concepts::project_context::service::ProjectContextService;
use super::concepts::shapes::service::ShapesService;
use super::concepts::symbol_table::service::SymbolTableService;
use super::concepts::symbol_table::types::SymbolText;
use super::concepts::targets::service::TargetsService;
use super::concepts::trees::service::TreesService;
use super::errors::FixedNamesError;
use super::types::{
    ByteSlice, Bytes, CheckedNames, EntryObservation, FixedWord, ManifestName, NameNote,
    ObservedEntries, Why,
};
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern as _, Lookup as _, TextBytes};
use ryo_table::{NameText, Offset};
use ryo_tree::KindBits;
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

impl<'a> ByteSlice<'a> {
    /// Borrow exactly the span `start..end`. Report unavailable bytes separately
    /// from invalid UTF-8. A valid empty range is a present, empty spelling.
    #[inline]
    #[must_use = "returns the spelling or the reason it is unavailable"]
    pub fn text_between(self, start: Offset, end: Offset) -> SymbolText<'a> {
        let source = <&[u8]>::from(self);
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

    /// Spell a row that must keep its position even when its source has no text.
    /// Use [`Self::text_between`] if an invalid span must differ from an empty name.
    #[inline]
    #[must_use = "returns the complete spelling or the empty row name"]
    pub fn row_text(self, start: Offset, end: Offset) -> NameText<'a> {
        match self.text_between(start, end) {
            SymbolText::Text(spelling) => spelling,
            SymbolText::NoBytes | SymbolText::NotUtf8 => NameText::default(),
        }
    }
}

impl Bytes {
    /// Borrows this buffer as a `ByteSlice`.
    #[inline]
    #[must_use = "discarding the byte slice drops the borrowed view"]
    pub fn as_slice(&self) -> ByteSlice<'_> {
        ByteSlice::from(self.0.as_slice())
    }

    /// Borrows the underlying byte vector mutably inside `ryo_language`.
    #[inline]
    pub(crate) const fn as_mut_vec(&mut self) -> &mut ByteBuffer {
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

impl ObservedEntries {
    /// Sorts `entries` stably by path (retaining duplicate paths and their relative order).
    #[must_use = "discarding the observed entries drops the sorted observation batch"]
    pub fn new(mut entries: Vec<EntryObservation>) -> Self {
        entries.sort_by(|left, right| left.path.cmp(&right.path));
        Self(Arc::from(entries))
    }

    /// Borrows the stably sorted observation slice.
    #[inline]
    #[must_use = "discarding the observation slice drops the borrowed entries"]
    pub fn as_slice(&self) -> &[EntryObservation] {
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

impl<'n> CheckedNames<'n> {
    /// Wraps a validated fixed-name slice inside the `author` module.
    #[inline]
    pub(super) const fn new(names: &'n [NameText<'n>]) -> Self {
        Self(names)
    }

    /// Borrows the validated fixed-name slice inside the crate.
    #[inline]
    pub(crate) const fn as_slice(self) -> &'n [NameText<'n>] {
        self.0
    }
}

/// Two little-endian bytes encoding a `KindBits` value in `const` macro expansions.
type KindRawBytes = [u8; 2];

/// Enum variant count accepted by `count_to_u16` in `const` macro expansions.
type KindVariantCount = usize;

/// Narrowed 16-bit vocabulary offset produced by `count_to_u16`.
type KindOffsetWord = u16;

/// Entry hub exposing the stateless unit services of the language author library.
#[derive(Clone, Copy, Debug, Default)]
pub struct AuthorService;

impl AuthorService {
    /// Returns the stateless `BuildersService`.
    #[inline]
    #[must_use = "discarding the service drops the Builders handle"]
    pub const fn builders() -> BuildersService {
        BuildersService
    }

    /// Returns the stateless `DecodedService`.
    #[inline]
    #[must_use = "discarding the service drops the Decoded handle"]
    pub const fn decoded() -> DecodedService {
        DecodedService
    }

    /// Returns the stateless `ElementReadsService`.
    #[inline]
    #[must_use = "discarding the service drops the ElementReads handle"]
    pub const fn element_reads() -> ElementReadsService {
        ElementReadsService
    }

    /// Returns the stateless `ExpansionMarksService`.
    #[inline]
    #[must_use = "discarding the service drops the ExpansionMarks handle"]
    pub const fn expansion_marks() -> ExpansionMarksService {
        ExpansionMarksService
    }

    /// Returns the stateless `FilesService`.
    #[inline]
    #[must_use = "discarding the service drops the Files handle"]
    pub const fn files() -> FilesService {
        FilesService
    }

    /// Returns the stateless `FlowService`.
    #[inline]
    #[must_use = "discarding the service drops the Flow handle"]
    pub const fn flow() -> FlowService {
        FlowService
    }

    /// Returns the stateless `KeysService`.
    #[inline]
    #[must_use = "discarding the service drops the Keys handle"]
    pub const fn keys() -> KeysService {
        KeysService
    }

    /// Returns the stateless `NamesService`.
    #[inline]
    #[must_use = "discarding the service drops the Names handle"]
    pub const fn names() -> NamesService {
        NamesService
    }

    /// Returns the stateless `NotesService`.
    #[inline]
    #[must_use = "discarding the service drops the Notes handle"]
    pub const fn notes() -> NotesService {
        NotesService
    }

    /// Returns the stateless `ProjectContextService`.
    #[inline]
    #[must_use = "discarding the service drops the ProjectContext handle"]
    pub const fn project_context() -> ProjectContextService {
        ProjectContextService
    }

    /// Returns the stateless `ShapesService`.
    #[inline]
    #[must_use = "discarding the service drops the Shapes handle"]
    pub const fn shapes() -> ShapesService {
        ShapesService
    }

    /// Returns the stateless `SymbolTableService`.
    #[inline]
    #[must_use = "discarding the service drops the SymbolTable handle"]
    pub const fn symbol_table() -> SymbolTableService {
        SymbolTableService
    }

    /// Returns the stateless `TargetsService`.
    #[inline]
    #[must_use = "discarding the service drops the Targets handle"]
    pub const fn targets() -> TargetsService {
        TargetsService
    }

    /// Returns the stateless `TreesService`.
    #[inline]
    #[must_use = "discarding the service drops the Trees handle"]
    pub const fn trees() -> TreesService {
        TreesService
    }
}

/// Decodes two little-endian bytes into a `KindBits` inside `const` `kinds!` expansions.
#[doc(hidden)]
#[inline]
#[must_use = "discarding the decoded kind bits drops the grammar code"]
pub const fn kind_bits_from_le_bytes(bytes: KindRawBytes) -> KindBits {
    ryo_tree::tree_read::service::kind_bits_from_le_bytes(bytes)
}

/// Converts a vocabulary enum variant count into `u16` inside `const` `kinds!` expansions.
///
/// # Panics
///
/// Panics if `count` exceeds `u16::MAX` (65535).
#[doc(hidden)]
#[inline]
#[must_use = "discarding the converted count drops the kind offset"]
pub const fn count_to_u16(count: KindVariantCount) -> KindOffsetWord {
    assert!(
        count <= 65_535_usize,
        "kind vocabulary variant count exceeds u16::MAX"
    );
    let [low, high, ..] = count.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// Verifies at compile time that a `kinds!` vocabulary does not exceed `ryo_tree::KIND_LIMIT`.
///
/// # Panics
///
/// Panics if `total` exceeds `ryo_tree::KIND_LIMIT`.
#[doc(hidden)]
#[inline]
pub const fn assert_within_kind_limit(total: KindOffsetWord) {
    let mut small = 0_u16;
    let mut wide = 0_usize;
    let limit = loop {
        let candidate = ryo_table::table::service::count_from_le_bytes(wide.to_le_bytes());
        if let ryo_tree::KIND_LIMIT = candidate {
            break small;
        }
        match small.checked_add(1_u16) {
            Some(next) => {
                small = next;
                wide += 1_usize;
            }
            None => break u16::MAX,
        }
    };
    assert!(
        total <= limit,
        "kinds! total vocabulary size exceeds KIND_LIMIT",
    );
}

// ignore: idiomatic.arch/validation-at-edges - canonical public kernel checked-value constructor for language fixed vocabularies
impl<'n> TryFrom<&'n [NameText<'n>]> for CheckedNames<'n> {
    type Error = FixedNamesError;

    fn try_from(names: &'n [NameText<'n>]) -> Result<Self, Self::Error> {
        let mut seen = hashbrown::HashMap::<&str, u32>::with_capacity(names.len());
        for (index, &name) in names.iter().enumerate() {
            let place = u32::try_from(index).unwrap_or(u32::MAX);
            let text: &str = name.into();
            if text.is_empty() {
                return Err(FixedNamesError::Empty {
                    place: FixedWord::from(place),
                });
            }
            if let Some(&first) = seen.get(text) {
                return Err(FixedNamesError::Twice {
                    first: FixedWord::from(first),
                    again: FixedWord::from(place),
                });
            }
            let _prev = seen.insert(text, place);
        }
        Ok(Self::new(names))
    }
}

/// Creates the immutable base shared by fact and named-relation dictionaries at link time.
pub(crate) struct FixedVocabulary<'i, I: Instruments> {
    /// Instrument selection of the linking worker.
    instruments: &'i I,
}

impl<'i, I: Instruments> FixedVocabulary<'i, I> {
    /// Borrows the instruments used by the linked language.
    pub(crate) fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }

    /// Assigns the empty spelling to slot zero, then interns the validated names in order.
    pub(crate) fn freeze(&self, names: CheckedNames<'_>) -> FrozenDictionary {
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::VocabularyFreeze));
        let mut words = Dictionary::new(&FrozenDictionary::default(), self.instruments.clone());
        let _empty = words.intern(TextBytes::from(EMPTY_STR.as_bytes()));
        for &name in names.as_slice() {
            let text: &str = name.into();
            let _id = words.intern(TextBytes::from(text.as_bytes()));
        }
        let base = words.freeze();
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Entries),
                value: CountAmount::from(u64::from(base.count())),
            }],
        );
        base
    }
}
