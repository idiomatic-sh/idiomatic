//! Stable term numbers and names.
use super::constants::{
    BLOCK_SIZE, DECLARATION_OWNER, DEPENDENCY_OWNER, MAPPING_OWNER, NO_MANIFESTS,
    NO_SUCH_CONSTRUCT, NOT_A_DOCUMENT, NOT_A_KEYED_DOCUMENT, NOT_CODE, NOT_YET_READ, ORIGIN_OWNER,
    PARAMETER_OWNER, TERM_BASE, UNKNOWN_OWNER, VALUE_OWNER,
};
use super::interface::{Term, TermsServicePort};
use super::types::{ReasonName, ReasonSpelling};
use crate::terms::collections::vocabularies::interface::{VocabulariesItem, VocabularyPoint};
use crate::terms::types::{
    AbsenceCause, DeclarationKind, DeclaredTerm, DependencyKind, DependencyOrigin, MappingKind,
    ParameterKind, Symbol, SymbolMeaning, UnknownReason, ValueKind, WordBlock, WordTexts, Wordness,
};
use instrumentation::{Instruments, PointName};
use ryo_table::table::types::NameText;
use ryo_tree::tree_read::types::ChildOrdinal;
use strum::IntoEnumIterator as _;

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
impl<T: Term> From<T> for Symbol {
    fn from(term: T) -> Self {
        let ordinal: ChildOrdinal = term.into();
        (u32::from(start_of(T::BLOCK)) + u32::from(ordinal)).into()
    }
}
impl From<VocabularyPoint> for PointName {
    fn from(value: VocabularyPoint) -> Self {
        let name: &'static str = value.into();
        name.into()
    }
}

/// Read closed vocabularies during typing using the query worker's measurement adapter.
#[derive(Clone)]
pub(super) struct TermsService<I, D, P, V, M, K, O> {
    /// The recorder selected for the whole vocabulary request.
    instruments: I,
    /// Closed declaration kind words.
    declarations: D,
    /// Closed parameter kind words.
    parameters: P,
    /// Closed value kind words.
    values: V,
    /// Closed mapping kind words.
    mappings: M,
    /// Closed dependency kind words.
    dependencies: K,
    /// Closed dependency origin words.
    origins: O,
}

impl<I, D, P, V, M, K, O> TermsService<I, D, P, V, M, K, O>
where
    I: Instruments,
    D: VocabulariesItem<Word = DeclarationKind>,
    P: VocabulariesItem<Word = ParameterKind>,
    V: VocabulariesItem<Word = ValueKind>,
    M: VocabulariesItem<Word = MappingKind>,
    K: VocabulariesItem<Word = DependencyKind>,
    O: VocabulariesItem<Word = DependencyOrigin>,
{
    /// Bind the query worker's instruments.
    pub(super) const fn new(
        instruments: I,
        declarations: D,
        parameters: P,
        values: V,
        mappings: M,
        dependencies: K,
        origins: O,
    ) -> Self {
        Self {
            instruments,
            declarations,
            parameters,
            values,
            mappings,
            dependencies,
            origins,
        }
    }
}

impl<I, D, P, V, M, K, O> TermsServicePort for TermsService<I, D, P, V, M, K, O>
where
    I: Instruments,
    D: VocabulariesItem<Word = DeclarationKind>,
    P: VocabulariesItem<Word = ParameterKind>,
    V: VocabulariesItem<Word = ValueKind>,
    M: VocabulariesItem<Word = MappingKind>,
    K: VocabulariesItem<Word = DependencyKind>,
    O: VocabulariesItem<Word = DependencyOrigin>,
{
    fn term_symbol<T>(&self, term: T) -> Symbol
    where
        T: Term,
    {
        Symbol::from(term)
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
            0 => self.declarations.spelling_at(ordinal),
            1 => self.parameters.spelling_at(ordinal),
            2 => self.values.spelling_at(ordinal),
            3 => self.mappings.spelling_at(ordinal),
            4 => self.dependencies.spelling_at(ordinal),
            5 => return SymbolMeaning::Unknown(number.into()),
            6 => self.origins.spelling_at(ordinal),
            _ => return SymbolMeaning::Unassigned,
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
        fn declared<T>(term: T) -> DeclaredTerm
        where
            T: Term,
        {
            DeclaredTerm {
                symbol: Symbol::from(term),
                text: term.into(),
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
    fn owner_of(&self, block: WordBlock) -> NameText<'static> {
        vocabulary_owner(block)
    }
    fn words_of(&self, block: WordBlock) -> WordTexts {
        if block == WordBlock::Unknown {
            return WordTexts::empty();
        }
        WordTexts(
            self.instruments
                .measure(VocabularyPoint::Words.into(), || match block {
                    WordBlock::Declaration => self.declarations.ordered_words(),
                    WordBlock::Parameter => self.parameters.ordered_words(),
                    WordBlock::Value => self.values.ordered_words(),
                    WordBlock::Mapping => self.mappings.ordered_words(),
                    WordBlock::Dependency => self.dependencies.ordered_words(),
                    WordBlock::Origin => self.origins.ordered_words(),
                    WordBlock::Unknown => Vec::new(),
                }),
        )
    }
}

/// The schema label belonging to this block.
const fn vocabulary_owner(block: WordBlock) -> NameText<'static> {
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

impl Symbol {
    /// The symbol reserved for empty text by the file facts contract.
    pub const EMPTY_WORD: Self = super::types::wrap_symbol(0);
    /// The absence of a file symbol.
    pub const NO_SYMBOL: Self = super::types::wrap_symbol(u32::MAX);
}

impl ReasonName {
    /// Name a reason in a language declaration.
    #[must_use = "the declared name is returned by value"]
    pub const fn literal(value: ReasonSpelling) -> Self {
        super::types::wrap_reason_name(value)
    }
}

impl UnknownReason {
    /// Construct a constant reason code. The language owns the allocation of codes.
    #[must_use = "the declared reason is returned by value"]
    pub const fn declared<const CODE: u8>() -> Self {
        super::types::wrap_unknown_reason(CODE)
    }
}
