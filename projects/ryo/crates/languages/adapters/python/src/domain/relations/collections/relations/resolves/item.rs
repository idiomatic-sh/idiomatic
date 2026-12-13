//! The `resolves` relation of the language: lexical resolution of references to definitions.

use crate::domain::keyed_rows::interface::KeyedRows;
use crate::domain::model_view::interface::SemanticsAccess as _;
use crate::domain::relations::types::PythonFile;

/// Reads the `resolves` rows of one Python file from its syntax tree.
pub(crate) struct ResolvesItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    ResolvesItem<I> => ryo_language::Resolves, file('f, PythonFile<'f, I>) readers(readers: KeyedRows) |file, words, rows| {
        readers.resolves_rows(|part| file.semantics(part), words, rows);
    }
    key(ryo_language::Column::Resolves(ryo_language::ResolvesColumn::Occurrence)) |file, words, key, rows| {
        readers.resolves_rows_of(file, words, key, rows);
    }
}
