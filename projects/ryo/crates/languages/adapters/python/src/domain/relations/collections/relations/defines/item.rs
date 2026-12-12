//! The `defines` relation of the language: every name bound in a Python scope.

use crate::domain::lexical_facts::interface::WriteLexicalFacts as _;
use crate::domain::model_view::types::PythonWalk;

/// Reads the `defines` rows of one Python file from its syntax tree.
pub(crate) struct DefinesItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    DefinesItem<I> => ryo_language::Defines, walk(PythonWalk<I>) |file, words, rows| {
        file.lexical.defines_rows(file, words, rows);
    }
}
