//! The `reference` relation of the language: every name reference in a Python file.

use crate::domain::keyed_rows::interface::KeyedRows;
use crate::domain::model_view::interface::SemanticsAccess as _;
use crate::domain::relations::types::PythonFile;

/// Reads the `reference` rows of one Python file from its syntax tree.
pub(crate) struct ReferenceItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    ReferenceItem<I> => ryo_language::Reference, file('f, PythonFile<'f, I>) readers(readers: KeyedRows) |file, words, rows| {
        readers.reference_rows(|part| file.semantics(part), words, rows);
    }
    key(ryo_language::Column::Reference(ryo_language::ReferenceColumn::Occurrence)) |file, words, key, rows| {
        readers.reference_rows_of(file, words, key, rows);
    }
}
