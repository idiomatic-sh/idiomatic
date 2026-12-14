//! CSS node categories and ownership across nested component values.

use super::types::StringWriter;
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

impl<I: Instruments> StringWriter<I> {
    /// Measure traversal and emission together, skipping undecodable candidates.
    pub(in crate::domain) fn emit_owned_string_rows(
        &self,
        candidates: impl Iterator<Item = Option<StringLiteralRow>>,
        rows: &mut impl Rows<StringLiteralRow>,
    ) {
        let _span = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(emit_owned_string_rows)
        )));
        for row in candidates.flatten() {
            rows.write(row);
        }
    }
}
