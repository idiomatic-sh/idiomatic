//! Stable term numbers and names.

use crate::terms::collections::vocabularies;
use crate::terms::interface::{Term, Terms};
use crate::terms::types::{
    AbsenceCause, DeclarationKind, DeclaredTerm, DependencyKind, DependencyOrigin, MappingKind,
    ParameterKind, ReasonName, Symbol, SymbolMeaning, UnknownReason, ValueKind, WordBlock,
    Wordness,
};

use super::constants::{
    BLOCK_SIZE, DECLARATION_OWNER, DEPENDENCY_OWNER, MAPPING_OWNER, NO_MANIFESTS,
    NO_SUCH_CONSTRUCT, NOT_A_DOCUMENT, NOT_A_KEYED_DOCUMENT, NOT_CODE, NOT_YET_READ, ORIGIN_OWNER,
    PARAMETER_OWNER, TERM_BASE, UNKNOWN_OWNER, VALUE_OWNER,
};
use super::types::{ReasonBytes, ReasonTextBytes, SymbolBytes};
use ryo_table::NameText;
/// Resolves each closed term to its declared text and number.
#[derive(Clone, Copy, Debug, Default)]
pub struct TermsService;
/// First reserved symbol assigned to this vocabulary block.
const fn start_of(block: WordBlock) -> Symbol {
    super::types::wrap_symbol(
        TERM_BASE
            + BLOCK_SIZE
                * match block {
                    WordBlock::Declaration => 0,
                    WordBlock::Parameter => 1,
                    WordBlock::Value => 2,
                    WordBlock::Mapping => 3,
                    WordBlock::Dependency => 4,
                    WordBlock::Unknown => 5,
                    WordBlock::Origin => 6,
                },
    )
}
/// Encode the closed word using its block and ordinal.
pub(crate) fn term_symbol<T>(term: T) -> Symbol
where
    T: Term,
{
    (u32::from(start_of(T::BLOCK)) + u32::from(term.number())).into()
}
impl Terms for TermsService {
    fn term_symbol<T>(&self, term: T) -> Symbol
    where
        T: Term,
    {
        term_symbol(term)
    }
    fn unknown_symbol(&self, reason: UnknownReason) -> Symbol {
        (u32::from(start_of(WordBlock::Unknown)) + u32::from(u8::from(reason))).into()
    }
    #[inline]
    fn symbol_meaning(&self, symbol: Symbol) -> SymbolMeaning {
        let Some(within) = u32::from(symbol).checked_sub(TERM_BASE) else {
            return SymbolMeaning::Name;
        };
        let Ok(number) = u8::try_from(within % BLOCK_SIZE) else {
            return SymbolMeaning::Unassigned;
        };
        let ordinal = u32::from(number).into();
        let text = match within / BLOCK_SIZE {
            0 => vocabularies::declaration_kind::item::spelling_at(ordinal),
            1 => vocabularies::parameter_kind::item::spelling_at(ordinal),
            2 => vocabularies::value_kind::item::spelling_at(ordinal),
            3 => vocabularies::mapping_kind::item::spelling_at(ordinal),
            4 => vocabularies::dependency_kind::item::spelling_at(ordinal),
            5 => return SymbolMeaning::Unknown(number.into()),
            6 => vocabularies::dependency_origin::item::spelling_at(ordinal),
            _ => None,
        };
        text.map_or(SymbolMeaning::Unassigned, SymbolMeaning::Word)
    }
    #[inline]
    fn is_term(&self, symbol: Symbol) -> Wordness {
        if u32::from(symbol) >= TERM_BASE {
            Wordness::Term
        } else {
            Wordness::Name
        }
    }
    fn declared_terms(&self) -> impl Iterator<Item = DeclaredTerm> {
        use strum::IntoEnumIterator as _;
        fn declared<T>(term: T) -> DeclaredTerm
        where
            T: Term,
        {
            DeclaredTerm {
                symbol: term_symbol(term),
                text: term.text(),
            }
        }
        DeclarationKind::iter()
            .map(declared)
            .chain(ParameterKind::iter().map(declared))
            .chain(ValueKind::iter().map(declared))
            .chain(MappingKind::iter().map(declared))
            .chain(DependencyKind::iter().map(declared))
            .chain(DependencyOrigin::iter().map(declared))
    }
    fn words_of(&self, block: WordBlock) -> Vec<NameText<'static>> {
        match block {
            WordBlock::Declaration => vocabularies::declaration_kind::item::ordered_words(),
            WordBlock::Parameter => vocabularies::parameter_kind::item::ordered_words(),
            WordBlock::Value => vocabularies::value_kind::item::ordered_words(),
            WordBlock::Mapping => vocabularies::mapping_kind::item::ordered_words(),
            WordBlock::Dependency => vocabularies::dependency_kind::item::ordered_words(),
            WordBlock::Origin => vocabularies::dependency_origin::item::ordered_words(),
            WordBlock::Unknown => Vec::new(),
        }
    }
    fn owner_of(&self, block: WordBlock) -> NameText<'static> {
        match block {
            WordBlock::Declaration => DECLARATION_OWNER,
            WordBlock::Parameter => PARAMETER_OWNER,
            WordBlock::Value => VALUE_OWNER,
            WordBlock::Mapping => MAPPING_OWNER,
            WordBlock::Dependency => DEPENDENCY_OWNER,
            WordBlock::Unknown => UNKNOWN_OWNER,
            WordBlock::Origin => ORIGIN_OWNER,
        }
    }
    fn reason_name(&self, cause: AbsenceCause) -> NameText<'static> {
        match cause {
            AbsenceCause::NoSuchConstruct => NO_SUCH_CONSTRUCT,
            AbsenceCause::NotCode => NOT_CODE,
            AbsenceCause::NotAKeyedDocument => NOT_A_KEYED_DOCUMENT,
            AbsenceCause::NotADocument => NOT_A_DOCUMENT,
            AbsenceCause::NotYetRead => NOT_YET_READ,
            AbsenceCause::NoManifests => NO_MANIFESTS,
        }
    }
}
/// Decodes the symbol from its little-endian representation.
#[must_use = "use the decoded symbol"]
pub const fn symbol_from_le_bytes(bytes: SymbolBytes) -> Symbol {
    super::types::wrap_symbol(u32::from_le_bytes(bytes))
}
/// Decodes the unknown reason from its little-endian representation.
#[must_use = "use the decoded unknown reason"]
pub const fn unknown_reason_from_le_bytes(bytes: ReasonBytes) -> UnknownReason {
    super::types::wrap_unknown_reason(u8::from_le_bytes(bytes))
}
/// Constructs a reason name from UTF-8 bytes.
///
/// # Panics
///
/// Invalid UTF-8 cannot name a catalog entry.
#[must_use = "use the decoded catalog spelling"]
pub const fn reason_name_literal<const N: usize>(bytes: &'static ReasonTextBytes<N>) -> ReasonName {
    super::types::wrap_reason_name(crate::catalog::service::checked_spelling(bytes))
}

