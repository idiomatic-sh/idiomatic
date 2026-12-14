//! The `qualified_name` relation of the language: statically resolved dotted names.

use crate::domain::lexical_facts::interface::WriteLexicalFacts as _;
use crate::types::PythonWalk;

/// Reads the `qualified_name` rows of one Python file from its syntax tree.
pub(crate) struct QualifiedNameItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    QualifiedNameItem<I> => ryo_language::QualifiedName, walk(PythonWalk<I>) |file, words, rows| {
        file.lexical.qualified_name_rows(file, words, rows);
    }
}
