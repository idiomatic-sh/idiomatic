//! The `call_argument` relation of the language: each argument of a call, by its place among the arguments as they are written.

use crate::domain::name_facts::interface::{NameFacts as _, WriteNameFacts as _};
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::relations::types::PythonFile;

/// Reads the `call-argument` rows of one Python file from its syntax tree.
pub(crate) struct CallArgumentItem<I>(core::marker::PhantomData<I>);

// The engine fills `call-argument` from the walked file: every row of the file, once.
ryo_language::fills! {
    CallArgumentItem<I> => ryo_language::CallArgument, file('f, PythonFile<'f, I>) |file, words, rows, kit| {
        NameFactsService.writer(kit).call_argument_rows(&file.syntax, words, rows);
    }
}
