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
    fn number(self) -> ryo_tree::ChildOrdinal;
    /// The word as text, for where it leaves the engine.
    fn text(self) -> ryo_table::NameText<'static>;
}

/// Keep the numeric encoder and static spelling decoder on the same wire ordinals.
macro_rules! vocabulary_ordinals {
    ($kind:ident, $block:ident; $( $variant:ident = $ordinal:literal ),+ $(,)?) => {
        impl Term for $kind {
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
        /// Static spelling of an ordinal in this densely numbered vocabulary.
        #[inline]
        pub(in crate::terms) fn spelling_at(number: ChildOrdinal) -> Option<NameText<'static>> {
            match u32::from(number) { $( $ordinal => Some($kind::$variant.text()), )+ _ => None }
        }
    };
}
