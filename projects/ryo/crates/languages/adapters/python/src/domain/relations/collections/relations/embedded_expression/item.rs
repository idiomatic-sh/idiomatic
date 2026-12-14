//! Parsed annotation expressions retain their host, context, and physical mapping.
use crate::domain::semantic_syntax::interface::{SemanticSyntax as _, WriteSemanticSyntax as _};
use crate::domain::semantic_syntax::service::SemanticSyntaxService;
use crate::types::IndexedFile;

/// Reads each enabled annotation expression once, from the native module root. It reads what completion adds, so it is
/// `expanded`: a request that wants it has the annotations expanded. Expanded elements hold no module, so it still reads once.
pub(crate) struct EmbeddedExpressionItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> EmbeddedExpressionItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `embedded-expression` from the walked file: every row of the file, once. The walk embeds the expression of a
// string only where the language reads the string as a type expression, so every segment it wrote is a row.
ryo_language::fills! {
    EmbeddedExpressionItem<I> => ryo_language::EmbeddedExpression, file<'f>(IndexedFile<'f, I>) |file, words, rows, kit| {
        SemanticSyntaxService.writer(kit).embedded_rows(&file.syntax, &mut file.model.words.get_mut().fixed, words, rows);
    }
}
