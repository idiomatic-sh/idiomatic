//! Read decoded literal elements from f-strings.

use crate::domain::literal_facts::interface::{LiteralFacts as _, WriteLiteralFacts as _};
use crate::domain::literal_facts::service::LiteralFactsService;
use crate::domain::relations::types::PythonFile;

/// The optional decoded f-string literal reader.
pub(crate) struct InterpolatedStringLiteralItem<I>(core::marker::PhantomData<I>);

// The engine fills `interpolated-string-literal` from the walked file: every row of the file, once.
ryo_language::fills! {
    InterpolatedStringLiteralItem<I> => ryo_language::InterpolatedStringLiteral, file('f, PythonFile<'f, I>) |file, words, rows, kit| {
        LiteralFactsService.writer(kit).interpolated_string_literal_rows(&file.syntax, words, rows);
    }
}
