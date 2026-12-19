//! The `string_literal` relation of the language: a string literal with its escapes read, in its place; one in the arguments of a
//! standard macro whose arguments are expressions is read there too, and so is a string written on its own in an attribute's
//! arguments, a `cfg` predicate or an ABI. The file a `#[path = "…"]` names is an import specifier.
use crate::domain::file_view::types::FileParts;
use crate::domain::string_literals::interface::StringLiteralsServicePort;

use ryo_language::StringLiteral;

/// The reader implementing the `string_literal` relation's rows.
pub(super) struct StringLiteralItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> StringLiteralItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

ryo_language::fills! {
    StringLiteralItem<I, W: StringLiteralsServicePort> => StringLiteral,
    file<'f>(FileParts<'f>) |file, words, rows, _kit, owner| {
        for row in owner.writer.string_literal_rows(file,words) { rows.write(row); }

    }
}
