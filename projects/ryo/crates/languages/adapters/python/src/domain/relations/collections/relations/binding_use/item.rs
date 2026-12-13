//! The `binding_use` relation of the language: pairs of binding events reaching reads in Python control flow.

use crate::domain::binding_facts::interface::WriteBindingFacts;
use crate::domain::model_view::interface::SemanticsAccess as _;
use crate::domain::relations::types::PythonFile;

/// Reads the `binding_use` rows of one Python file from its syntax tree.
pub(crate) struct BindingUseItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    BindingUseItem<I> => ryo_language::BindingUse, file('f, PythonFile<'f, I>) readers(readers: WriteBindingFacts) |file, words, rows| {
        readers.binding_use_rows(|part| file.semantics(part), words, rows);
    }
}
