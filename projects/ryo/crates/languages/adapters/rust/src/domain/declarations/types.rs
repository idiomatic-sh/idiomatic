//! The types of the `declarations` concept: plain data, public fields and derives, with no
//! constructor and no inherent impl. What Rust declares, in its own words.

use crate::domain::refinements::types::Declared;

/// A declaration of a node: what it declares, the name, and where the name is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Declaration {
    /// What it declares.
    pub declared: Declared,
    /// The name.
    pub name: ryo_language::Symbol,
    /// The element the name is: a declaration is known by it when the name is written apart from the declaring node.
    pub named: ryo_language::Position,
    /// Where the name starts.
    pub from: ryo_language::Offset,
    /// Where the name ends.
    pub to: ryo_language::Offset,
}

/// A trait a trait requires, as the bound writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Supertrait {
    /// The type that writes the bound.
    pub contract: ryo_language::Position,
    /// The name of the trait it requires.
    pub target: ryo_language::Symbol,
}

/// A trait an `impl` implements, and what inherits it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Implementation {
    /// The type that writes the trait.
    pub contract: ryo_language::Position,
    /// The name of the trait.
    pub target: ryo_language::Symbol,
    /// What inherits it: the declaration of the type, when the file declares it once by a single name, otherwise the `impl` itself.
    pub declaration: ryo_language::Position,
}

/// Grammar and row readers needed by the declaration service.
pub(crate) struct DeclarationParts<E, T, B, R, H, S, C, F> {
    /// Element traversal.
    pub(crate) elements: E,
    /// Symbol table operations.
    pub(crate) symbols: T,
    /// Pattern and parameter reader.
    pub(crate) bindings: B,
    /// Path and call reader.
    pub(crate) references: R,
    /// Implementation header and unique type lookup.
    pub(crate) implementations: H,
    /// Lexical ownership.
    pub(crate) scopes: S,
    /// Node identities.
    pub(crate) cells: C,
    /// Rust declaration vocabulary.
    pub(crate) refinements: F,
}
