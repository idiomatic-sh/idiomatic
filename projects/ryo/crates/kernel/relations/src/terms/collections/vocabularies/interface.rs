//! The contract and number blocks shared by the closed term vocabularies.
use ryo_table::table::types::NameText;
use ryo_tree::tree_read::types::ChildOrdinal;

/// Projection of a closed vocabulary requested by a query.
#[derive(Clone, Copy, Debug, strum::IntoStaticStr)]
pub enum VocabularyPoint {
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

/// Static spellings and wire order of a closed vocabulary.
pub trait VocabulariesItem: Clone + Send + Sync {
    /// The vocabulary's public wire value.
    type Word;
    /// Measurement identified by this vocabulary’s own wire declaration.
    const POINT: VocabularyPoint;
    /// Look up a single ordinal without collecting the block.
    ///
    /// # Errors
    /// Return the original ordinal when it has no spelling in this vocabulary.
    fn spelling_at(&self, number: ChildOrdinal) -> Result<NameText<'static>, ChildOrdinal>;
    /// Collect every declared spelling in wire order.
    fn ordered_words(&self) -> Vec<NameText<'static>>;
}

/// Use the declared wire ordinal for both directions of the vocabulary codec.
macro_rules! vocabulary_conversions {
    ($(#[$doc:meta])* $kind:ident, $block:ident; $( $(#[$variant_doc:meta])* $variant:ident = $ordinal:literal ),+ $(,)?) => {
        impl Term for crate::terms::types::$kind {
            const BLOCK: WordBlock = WordBlock::$block;
        }

        impl From<crate::terms::types::$kind> for ChildOrdinal {
            fn from(word: crate::terms::types::$kind) -> Self {
                let ordinal: u32 = match word { $( crate::terms::types::$kind::$variant => $ordinal, )+ };
                Self::from(ordinal)
            }
        }

        impl From<crate::terms::types::$kind> for NameText<'static> {
            fn from(word: crate::terms::types::$kind) -> Self {
                let text: &'static str = word.into();
                Self::from(text)
            }
        }

        impl TryFrom<ChildOrdinal> for crate::terms::types::$kind {
            type Error = ChildOrdinal;

            fn try_from(number: ChildOrdinal) -> Result<Self,Self::Error> {
                match u32::from(number) {
                    $( $ordinal => Ok(Self::$variant), )+
                    _ => Err(number),
                }
            }
        }
    };
}

/// Bind the member's projection to the selected worker kit.
macro_rules! vocabulary_ordinals {
    ($kind:ident, $block:ident) => {
        impl<I: Instruments> VocabulariesItem for $kind<I> {
            type Word = crate::terms::types::$kind;
            const POINT: super::super::interface::VocabularyPoint =
                super::super::interface::VocabularyPoint::$block;

            #[inline]
            fn spelling_at(&self, number: ChildOrdinal) -> Result<NameText<'static>, ChildOrdinal> {
                crate::terms::types::$kind::try_from(number).map(NameText::from)
            }

            fn ordered_words(&self) -> Vec<NameText<'static>> {
                self.0.measure(Self::POINT.into(), || {
                    crate::terms::types::$kind::iter()
                        .map(NameText::from)
                        .collect()
                })
            }
        }
    };
}
