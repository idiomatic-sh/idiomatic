//! The types of the `declarations` concept: plain data, public fields and derives, with no
//! constructor and no inherent impl. What Rust declares, in its own words.
use crate::domain::refinements::types::Declared;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::{Missing, ReportText};

/// A declaration of a node: what it declares, the name, and where the name is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Declaration {
    /// What it declares.
    pub declared: Declared,
    /// The name.
    pub name: Symbol,
    /// The element the name is: a declaration is known by it when the name is written apart from the declaring node.
    pub named: Position,
    /// Where the name starts.
    pub from: Offset,
    /// Where the name ends.
    pub to: Offset,
}

/// Syntax and path readers selected for declaration extraction.
#[derive(Clone, Debug)]
pub(crate) struct DeclarationReaders<X, B, P, A> {
    /// Implementation names.
    pub(crate) implementations: X,
    /// Pattern binding semantics.
    pub(crate) bindings: B,
    /// Rust syntax navigation.
    pub(crate) navigation: A,
    /// Resolve qualified names and simple implementation targets.
    pub(crate) references: P,
}

/// A trait an `impl` implements, and what inherits it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Implementation {
    /// The type that writes the trait.
    pub contract: Position,
    /// The name of the trait.
    pub target: Symbol,
    /// What inherits it: the declaration of the type, when the file declares it once by a single name, otherwise the `impl` itself.
    pub declaration: Position,
}

/// A partially known declaration can also report an unresolved kind.
pub(crate) struct IncompleteDeclaration {
    /// Unresolved declaration.
    pub(crate) missing: Missing,
    /// Reason for reporting partial coverage.
    pub(crate) reason: ReportText<'static>,
}
