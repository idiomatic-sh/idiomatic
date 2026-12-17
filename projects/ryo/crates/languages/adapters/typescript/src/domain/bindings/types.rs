//! The types of the `bindings` concept: plain data, public fields and derives, with no constructor and no inherent impl.

use ryo_language::DeclarationKind;
use ryo_language::Position;

/// One name a declaration binds: the `defines` row it gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Definition {
    /// The declaration: a parameter, or the node that declares the name.
    pub id: Position,
    /// The binding identifier that names it.
    pub binding: Position,
    /// The scope the name binds in.
    pub owner: Position,
    /// What kind of declaration it is.
    pub kind: DeclarationKind,
}
