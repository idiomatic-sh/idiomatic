//! The terms contract.

use crate::terms::types::{
    AbsenceCause, DeclaredTerm, Symbol, SymbolMeaning, UnknownReason, WordBlock, Wordness,
};
use ryo_table::table::types::NameText;
use ryo_tree::tree_read::types::ChildOrdinal;

/// The handle of `Terms`: each closed word set implements it, so `term_symbol` takes any of them. Implemented by
/// `DeclarationKind`, `ParameterKind`, `ValueKind`, `MappingKind`, `DependencyKind` and `DependencyOrigin`.
pub trait Term: Copy {
    /// The block of numbers the set's words are in.
    const BLOCK: WordBlock;
    /// The word's number within its set.
    fn number(self) -> ChildOrdinal;
    /// The word as text, for where it leaves the engine.
    fn text(self) -> NameText<'static>;
}

/// What a `Symbol` cell stands for and how a language writes the closed words. Per cell, so every call is two
/// subtractions and a `match` that inline.
pub trait Terms {
    /// The meaning of one symbol: a name the file wrote, a word with its text, an unknown with its reason, or unassigned.
    fn symbol_meaning(&self, symbol: Symbol) -> SymbolMeaning;
    /// Whether the symbol is a closed word (`Term`) or a name.
    fn is_term(&self, symbol: Symbol) -> Wordness;
    /// The symbol a language writes for a closed word.
    fn term_symbol<T>(&self, term: T) -> Symbol
    where
        T: Term;
    /// The symbol a language writes when it cannot resolve a value, carrying why.
    fn unknown_symbol(&self, reason: UnknownReason) -> Symbol;
    /// Every declared word with its symbol and text; walked at load seeding by the caller that holds the instruments.
    fn declared_terms(&self) -> impl Iterator<Item = DeclaredTerm>;
    /// The name of an absence cause, as reports write it.
    fn reason_name(&self, cause: AbsenceCause) -> NameText<'static>;
}

/// Resolve the owner and ordered spellings of a closed vocabulary during schema binding.
pub trait TermsServicePort: Terms {
    /// The texts of one word block, in order; Judge traverses this block for each eligible comparison.
    fn words_of(&self, block: WordBlock) -> Vec<NameText<'static>>;
    /// The name of the block's owner, as reports write it.
    fn owner_of(&self, block: WordBlock) -> NameText<'static>;
}
