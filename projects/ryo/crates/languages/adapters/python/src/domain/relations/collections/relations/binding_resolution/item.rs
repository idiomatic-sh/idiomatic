//! The `binding_resolution` relation of the language: binding events resolving each read in Python control flow.

use crate::domain::binding_facts::interface::WriteBindingFacts;
use crate::domain::model_view::interface::SemanticsAccess as _;
use crate::domain::relations::types::PythonFile;

/// Reads the `binding_resolution` rows of one Python file from its syntax tree.
pub(crate) struct BindingResolutionItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    BindingResolutionItem<I> => ryo_language::BindingResolution, file('f, PythonFile<'f, I>) readers(readers: WriteBindingFacts) |file, words, rows| {
        readers.binding_resolution_rows(|part| file.semantics(part), words, rows);
    }
}
