//! The `keyed_rows` concept's interface.

use crate::domain::model_view::types::PythonFile;
use ryo_language::Instruments;

use crate::domain::model_view::types::ModelRead;
use crate::domain::node::types::NodePosition;
use ryo_language::BindingReadRow;
use ryo_language::BindingShadowRow;
use ryo_language::CellWord;
use ryo_language::Dictionary;
use ryo_language::LookupScopeRow;
use ryo_language::ReferenceRow;
use ryo_language::ResolvesRow;
use ryo_language::RowsServicePort as Rows;
use ryo_language::ScopeRow;

/// The `keyed_rows` concept interface.
pub(crate) trait KeyedRowsServicePort {
    /// Kit selected when binding the worker.
    type Recorder: Instruments;
    /// Reuse the worker recorder for a scoped projection.
    fn instruments(&self) -> &Self::Recorder;
    /// Bind a mutable file model and its selected relation writer for a single projection.
    type Projection<'a, 'f, Out>: From<(&'a Self, &'a mut PythonFile<'f>, &'a mut Out)>
        + KeyedProjectionServicePort<Out>
    where
        Self: 'a,
        'f: 'a,
        Out: 'a;

    /// Translate a selected key to its position in the physical file.
    fn own_place(&self, read: ModelRead<'_>, key: CellWord) -> NodePosition;
}

/// A single file and its output writer, borrowed from the dispatching reader.
pub(crate) trait KeyedProjectionServicePort<Out> {
    /// Writes the row of the scope `key` names: one read of the scope's column.
    fn scope_rows_of(self, key: CellWord)
    where
        Out: Rows<ScopeRow>;
    /// Writes the row of the name or attribute expression `key` names, when it is read or deleted and is not the object of an
    /// attribute that is read: the chain of attributes under that one node.
    fn reference_rows_of(self, words: &mut Dictionary, key: CellWord)
    where
        Out: Rows<ReferenceRow>;
    /// Writes the row of the name expression `key` names, when it is read and resolves to a definition of the file: the static
    /// rule asked of that one name, over the lexical part alone.
    fn resolves_rows_of(self, words: &mut Dictionary, key: CellWord)
    where
        Out: Rows<ResolvesRow>;
    /// Writes the rows of the reads of the name whose word is `key`, in evaluation order: the name is looked up among the file's
    /// names by its text, and its reads in the list of the reads by name.
    fn binding_read_rows_of(self, words: &mut Dictionary, key: CellWord)
    where
        Out: Rows<BindingReadRow>;
    /// Writes the rows of the shadows of the binding `key` names, in evaluation order: the binding is looked up in the list of the
    /// shadows by binding.
    fn binding_shadow_rows_of(self, words: &mut Dictionary, key: CellWord)
    where
        Out: Rows<BindingShadowRow>;
    /// Writes the rows of the lookup path of the read or deletion `key` names, nearest first: the read is looked up in the list
    /// of the reads by name expression, and its path walked from the scope it is evaluated in.
    fn lookup_scope_rows_of(self, words: &mut Dictionary, key: CellWord)
    where
        Out: Rows<LookupScopeRow>;
}
