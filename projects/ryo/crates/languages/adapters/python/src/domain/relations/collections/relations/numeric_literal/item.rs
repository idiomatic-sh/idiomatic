//! Read only demanded numeric occurrences, preserving partiality and real source IDs.

use crate::domain::numeric_literals::interface::{NumericLiterals as _, WriteNumericLiterals as _};
use crate::domain::numeric_literals::service::NumericLiteralsService;
use crate::domain::relations::types::PythonFile;

/// Optional numeric literal reader; no projection runs until this relation is requested.
pub(crate) struct NumericLiteralItem<I>(core::marker::PhantomData<I>);

// The engine fills `numeric-literal` from the walked file: every row of the file, once.
ryo_language::fills! {
    NumericLiteralItem<I> => ryo_language::NumericLiteral, file('f, PythonFile<'f, I>) |file, words, rows, kit| {
        NumericLiteralsService.writer(kit).numeric_literal_rows(&file.syntax, &mut file.model.words.get_mut().fixed, &mut file.buffers.text, words, rows);
    }
}
