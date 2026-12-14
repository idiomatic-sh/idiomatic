//! Private render contract selected once from `--format`.

use crate::output::progress::ProgressShown;
use crate::output::render::types::Document;

/// An answer a command prints: its text, and its JSON, which the command's own `schemas.rs` writes,
/// the one place its shape is encoded.
pub(crate) trait Encoded: std::fmt::Display {
    /// Writes the answer's compact JSON to `to`.
    ///
    /// # Errors
    ///
    /// When `to` refuses the bytes, or the answer holds a value JSON cannot write.
    fn json(&self, to: &mut impl std::io::Write) -> std::io::Result<()>;
}

/// How a command prints; one adapter per format (terminal, JSON, Markdown, quiet), picked once at
/// composition so no other code matches on the format.
pub(crate) trait Render: Send + Sync {
    /// Select the writer for one answer. Quiet mode records suppression and requests no payload.
    fn answer_writer<A>(&self) -> Option<impl FnOnce(&A) -> std::io::Result<()>>
    where
        A: Encoded;

    /// Opens the output stream, runs `body`, closes the stream, and waits for any pager to exit.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if spawning or waiting on the pager fails.
    fn write_with(
        &self,
        body: impl FnOnce(crate::output::render::types::Stream),
    ) -> std::io::Result<()>;

    /// Whether the progress line is drawn, and the slot it is drawn into.
    fn progress_shown(&self) -> ProgressShown;

    /// How an answer reaches stdout: [`Document::Whole`] for JSON, [`Document::Lines`] otherwise.
    fn document(&self) -> Document;

    /// Takes the progress line down so an answer or error starts on a clean line.
    fn settle(&self);
}

/// Encode a completed query using the framing and cell codec selected at composition.
pub(crate) trait ReportWriter {
    /// Framing required by this encoder.
    fn document(&self) -> Document;

    /// Encode a report into the prepared stream and flush it.
    ///
    /// # Errors
    ///
    /// Propagates encoding, writing and flushing failures.
    fn write_report(
        &self,
        report: &ryo_query::RunReport,
        stream: impl std::io::Write,
    ) -> std::io::Result<()>;
}

/// Only the cell interpretation needed when printing a query result.
pub(crate) trait CellDisplay {
    /// Return the file-local position used in a qualified node identity.
    fn node_position(&self, node: ryo_relations::NodeId) -> ryo_table::Position;
    /// Distinguish a missing span from a range in the input file.
    fn location(&self, span: ryo_table::ByteSpan) -> ryo_relations::Locatedness;
}

impl<C: ryo_relations::Cells> CellDisplay for C {
    fn node_position(&self, node: ryo_relations::NodeId) -> ryo_table::Position {
        ryo_relations::Cells::node_position(self, node)
    }

    fn location(&self, span: ryo_table::ByteSpan) -> ryo_relations::Locatedness {
        ryo_relations::Cells::location(self, span)
    }
}
