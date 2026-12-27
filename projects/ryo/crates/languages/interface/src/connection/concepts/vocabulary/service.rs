//! Grammar export and literal constructors for a language vocabulary.

use super::constants::{COLON_SEPARATOR, DOT_SEPARATOR, EMPTY_STR};
use super::interface::VocabularyServicePort;
use super::types::{
    FieldNames, KindRange, ParseConfigurationIdentity, SegmentSeparator, SkippedDirectory,
    WalkKinds, WalkVocabulary,
};
use crate::author::types::FixedNames;
use crate::{Count, GrammarClosure, KindBits};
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

impl WalkVocabulary {
    /// Create an empty static walk vocabulary.
    #[must_use = "discarding an empty WalkVocabulary loses the initialized struct"]
    pub const fn empty() -> Self {
        Self {
            grammar: Vec::new(),
            roots: Vec::new(),
            node_kinds: Count::ZERO,
            kinds: WalkKinds::empty(),
            fields: FieldNames::empty(),
            fixed: FixedNames::empty(),
        }
    }

    /// Build one `GrammarClosure` row from a root kind, direct child/descendant node lists, and a
    /// shared contiguous lexical kind range (`[lexical.start, lexical.end)`).
    #[must_use = "grammar closure rows are collected into WalkVocabulary::grammar"]
    pub fn build_closure_row<N>(
        root: KindBits,
        children: &[N],
        descendants: &[N],
        node_bits: impl Fn(N) -> KindBits,
        lexical: KindRange,
    ) -> GrammarClosure
    where
        N: Copy,
    {
        let start = u16::from(lexical.start);
        let end = u16::from(lexical.end);
        let lexical_len = usize::from(end.saturating_sub(start));
        let mut child_codes = Vec::with_capacity(children.len().saturating_add(lexical_len));
        child_codes.extend(
            children
                .iter()
                .copied()
                .map(|node| u16::from(node_bits(node))),
        );
        child_codes.extend(start..end);
        let mut descendant_codes =
            Vec::with_capacity(descendants.len().saturating_add(lexical_len));
        descendant_codes.extend(
            descendants
                .iter()
                .copied()
                .map(|node| u16::from(node_bits(node))),
        );
        descendant_codes.extend(start..end);
        GrammarClosure {
            root: u16::from(root),
            children: child_codes,
            descendants: descendant_codes,
        }
    }

    /// Build one `GrammarClosure` row for a leaf AST production whose only permitted children and
    /// descendants are the shared lexical kinds in `lexical`.
    #[must_use = "grammar closure rows are collected into WalkVocabulary::grammar"]
    pub fn build_leaf_closure_row(root: KindBits, lexical: KindRange) -> GrammarClosure {
        let start = u16::from(lexical.start);
        let end = u16::from(lexical.end);
        let lexical_len = usize::from(end.saturating_sub(start));
        let mut children = Vec::with_capacity(lexical_len);
        children.extend(start..end);
        let mut descendants = Vec::with_capacity(lexical_len);
        descendants.extend(start..end);
        GrammarClosure {
            root: u16::from(root),
            children,
            descendants,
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
