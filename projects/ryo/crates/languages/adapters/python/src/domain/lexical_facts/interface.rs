//! The `lexical_facts` concept's interface.

use super::types::{NameProvenance, ProvenanceWords};
use crate::domain::model_names::types::{FactWords, NameCode};
use crate::domain::model_view::interface::SemanticsAccess;
use crate::domain::model_view::types::QualifiedPath;
use crate::domain::model_view::types::{ModelRead, SemanticModel};

use ryo_language::{
    ByteSpan, DefinesRow, Dictionary, ImplicitSymbolRow, NodeId, Position, QualifiedNameRow,
    ReferenceRow, ResolvesRow, Rows, ScopeRow,
};

/// The `lexical_facts` concept interface.
pub(crate) trait LexicalFacts {
    /// A file writer constructed by the linked provider.
    type Writer<I: ryo_language::Instruments>: WriteLexicalFacts;
    /// Bind once for all files handled by this provider.
    fn writer<I>(&self, instruments: I) -> Self::Writer<I>
    where
        I: ryo_language::Instruments;

    /// The bytes of the node `at`.
    fn span_at(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> ByteSpan;

    /// The node cell of the node `at` of the file being read.
    fn node(&self, read: ModelRead<'_, impl ryo_language::Instruments>, at: Position) -> NodeId;

    /// How many nodes the file's own tree has: the relations that state the file's own names leave the nodes of embedded
    /// expressions out, which follow them.
    fn own_count(&self, read: ModelRead<'_, impl ryo_language::Instruments>) -> Position;

    /// The row of the scope `at`: the scope and the scope it is evaluated in (the module is in itself); none when `at` opens no
    /// namespace.
    fn scope_row(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<ScopeRow>;

    /// The row of the name or attribute expression `at`, when it is read or deleted and is not the object of an attribute that is
    /// read: the dotted name it writes, left in `path`.
    fn reference_row(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        path: &mut QualifiedPath,
        at: Position,
    ) -> Option<ReferenceRow>;

    /// The row of the name expression `at`, when it is read and `resolved` gives its name a definition of the file: the model's
    /// resolution part for every name, or the static rule asked of this name alone.
    fn resolves_row(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        known: &mut FactWords,
        at: Position,
        resolved: impl FnOnce(NameCode) -> Option<Position>,
    ) -> Option<ResolvesRow>;

    /// Where the name or attribute expression `at` comes from, with its path left in `path` when it has one. It reads the model's
    /// lexical part and its static resolution, and no node table.
    fn qualify(
        &self,
        model: &SemanticModel,
        at: Position,
        path: &mut QualifiedPath,
    ) -> NameProvenance;
}

/// Whole-file lexical relation writers.
pub(crate) trait WriteLexicalFacts {
    /// Writes one row per scope.
    fn scope_rows<V>(&self, file: &mut V, rows: &mut impl Rows<ScopeRow>)
    where
        V: SemanticsAccess;

    /// Writes one row per definition, in source order.
    fn defines_rows<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<DefinesRow>,
    ) where
        V: SemanticsAccess;

    /// Writes one row per name or attribute expression that is read or deleted and is not the object of an attribute that is read.
    fn reference_rows<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<ReferenceRow>,
    ) where
        V: SemanticsAccess;

    /// Writes one row per name expression that is read and resolves to a definition of the file.
    fn resolves_rows<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<ResolvesRow>,
    ) where
        V: SemanticsAccess;

    /// The row of the name or attribute expression `at`, when it is read: where it comes from, and its qualified name when it has
    /// one.
    fn qualified_name_row(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        labels: ProvenanceWords,
        path: &mut QualifiedPath,
        at: Position,
    ) -> Option<QualifiedNameRow>;

    /// Writes one row per name or attribute expression that is read.
    fn qualified_name_rows<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<QualifiedNameRow>,
    ) where
        V: SemanticsAccess;

    /// Writes the catalog of names the language supplies to every module: the same rows for every file, owned by its module.
    fn implicit_symbol_rows<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<ImplicitSymbolRow>,
    ) where
        V: SemanticsAccess;
}
