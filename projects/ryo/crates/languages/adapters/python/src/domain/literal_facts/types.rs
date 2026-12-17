//! The types of the `literal_facts` concept: what a string holds, and the literal pieces of an f-string.

use ryo_language::Flag;
use ryo_language::NameText;
use ryo_language::Position;

/// What a string, an f-string or a t-string holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StringValue<'b> {
    /// Its parts joined as the parser decoded them.
    Known(NameText<'b>),
    /// It interpolates: its value is made when it runs.
    Interpolated,
}

/// A literal piece of an f-string: a plain string part, or the literal text between its interpolations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LiteralPiece<'n> {
    /// The piece's node.
    pub id: Position,
    /// Its text as the parser decoded it.
    pub value: NameText<'n>,
}

/// A known primitive category and the three explicitly limited predicates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Properties {
    /// The closed primitive category.
    pub kind: NameText<'static>,
    /// Whether a numeric parser value is exactly zero.
    pub zero: Flag,
    /// Whether a decoded string or bytes parser value is empty.
    pub empty: Flag,
    /// Whether the parsed boolean is `True`.
    pub boolean: Flag,
}

/// Vocabulary and syntax access retained by one literal reader.
#[derive(Clone)]
pub(super) struct LiteralInputs<G, Voc> {
    /// Grammar node access.
    pub(super) syntax: G,
    /// Dictionary word handling.
    pub(super) vocabulary: Voc,
}
