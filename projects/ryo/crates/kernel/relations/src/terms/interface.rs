//! The terms contract.

use crate::terms::types::{
    AbsenceCause, DeclaredTerm, Symbol, SymbolMeaning, UnknownReason, WordBlock, WordTexts,
    Wordness,
};
use ryo_table::table::types::NameText;
use ryo_tree::tree_read::types::ChildOrdinal;

/// Each closed word set has a wire ordinal and a static spelling. Implemented by
/// `DeclarationKind`, `ParameterKind`, `ValueKind`, `MappingKind`, `DependencyKind` and `DependencyOrigin`.
pub trait Term: Copy + Into<ChildOrdinal> + Into<NameText<'static>> {
    /// The block of numbers the set's words are in.
    const BLOCK: WordBlock;
}

/// What a `Symbol` cell stands for and how a language writes the closed words. Per cell, so every call is two
/// subtractions and a `match` that inline.
pub trait TermsServicePort {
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
    /// The texts of one word block, in order; Judge traverses this block for each eligible comparison.
    fn words_of(&self, block: WordBlock) -> WordTexts;
    /// The name of the block's owner, as reports write it.
    fn owner_of(&self, block: WordBlock) -> NameText<'static>;
}
