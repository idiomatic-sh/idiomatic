//! The `lexical_facts` concept's interface.

use super::types::NameProvenance;
use crate::domain::model_names::types::{FactWords, NameCode};
use crate::domain::model_view::interface::BuildModel;
use crate::domain::model_view::types::QualifiedPath;
use crate::domain::model_view::types::{ModelRead, SemanticModel};
use crate::domain::relations::types::PythonFile;

use ryo_language::{
    ByteSpan, DefinesRow, Dictionary, ImplicitSymbolRow, NodeId, Position, QualifiedNameRow,
    ReferenceRow, ResolvesRow, Rows, ScopeRow,
};

/// The `lexical_facts` concept interface.
pub(crate) trait LexicalFacts: WriteLexicalFacts + QualifyName {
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
}

/// Resolve a potential typing form or qualified name using the lexical model.
pub(crate) trait QualifyName {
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
    fn scope_rows<K, M>(&self, file: &mut PythonFile<'_, K, M>, rows: &mut impl Rows<ScopeRow>)
    where
        K: ryo_language::Instruments,
        M: BuildModel<Instruments = K>;

    /// Writes one row per definition, in source order.
    fn defines_rows<K, M>(
        &self,
        file: &mut PythonFile<'_, K, M>,
        words: &mut Dictionary<K>,
        rows: &mut impl Rows<DefinesRow>,
    ) where
        K: ryo_language::Instruments,
        M: BuildModel<Instruments = K>;

    /// Writes one row per name or attribute expression that is read or deleted and is not the object of an attribute that is read.
    fn reference_rows<K, M>(
        &self,
        file: &mut PythonFile<'_, K, M>,
        words: &mut Dictionary<K>,
        rows: &mut impl Rows<ReferenceRow>,
    ) where
        K: ryo_language::Instruments,
        M: BuildModel<Instruments = K>;

    /// Writes one row per name expression that is read and resolves to a definition of the file.
    fn resolves_rows<K, M>(
        &self,
        file: &mut PythonFile<'_, K, M>,
        words: &mut Dictionary<K>,
        rows: &mut impl Rows<ResolvesRow>,
    ) where
        K: ryo_language::Instruments,
        M: BuildModel<Instruments = K>;

    /// Writes one row per name or attribute expression that is read.
    fn qualified_name_rows<K, M>(
        &self,
        file: &mut PythonFile<'_, K, M>,
        words: &mut Dictionary<K>,
        rows: &mut impl Rows<QualifiedNameRow>,
    ) where
        K: ryo_language::Instruments,
        M: BuildModel<Instruments = K>;

    /// Writes the catalog of names the language supplies to every module: the same rows for every file, owned by its module.
    fn implicit_symbol_rows<K, M>(
        &self,
        file: &mut PythonFile<'_, K, M>,
        words: &mut Dictionary<K>,
        rows: &mut impl Rows<ImplicitSymbolRow>,
    ) where
        K: ryo_language::Instruments,
        M: BuildModel<Instruments = K>;
}
