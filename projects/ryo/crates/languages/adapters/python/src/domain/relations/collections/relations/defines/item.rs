//! The `defines` relation of the language: every name bound in a Python scope.

use crate::domain::lexical_facts::interface::WriteLexicalFacts;
use crate::domain::model_view::interface::SemanticsAccess as _;
use crate::domain::relations::types::PythonFile;

/// Reads the `defines` rows of one Python file from its syntax tree.
pub(crate) struct DefinesItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    DefinesItem<I> => ryo_language::Defines, file('f, PythonFile<'f, I>) readers(readers: WriteLexicalFacts) |file, words, rows| {
        readers.defines_rows(|part| file.semantics(part), words, rows);
    }
}
