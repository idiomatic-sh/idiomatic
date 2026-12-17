//! Parsed annotation expressions retain their host, context, and physical mapping.
use crate::domain::model_view::types::PythonFile;
use crate::domain::semantic_syntax::interface::{
    SemanticSyntaxProjectionServicePort as _, SemanticSyntaxServicePort,
};
use ryo_language::EmbeddedExpression;

/// Reads each enabled annotation expression once, from the native module root. It reads what completion adds, so it is
/// `expanded`: a request that wants it has the annotations expanded. Expanded elements hold no module, so it still reads once.
pub(super) struct EmbeddedExpressionItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-selected writer.
    writer: W,
}

impl<I, W> EmbeddedExpressionItem<I, W> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

// The engine fills `embedded-expression` from the walked file: every row of the file, once. The walk embeds the expression of a
// string only where the language reads the string as a type expression, so every segment it wrote is a row.
ryo_language::fills! {
    EmbeddedExpressionItem<I, W: SemanticSyntaxServicePort> => EmbeddedExpression, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            W::Projection::from((&owner.writer,&mut *rows)).embedded_rows(&file.syntax, &mut file.model.words.get_mut().fixed, words);
        }
}
