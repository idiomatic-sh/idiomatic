//! The types of the `lexical_facts` concept: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::qualification::types::Version;
use ryo_language::Symbol;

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
    pub name: ryo_language::NameText<'static>,
    /// First Python major version providing the name.
    pub major: ryo_language::Integer,
    /// First Python minor version providing the name.
    pub minor: ryo_language::Integer,
}

/// Operations bound to the worker for the lexical symbol catalog.
#[derive(Clone, Debug)]
pub(crate) struct LexicalSymbols<B, Q, U> {
    /// Interning of fixed provenance labels.
    pub(crate) labels: B,
    /// Catalog of versioned Python builtins.
    pub(crate) builtins: Q,
    /// Unknown values for unresolved qualified names.
    pub(crate) origins: U,
}

/// Project the versioned catalog into implicit symbols for one module.
pub(crate) struct ImplicitBuiltins<'a, R, I, N> {
    /// Intern names using the same dictionary as the remaining entries.
    pub(crate) names: &'a N,
    /// The file's top-level scope.
    pub(crate) scope: ryo_language::NodeId,
    /// File requesting the inventory.
    pub(crate) file: ryo_language::FileId,
    /// Interned builtin label.
    pub(crate) kind: Symbol,
    /// Dictionary shared with the remaining implicit entries.
    pub(crate) words: &'a mut ryo_language::Dictionary<I>,
    /// Symbols retained by this worker.
    pub(crate) held: &'a mut crate::domain::model_names::types::FixedWords,
    /// The actual implicit symbol output.
    pub(crate) rows: &'a mut R,
}
