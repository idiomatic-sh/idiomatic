//! CSS node categories and ownership across nested component values.

use super::types::{Category, Node};
use ryo_language::{Instruments, PointName, Rows, StringLiteralRow};

/// The standard's category of `node`: a rule, a declaration, a component value, or the stylesheet.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) const fn category(node: Node) -> Category {
    match node {
        Node::Stylesheet => Category::Stylesheet,
        Node::QualifiedRule | Node::AtRule => Category::Rule,
        Node::Declaration => Category::Declaration,
        Node::Function | Node::SimpleBlock => Category::ComponentValue,
    }
}

/// Executes one streamed batch with the enclosing worker's recorder.
pub(crate) struct StringBatch<'a, I, C, R> {
    /// Worker recorder for this batch.
    instruments: &'a I,
    /// Decoded candidates in syntax order.
    candidates: C,
    /// Destination for complete rows.
    rows: &'a mut R,
}

impl<'a, I: Instruments, C: Iterator<Item = Option<StringLiteralRow>>, R: Rows<StringLiteralRow>>
    StringBatch<'a, I, C, R>
{
    /// Bind the row stream to the selected recorder and output.
    pub(crate) const fn new(instruments: &'a I, candidates: C, rows: &'a mut R) -> Self {
        Self {
            instruments,
            candidates,
            rows,
        }
    }

    /// Measure traversal and emission together, skipping undecodable candidates.
    pub(crate) fn emit_owned_string_rows(self) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            "::emit_owned_string_rows"
        )));
        for row in self.candidates.flatten() {
            self.rows.write(row);
        }
        self.instruments.leave(mark, &[]);
    }
}
