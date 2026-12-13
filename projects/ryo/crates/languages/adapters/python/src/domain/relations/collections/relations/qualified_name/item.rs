//! The `qualified_name` relation of the language: statically resolved dotted names.

use crate::domain::lexical_facts::interface::WriteLexicalFacts;
use crate::domain::model_view::interface::SemanticsAccess as _;
use crate::domain::relations::types::PythonFile;

/// Reads the `qualified_name` rows of one Python file from its syntax tree.
pub(crate) struct QualifiedNameItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    QualifiedNameItem<I> => ryo_language::QualifiedName, file('f, PythonFile<'f, I>) readers(readers: WriteLexicalFacts) |file, words, rows| {
        readers.qualified_name_rows(|part| file.semantics(part), words, rows);
    }
}
