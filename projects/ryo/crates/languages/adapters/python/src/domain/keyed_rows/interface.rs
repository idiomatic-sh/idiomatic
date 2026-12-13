//! The `keyed_rows` concept's interface.

use crate::domain::model_view::types::ModelInput;

use ryo_language::{
    BindingReadRow, BindingShadowRow, CellWord, Dictionary, LookupScopeRow, ReferenceRow,
    ResolvesRow, Rows, ScopeRow,
};

/// Capabilities of the worker selected for the catalog. Each item borrows only its required reader.
pub(crate) trait KeyedRows:
    PrepareLexical + ReadKeys + ReadDiagnostics + ReadLayout + ReadEmbedded + ReadNames
{
}

/// Prepare lexical ownership for syntax-only catalog items.
pub(crate) trait PrepareLexical {
    /// Populate scopes once in the file's shared lazy model.
    fn prepare_lexical<K>(&self, input: ModelInput<'_, K>)
    where
        K: ryo_language::Instruments;
}

/// Semantic model reads shared by whole and keyed dispatch.
pub(crate) trait ReadKeys:
    crate::domain::binding_facts::interface::WriteBindingFacts
    + crate::domain::lexical_facts::interface::WriteLexicalFacts
{
    /// Writes the row of the scope `key` names: one read of the scope's column.
    fn scope_rows_of<K>(
        &self,
        input: ModelInput<'_, K>,
        key: CellWord,
        rows: &mut impl Rows<ScopeRow>,
    ) where
        K: ryo_language::Instruments;

    /// Writes the row of the name or attribute expression `key` names, when it is read or deleted and is not the object of an
    /// attribute that is read: the chain of attributes under that one node.
    fn reference_rows_of<K>(
        &self,
        input: ModelInput<'_, K>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        key: CellWord,
        rows: &mut impl Rows<ReferenceRow>,
    ) where
        K: ryo_language::Instruments;

    /// Writes the row of the name expression `key` names, when it is read and resolves to a definition of the file: the static
    /// rule asked of that one name, over the lexical part alone.
    fn resolves_rows_of<K>(
        &self,
        input: ModelInput<'_, K>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        key: CellWord,
        rows: &mut impl Rows<ResolvesRow>,
    ) where
        K: ryo_language::Instruments;

    /// Writes the rows of the reads of the name whose word is `key`, in evaluation order: the name is looked up among the file's
    /// names by its text, and its reads in the list of the reads by name.
    fn binding_read_rows_of<K>(
        &self,
        input: ModelInput<'_, K>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        key: CellWord,
        rows: &mut impl Rows<BindingReadRow>,
    ) where
        K: ryo_language::Instruments;

    /// Writes the rows of the shadows of the binding `key` names, in evaluation order: the binding is looked up in the list of the
    /// shadows by binding.
    fn binding_shadow_rows_of<K>(
        &self,
        input: ModelInput<'_, K>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        key: CellWord,
        rows: &mut impl Rows<BindingShadowRow>,
    ) where
        K: ryo_language::Instruments;

    /// Writes the rows of the lookup path of the read or deletion `key` names, nearest first: the read is looked up in the list
    /// of the reads by name expression, and its path walked from the scope it is evaluated in.
    fn lookup_scope_rows_of<K>(
        &self,
        input: ModelInput<'_, K>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        key: CellWord,
        rows: &mut impl Rows<LookupScopeRow>,
    ) where
        K: ryo_language::Instruments;
}

/// Borrow diagnostic projection without requesting a semantic model.
pub(crate) trait ReadDiagnostics {
    /// Diagnostic rows selected at the provider root.
    fn diagnostics(&self) -> &impl ryo_language::DiagnosticRows;
}

/// Borrow physical token and location projections without requesting a model.
pub(crate) trait ReadLayout {
    /// Selected token traversal and row writer.
    fn layout(&self) -> &impl crate::domain::layout_facts::interface::LayoutFacts;
}

/// Borrow the provider-bound embedded annotation projection.
pub(crate) trait ReadEmbedded {
    /// Writer using the same recording kit as dispatch.
    fn embedded(&self) -> &impl crate::domain::semantic_syntax::interface::WriteSemanticSyntax;
}

/// Borrow fixed vocabulary for file relations.
pub(crate) trait ReadNames {
    /// The name policy also used for keyed reads.
    fn names(&self) -> &impl crate::domain::model_names::interface::ModelNames;
}
