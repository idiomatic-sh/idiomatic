//! Grammar export and literal constructors for a language vocabulary.

use super::constants::{COLON_SEPARATOR, DOT_SEPARATOR, EMPTY_STR};
use super::interface::VocabularyServicePort;
use super::types::{
    ParseConfigurationIdentity, SegmentSeparator, SkippedDirectory, WalkVocabulary,
};
use instrumentation::{Instruments, PointName};
use ryo_relations::description::types::{
    FieldWord, FixedName, KindVocabulary, KindWord, LanguageName,
};

/// Static byte array passed to `const fn literal` constructors.
type StaticBytes<const N: usize> = &'static [u8; N];

impl SegmentSeparator {
    /// Dot separator (`'.'`) for dot-delimited qualified spellings.
    pub const DOT: Self = Self(DOT_SEPARATOR);

    /// Colon separator (`':'`) for colon-delimited qualified spellings.
    pub const COLON: Self = Self(COLON_SEPARATOR);
}

impl SkippedDirectory {
    /// Constructs a `SkippedDirectory` from a static UTF-8 byte literal.
    ///
    /// # Panics
    ///
    /// Panics if `bytes` is not valid UTF-8.
    #[inline]
    #[must_use = "discarding the directory literal drops the skip entry"]
    pub const fn literal<const N: usize>(bytes: StaticBytes<N>) -> Self {
        let decoded = core::str::from_utf8(bytes);
        assert!(
            decoded.is_ok(),
            "SkippedDirectory::literal requires valid UTF-8 bytes",
        );
        match decoded {
            Ok(text) => Self(text),
            Err(_) => Self(EMPTY_STR),
        }
    }
}

impl ParseConfigurationIdentity<'static> {
    /// Constructs a static `ParseConfigurationIdentity` from UTF-8 bytes.
    ///
    /// # Panics
    ///
    /// Panics if `bytes` is not valid UTF-8.
    #[inline]
    #[must_use = "discarding the configuration identity drops the cache key"]
    pub const fn literal<const N: usize>(bytes: StaticBytes<N>) -> Self {
        let decoded = core::str::from_utf8(bytes);
        assert!(
            decoded.is_ok(),
            "ParseConfigurationIdentity::literal requires valid UTF-8 bytes",
        );
        match decoded {
            Ok(text) => Self(text),
            Err(_) => Self(EMPTY_STR),
        }
    }
}

/// Copy one walk's indexed spellings into its language description.
pub(super) struct VocabularyService<I> {
    /// Recorder selected by the caller.
    instruments: I,
}

impl<I: Instruments> VocabularyService<I> {
    /// Retain the recorder for all calls.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> VocabularyServicePort for VocabularyService<I> {
    /// Keep the absence slot, repeated spellings and language identity intact.
    fn project(&self, language: &LanguageName, names: WalkVocabulary) -> KindVocabulary {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(VocabularyExport.project)
            )),
            || KindVocabulary {
                grammar: names.grammar,
                roots: names
                    .roots
                    .iter()
                    .map(|root| KindWord::from(<&str>::from(*root).to_owned()))
                    .collect(),
                language: language.clone(),
                kinds: names
                    .kinds
                    .0
                    .into_iter()
                    .map(|name| KindWord::from(<&str>::from(name).to_owned()))
                    .collect(),
                fields: names
                    .fields
                    .0
                    .into_iter()
                    .map(|name| FieldWord::from(<&str>::from(name).to_owned()))
                    .collect(),
                fixed: names
                    .fixed
                    .0
                    .into_iter()
                    .map(|name| FixedName::from(<&str>::from(name).to_owned()))
                    .collect(),
            },
        )
    }
}
