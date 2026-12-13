//! Grammar readers used by the walk and parser.

use super::types::Field;
use super::types::{ColonPresence, Importance, NamePresence, Word, WordPosition, WordTotal};
use crate::domain::tokens::types::Token;

/// Grammar vocabulary and coverage for a linked worker.
pub(crate) trait Syntax {
    /// Classify the finished tree from its parser diagnostic count.
    fn completeness(&self, errors: ryo_language::Count) -> ryo_language::FileCompleteness;
    /// Grammar names in numeric order.
    fn names(&self) -> ryo_language::WalkKinds;
    /// Published spelling of one field.
    fn field_name(&self, field: Field) -> ryo_language::NameText<'static>;
    /// Fields in numeric order.
    fn fields(&self) -> impl Iterator<Item = Field>;
    /// Whether a grammar kind carries text.
    fn spells(&self, kind: ryo_language::KindBits) -> ryo_language::TextCarriage;
}

/// Complete vocabulary exposed by the walk.
pub(crate) trait WalkNames {
    /// Reader used for element and file classification.
    type Grammar: Syntax;
    /// The bound reader.
    fn grammar(&self) -> &Self::Grammar;
    /// Kind, field and fixed names for registration.
    fn vocabulary(&self) -> ryo_language::WalkVocabulary;
}

/// Read declaration roles and component delimiters.
pub(crate) trait Declarations {
    /// The numeric role stored in the file tree.
    fn field_bits(&self, field: Field) -> ryo_language::FieldCode;

    /// Reports whether `(bang, word)` forms CSS `!important`.
    #[must_use = "discarding the returned value drops computed data"]
    fn is_important_pair(&self, bang: Word<'_>, word: Word<'_>) -> Importance;

    /// Returns the field role of the `place`-th non-trivia word of a declaration.
    #[must_use = "discarding the returned value drops computed data"]
    fn declaration_word_field(
        &self,
        place: WordPosition,
        word_count: WordTotal,
        name: NamePresence,
        colon: ColonPresence,
        importance: Importance,
    ) -> Field;

    /// The mirror of an opening token (§5.3): the `)-token` of a `(-token` or a `function-token`, the `]-token` of a `[-token`, the
    /// `}-token` of a `{-token`; nothing for any other token.
    #[must_use = "discarding the returned value drops computed data"]
    fn mirror(&self, token: Token) -> Option<Token>;
}
