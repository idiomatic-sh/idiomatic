//! The `lexical_facts` concept's interface.

use super::types::{
    NameProvenance, ProvenanceWords, QualifiedNameRowMatch, ReferenceRowMatch, ResolutionSource,
    ResolvesRowMatch, ScopeRowMatch,
};
use crate::domain::model_names::types::FactWords;
use crate::domain::model_view::types::PythonFile;
use crate::domain::model_view::types::QualifiedPath;
use crate::domain::model_view::types::{ModelRead, SemanticModel};
use ryo_language::Instruments;

use ryo_language::ByteSpan;
use ryo_language::DefinesRow;
use ryo_language::Dictionary;
use ryo_language::ImplicitSymbolRow;
use ryo_language::NodeId;
use ryo_language::Position;
use ryo_language::QualifiedNameRow;
use ryo_language::ReferenceRow;
use ryo_language::ResolvesRow;
use ryo_language::RowsServicePort as Rows;
use ryo_language::ScopeRow;

/// The `lexical_facts` concept interface.
pub(crate) trait LexicalFactsServicePort {
    /// Kit selected when binding the worker.
    type Recorder: Instruments;
    /// Reuse the worker recorder for a scoped projection.
    fn instruments(&self) -> &Self::Recorder;
    /// Bind a mutable file model and its selected relation writer for a single projection.
    type Projection<'a, 'f, Out>: From<(&'a Self, &'a mut PythonFile<'f>, &'a mut Out)>
        + LexicalProjectionServicePort<Out>
    where
        Self: 'a,
        'f: 'a,
        Out: 'a;

    /// The bytes of the node `at`.
    fn span_at(&self, read: ModelRead<'_>, at: Position) -> ByteSpan;

    /// The node cell of the node `at` of the file being read.
    fn node(&self, read: ModelRead<'_>, at: Position) -> NodeId;

    /// How many nodes the file's own tree has: the relations that state the file's own names leave the nodes of embedded
    /// expressions out, which follow them.
    fn own_count(&self, read: ModelRead<'_>) -> Position;

    /// The row of the scope `at`: the scope and the scope it is evaluated in (the module is in itself); not a scope when `at` opens no
    /// namespace.
    fn scope_row(&self, read: ModelRead<'_>, at: Position) -> ScopeRowMatch;

    /// The row of the name or attribute expression `at`, when it is read or deleted and is not the object of an attribute that is
    /// read: the dotted name it writes, left in `path`.
    fn reference_row(
        &self,
        read: ModelRead<'_>,
        words: &mut Dictionary,
        path: &mut QualifiedPath,
        at: Position,
    ) -> ReferenceRowMatch;

    /// The row of the name expression `at`, when it is read and resolution gives its name a definition of the file: the model's
    /// resolution part for every name, or the static rule asked of this name alone.
    fn resolves_row(
        &self,
        read: ModelRead<'_>,
        words: &mut Dictionary,
        known: &mut FactWords,
        at: Position,
        source: ResolutionSource,
    ) -> ResolvesRowMatch;

    /// Where the name or attribute expression `at` comes from, with its path left in `path` when it has one. It reads the model's
    /// lexical part and its static resolution, and no node table.
    fn qualify(
        &self,
        model: &SemanticModel,
        at: Position,
        path: &mut QualifiedPath,
    ) -> NameProvenance;

    /// The row of the name or attribute expression `at`, when it is read: where it comes from, and its qualified name when it has
    /// one.
    fn qualified_name_row(
        &self,
        read: ModelRead<'_>,
        words: &mut Dictionary,
        labels: ProvenanceWords,
        path: &mut QualifiedPath,
        at: Position,
    ) -> QualifiedNameRowMatch;
}

/// Measured projections for the implicit and qualified name catalogs.
pub(crate) struct LexicalVocabulary<W, U, Q, C> {
    /// Provenance labels, in insertion order.
    pub(crate) batch: W,
    /// Unknown path for an unproven origin.
    pub(crate) origins: U,
    /// Versioned builtin entries.
    pub(crate) builtins: Q,
    /// Encoding for catalog and name cells.
    pub(crate) cells: C,
}

/// A single file and its output writer, borrowed from the dispatching reader.
pub(crate) trait LexicalProjectionServicePort<Out> {
    /// Writes one row per scope.
    fn scope_rows(self)
    where
        Out: Rows<ScopeRow>;
    /// Writes one row per definition, in source order.
    fn defines_rows(self, words: &mut Dictionary)
    where
        Out: Rows<DefinesRow>;
    /// Writes one row per name or attribute expression that is read or deleted and is not the object of an attribute that is read.
    fn reference_rows(self, words: &mut Dictionary)
    where
        Out: Rows<ReferenceRow>;
    /// Writes one row per name expression that is read and resolves to a definition of the file.
    fn resolves_rows(self, words: &mut Dictionary)
    where
        Out: Rows<ResolvesRow>;
    /// Writes one row per name or attribute expression that is read.
    fn qualified_name_rows(self, words: &mut Dictionary)
    where
        Out: Rows<QualifiedNameRow>;
    /// Writes the catalog of names the language supplies to every module: the same rows for every file, owned by its module.
    fn implicit_symbol_rows(self, words: &mut Dictionary)
    where
        Out: Rows<ImplicitSymbolRow>;
}
