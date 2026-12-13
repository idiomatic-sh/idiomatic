//! Parsed annotation expressions retain their host, context, and physical mapping.
use crate::domain::relations::types::PythonFile;
use crate::domain::semantic_syntax::interface::WriteSemanticSyntax as _;

/// Reads each enabled annotation expression once, from the native module root. It reads what completion adds, so it is
/// `expanded`: a request that wants it has the annotations expanded. Expanded elements hold no module, so it still reads once.
pub(crate) struct EmbeddedExpressionItem<I>(core::marker::PhantomData<I>);

// The engine fills `embedded-expression` from the walked file: every row of the file, once. The walk embeds the expression of a
// string only where the language reads the string as a type expression, so every segment it wrote is a row.
ryo_language::fills! {
    EmbeddedExpressionItem<I> => ryo_language::EmbeddedExpression, file('f, PythonFile<'f, I>) readers(readers: crate::domain::keyed_rows::interface::ReadEmbedded) |file, words, rows| {
        readers.embedded().embedded_rows(&file.syntax, &mut file.model.words.get_mut().fixed, words, rows);
    }
}
