//! The contract and number blocks shared by the closed term vocabularies.

/// Where each closed set's words begin among the numbers a name can have: a word is a name that
/// no file has to write down, so it is found by its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WordBlock {
    /// The words of `DeclarationKind`.
    Declaration,
    /// A name a callable binds to an argument or to a result.
    Parameter,
    /// The words of `ValueKind`.
    Value,
    /// The words of `MappingKind`.
    Mapping,
    /// The words of `DependencyKind`.
    Dependency,
    /// The reasons a language declares for a value it cannot resolve statically, by their place in its list.
    Unknown,
    /// The words of `DependencyOrigin`.
    Origin,
}

/// The handle of `Terms`: each closed word set implements it, so `term_symbol` takes any of them. Implemented by
/// `DeclarationKind`, `ParameterKind`, `ValueKind`, `MappingKind`, `DependencyKind` and `DependencyOrigin`.
pub trait Term: Copy {
    /// The block of numbers the set's words are in.
    const BLOCK: WordBlock;
    /// The word's number within its set.
    fn number(self) -> ryo_tree::tree_read::types::ChildOrdinal;
    /// The word as text, for where it leaves the engine.
    fn text(self) -> ryo_table::table::types::NameText<'static>;
}

/// Projection of a closed vocabulary requested by a query.
#[derive(strum::IntoStaticStr)]
pub(crate) enum VocabularyPoint {
    /// Dispatch and collect a complete, ordered set of words.
    #[strum(serialize = "relations.terms.words")]
    Words,
    /// Enumerate `DeclarationKind` spellings.
    #[strum(serialize = "relations.words.declaration")]
    Declaration,
    /// Enumerate `ParameterKind` spellings.
    #[strum(serialize = "relations.words.parameter")]
    Parameter,
    /// Enumerate `ValueKind` spellings.
    #[strum(serialize = "relations.words.value")]
    Value,
    /// Enumerate `MappingKind` spellings.
    #[strum(serialize = "relations.words.mapping")]
    Mapping,
    /// Enumerate `DependencyKind` spellings.
    #[strum(serialize = "relations.words.dependency")]
    Dependency,
    /// Enumerate `DependencyOrigin` spellings.
    #[strum(serialize = "relations.words.origin")]
    Origin,
}

/// Materialize a member's ordered spellings under the reader's measurement policy.
pub(crate) trait VocabularyProjectionServicePort {
    /// Collect the lazy iterator at the declaring vocabulary's measurement point.
    #[track_caller]
    fn project<V>(
        &self,
        words: impl Iterator<Item = ryo_table::table::types::NameText<'static>>,
    ) -> Vec<ryo_table::table::types::NameText<'static>>
    where
        V: VocabulariesItem;
}

/// One vocabulary selected by its declared term type.
pub(crate) trait CollectWords<V: Term> {
    /// Bind the caller's projection policy without allocating an ordered block.
    fn vocabulary(&self) -> impl VocabulariesItem;
}

/// Static spellings and wire order of a closed vocabulary.
pub(crate) trait VocabulariesItem {
    /// Measurement identified by this vocabulary’s own wire declaration.
    const POINT: VocabularyPoint;
    /// Look up a single ordinal without collecting the block.
    fn spelling_at(
        &self,
        number: ryo_tree::tree_read::types::ChildOrdinal,
    ) -> Option<ryo_table::table::types::NameText<'static>>;
    /// Collect every declared spelling in wire order.
    fn ordered_words(&self) -> Vec<ryo_table::table::types::NameText<'static>>;
}

/// Keep the numeric encoder and static spelling decoder on the same wire ordinals.
macro_rules! vocabulary_ordinals {
    ($kind:ident, $block:ident; $( $variant:ident = $ordinal:literal ),+ $(,)?) => {
        impl Term for crate::terms::types::$kind {
            const BLOCK: WordBlock = WordBlock::$block;
            fn number(self) -> ChildOrdinal {
                let ordinal: u32 = match self { $( Self::$variant => $ordinal, )+ };
                ordinal.into()
            }
            fn text(self) -> NameText<'static> {
                let text: &'static str = self.into();
                text.into()
            }
        }

        impl<P> VocabulariesItem for $kind<P>
        where
            P: super::super::interface::VocabularyProjectionServicePort,
        {
            const POINT: super::super::interface::VocabularyPoint = super::super::interface::VocabularyPoint::$block;

            #[inline]
            fn spelling_at(&self, number: ChildOrdinal) -> Option<NameText<'static>> {
                match u32::from(number) {
                    $( $ordinal => Some(crate::terms::types::$kind::$variant.text()), )+
                    _ => None,
                }
            }

            fn ordered_words(&self) -> Vec<NameText<'static>> {
                let words = (0..=u8::MAX).map_while(|number| self.spelling_at(u32::from(number).into()));
                self.0.project::<Self>(words)
            }
        }
    };
}