impl From<super::types::VocabularyPoint> for instrumentation::PointName {
    fn from(value: super::types::VocabularyPoint) -> Self {
        Self::from(<&'static str>::from(value))
    }
}

/// Read closed vocabularies during typing using the query worker's measurement adapter.
#[derive(Debug, Clone, Copy)]
pub struct VocabularyReader<I> {
    /// The worker's kit, shared only with this owner’s vocabulary implementations.
    instruments: I,
}

impl<I: instrumentation::Instruments> VocabularyReader<I> {
    /// Bind the query worker's instruments.
    pub const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Collect the selected vocabulary while preserving the declaring item's source location.
    #[track_caller]
    pub(in crate::terms) fn project(
        &self,
        point: super::types::VocabularyPoint,
        collect: impl FnOnce() -> Vec<NameText<'static>>,
    ) -> Vec<NameText<'static>> {
        self.instruments.measure(point.into(), collect)
    }
}

impl<I: instrumentation::Instruments> Terms for VocabularyReader<I> {
    fn term_symbol<T>(&self, term: T) -> Symbol
    where
        T: Term,
    {
        term_symbol(term)
    }
    fn unknown_symbol(&self, reason: UnknownReason) -> Symbol {
        TermsService.unknown_symbol(reason)
    }
    fn symbol_meaning(&self, symbol: Symbol) -> SymbolMeaning {
        TermsService.symbol_meaning(symbol)
    }
    fn is_term(&self, symbol: Symbol) -> Wordness {
        TermsService.is_term(symbol)
    }
    fn declared_terms(&self) -> impl Iterator<Item = DeclaredTerm> {
        TermsService.declared_terms()
    }
    fn owner_of(&self, block: WordBlock) -> NameText<'static> {
        TermsService.owner_of(block)
    }
    fn reason_name(&self, cause: AbsenceCause) -> NameText<'static> {
        TermsService.reason_name(cause)
    }
    fn words_of(&self, block: WordBlock) -> Vec<NameText<'static>> {
        use vocabularies::interface::CollectWords;
        if block == WordBlock::Unknown {
            return Vec::new();
        }
        self.instruments.measure(
            super::types::VocabularyPoint::Words.into(),
            || match block {
                WordBlock::Declaration => CollectWords::<DeclarationKind>::collect_words(self),
                WordBlock::Parameter => CollectWords::<ParameterKind>::collect_words(self),
                WordBlock::Value => CollectWords::<ValueKind>::collect_words(self),
                WordBlock::Mapping => CollectWords::<MappingKind>::collect_words(self),
                WordBlock::Dependency => CollectWords::<DependencyKind>::collect_words(self),
                WordBlock::Origin => CollectWords::<DependencyOrigin>::collect_words(self),
                WordBlock::Unknown => Vec::new(),
            },
        )
    }
}
