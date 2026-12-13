//! Retained diagnostic buffer operations.
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use ryo_relations::ReportText;
use ryo_table::{Count, Offset};
use ryo_tree::{Diagnostic, DiagnosticMetadata};

/// Column operations on the parser's retained per-file diagnostic buffer.
pub(crate) trait RetainedDiagnostics {
    /// Empties recorded diagnostics and shrinks oversized buffers back to soft caps.
    fn clear(&mut self);

    /// Records one diagnostic with its producer stage, stable code, and tree impact.
    fn record(
        &mut self,
        metadata: DiagnosticMetadata,
        message: ReportText<'_>,
        start: Offset,
        end: Offset,
    );

    /// Iterates over every recorded diagnostic in insertion order.
    fn listed(&self) -> impl Iterator<Item = Diagnostic<'_>>;

    /// Whether any recorded diagnostic indicates missing or recovered syntax.
    #[must_use = "discarding syntax completeness drops the diagnostic verdict"]
    fn incomplete_syntax(&self) -> SyntaxCompleteness;

    /// Whether lexical facts may be incomplete because tokenization stopped early.
    #[cfg(test)]
    #[must_use = "discarding lexical completeness drops the tokenization verdict"]
    fn incomplete_lexical_stream(&self) -> SyntaxCompleteness;

    /// Number of diagnostics recorded for the current file.
    #[must_use = "discarding the diagnostic count drops the recorded total"]
    fn count(&self) -> Count;
}
