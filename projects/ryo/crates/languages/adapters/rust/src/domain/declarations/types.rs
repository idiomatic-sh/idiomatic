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

/// Syntax and path readers selected for declaration extraction.
#[derive(Clone, Debug)]
pub(crate) struct DeclarationReaders<T, P> {
    /// Rust declaration syntax.
    pub(crate) syntax: T,
    /// Resolve qualified names and simple implementation targets.
    pub(crate) references: P,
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
