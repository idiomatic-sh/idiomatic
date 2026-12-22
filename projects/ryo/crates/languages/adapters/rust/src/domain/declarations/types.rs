//! The types of the `declarations` concept: plain data, public fields and derives, with no
//! constructor and no inherent impl. What Rust declares, in its own words.
use crate::domain::refinements::types::Declared;
use crate::domain::spelling::types::RustSpelling;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::{Missing, ReportText};

/// A declaration of a node: what it declares, the name, and where the name is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Declaration {
    /// What it declares.
    pub declared: Declared,
    /// The name.
    pub name: RustSpelling,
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
    pub target: RustSpelling,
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

/// Result of classifying a syntax node kind that declares its own name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NamedKind {
    /// This node kind declares this Rust kind.
    Declared(Declared),
    /// This node kind does not declare its own name.
    Unnamed,
}

impl From<Option<Declared>> for NamedKind {
    fn from(value: Option<Declared>) -> Self {
        match value {
            Some(declared) => Self::Declared(declared),
            None => Self::Unnamed,
        }
    }
}

impl From<NamedKind> for Option<Declared> {
    fn from(value: NamedKind) -> Self {
        match value {
            NamedKind::Declared(declared) => Some(declared),
            NamedKind::Unnamed => None,
        }
    }
}

/// Result of reading a declaration from a syntax node or `use` tree leaf.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FoundDeclaration {
    /// The node declares this item or binding.
    Declared(Declaration),
    /// The node declares no name.
    Absent,
}

impl From<Option<Declaration>> for FoundDeclaration {
    fn from(value: Option<Declaration>) -> Self {
        match value {
            Some(declaration) => Self::Declared(declaration),
            None => Self::Absent,
        }
    }
}

impl From<FoundDeclaration> for Option<Declaration> {
    fn from(value: FoundDeclaration) -> Self {
        match value {
            FoundDeclaration::Declared(declaration) => Some(declaration),
            FoundDeclaration::Absent => None,
        }
    }
}

/// Result of reading a trait `impl` relationship.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImplementationMatch {
    /// The `impl` implements this trait for this target.
    TraitImpl(Implementation),
    /// The `impl` is inherent or incomplete.
    Absent,
}

impl From<Option<Implementation>> for ImplementationMatch {
    fn from(value: Option<Implementation>) -> Self {
        match value {
            Some(implementation) => Self::TraitImpl(implementation),
            None => Self::Absent,
        }
    }
}

impl From<ImplementationMatch> for Option<Implementation> {
    fn from(value: ImplementationMatch) -> Self {
        match value {
            ImplementationMatch::TraitImpl(implementation) => Some(implementation),
            ImplementationMatch::Absent => None,
        }
    }
}
