//! CSS node categories and ownership across nested component values.
use super::interface::NodesServicePort;
use super::types::{Category, Node, StringRowCandidate};
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::StringLiteralRow;

/// A worker's CSS nodes vocabulary.
#[derive(Clone)]
pub(super) struct NodesService<I> {
    /// Recorder shared with the parser and target readers.
    instruments: I,
}
impl<I: Instruments> NodesService<I> {
    /// Retain the worker recorder.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> NodesServicePort for NodesService<I> {
    fn category(&self, node: Node) -> Category {
        match node {
            Node::Stylesheet => Category::Stylesheet,
            Node::QualifiedRule | Node::AtRule => Category::Rule,
            Node::Declaration => Category::Declaration,
            Node::Function | Node::SimpleBlock => Category::ComponentValue,
        }
    }

    fn emit_owned_string_rows(
        &self,
        candidates: impl Iterator<Item = StringRowCandidate>,
    ) -> impl Iterator<Item = StringLiteralRow> {
        let point = PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(emit_owned_string_rows)
        ));
        let rows = candidates.filter_map(|candidate| match candidate {
            StringRowCandidate::Row(row) => Some(row),
            StringRowCandidate::Skip => None,
        });
        self.instruments.measure_pulls(point, rows)
    }
}
