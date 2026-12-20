//! The types of the `lexical_facts` concept: plain data, public fields and derives, with no constructor and no inherent impl.
use crate::domain::model_names::types::FixedWords;
use crate::domain::qualification::types::Version;
use crate::domain::qualification::types::{PythonMajor, PythonMinor};
use ryo_language::Dictionary;
use ryo_language::FileId;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::QualifiedNameRow;
use ryo_language::ReferenceRow;
use ryo_language::ResolvesRow;
use ryo_language::ScopeRow;
use ryo_language::Symbol;
use std::sync::Arc;

/// Where a name or attribute expression that is read comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NameProvenance {
    /// An import: the path is the imported name and the attributes read from it.
    Import,
    /// A builtin of the language, there since the version: the path starts at the builtins module.
    Builtin(Version),
    /// A definition of the file that is not an import: no path.
    Local,
    /// Nothing the file defines and no builtin: no path.
    Unresolved,
    /// A wildcard import or a deletion leaves the origin unproven: no path.
    Ambiguous,
}

/// The five words that say where a name comes from, as the file's words have them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ProvenanceWords {
    /// An import.
    pub import: Symbol,
    /// A builtin.
    pub builtin: Symbol,
    /// A definition of the file that is not an import.
    pub local: Symbol,
    /// Nothing the file defines and no builtin.
    pub unresolved: Symbol,
    /// An origin left unproven.
    pub ambiguous: Symbol,
}

/// A potential Python environment-provided name and its target-version origin.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CatalogName {
    /// The spelling made available by Python.
    pub name: NameText<'static>,
    /// First Python major version providing the name.
    pub major: PythonMajor,
    /// First Python minor version providing the name.
    pub minor: PythonMinor,
}

/// Project the versioned catalog into implicit symbols for one module.
pub(crate) struct ImplicitBuiltins<'a, R, N> {
    /// Vocabulary for interned catalog names.
    pub(crate) names: &'a N,
    /// The file's top-level scope.
    pub(crate) scope: NodeId,
    /// File requesting the inventory.
    pub(crate) file: FileId,
    /// Interned builtin label.
    pub(crate) kind: Symbol,
    /// Dictionary shared with the remaining implicit entries.
    pub(crate) words: &'a mut Dictionary,
    /// Symbols retained by this worker.
    pub(crate) held: &'a mut FixedWords,
    /// The actual implicit symbol output.
    pub(crate) rows: &'a mut R,
}

/// Resolution work required by the current demand.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ResolutionSource {
    /// Use the whole-file model.
    Built,
    /// Resolve just the requested name.
    Single,
}

/// Services shared by every request for the current worker.
pub(super) struct LexicalFactsInputs<M, L, N, G, C, R, W, U, Q> {
    /// Lazy semantic builder shared by all the worker’s projections.
    pub view: Arc<M>,
    /// Read syntax positions and lexical scopes.
    pub lexical: L,
    /// Look up file names and their vocabulary.
    pub names: N,
    /// Translate parser positions to file positions.
    pub nodes: G,
    /// Encodes a file and syntax position as a node id.
    pub cells: C,
    /// Resolve a single name or read an existing resolution.
    pub resolution: R,
    /// Intern provenance labels in catalog order.
    pub batch: W,
    /// Encode unresolved qualified names.
    pub origins: U,
    /// Emit the versioned builtin catalog.
    pub builtins: Q,
}

/// Outcome of building a `scope` row for one node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScopeRowMatch {
    /// The node opens a scope and produces this row.
    Row(ScopeRow),
    /// The node does not open a scope.
    NotScope,
}

impl From<Option<ScopeRow>> for ScopeRowMatch {
    fn from(value: Option<ScopeRow>) -> Self {
        match value {
            Some(row) => Self::Row(row),
            None => Self::NotScope,
        }
    }
}

impl From<ScopeRowMatch> for Option<ScopeRow> {
    fn from(value: ScopeRowMatch) -> Self {
        match value {
            ScopeRowMatch::Row(row) => Some(row),
            ScopeRowMatch::NotScope => None,
        }
    }
}

/// Outcome of building a `reference` row for one node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReferenceRowMatch {
    /// The node produces this reference row.
    Row(ReferenceRow),
    /// The node does not produce a reference row.
    NotReference,
}

impl From<Option<ReferenceRow>> for ReferenceRowMatch {
    fn from(value: Option<ReferenceRow>) -> Self {
        match value {
            Some(row) => Self::Row(row),
            None => Self::NotReference,
        }
    }
}

impl From<ReferenceRowMatch> for Option<ReferenceRow> {
    fn from(value: ReferenceRowMatch) -> Self {
        match value {
            ReferenceRowMatch::Row(row) => Some(row),
            ReferenceRowMatch::NotReference => None,
        }
    }
}

/// Outcome of building a `resolves` row for one node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResolvesRowMatch {
    /// The read name resolves to a file definition and produces this row.
    Row(ResolvesRow),
    /// The node does not produce a resolves row.
    Unresolved,
}

impl From<Option<ResolvesRow>> for ResolvesRowMatch {
    fn from(value: Option<ResolvesRow>) -> Self {
        match value {
            Some(row) => Self::Row(row),
            None => Self::Unresolved,
        }
    }
}

impl From<ResolvesRowMatch> for Option<ResolvesRow> {
    fn from(value: ResolvesRowMatch) -> Self {
        match value {
            ResolvesRowMatch::Row(row) => Some(row),
            ResolvesRowMatch::Unresolved => None,
        }
    }
}

/// Outcome of building a `qualified_name` row for one node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QualifiedNameRowMatch {
    /// The read name or attribute produces this qualified-name row.
    Row(QualifiedNameRow),
    /// The node is not a read name or attribute expression.
    NotReadable,
}

impl From<Option<QualifiedNameRow>> for QualifiedNameRowMatch {
    fn from(value: Option<QualifiedNameRow>) -> Self {
        match value {
            Some(row) => Self::Row(row),
            None => Self::NotReadable,
        }
    }
}

impl From<QualifiedNameRowMatch> for Option<QualifiedNameRow> {
    fn from(value: QualifiedNameRowMatch) -> Self {
        match value {
            QualifiedNameRowMatch::Row(row) => Some(row),
            QualifiedNameRowMatch::NotReadable => None,
        }
    }
}
