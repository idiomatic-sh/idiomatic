//! CSS node classification and ownership.

use super::types::{Category, Node};
use crate::domain::file_view::types::Syntax;
use ryo_language::{Instruments, NameText, Position};

/// Classify CSS nodes and read the owners of selected occurrences.
pub(crate) trait Nodes {
    /// The standard's category of a CSS node.
    fn category(&self, node: Node) -> Category;

    /// Nearest enclosing rule, declaration, or stylesheet.
    fn owner(&self, syntax: &Syntax<'_, impl Instruments>, at: Position) -> Position;

    /// Visit each decoded string with its enclosing owner in source order.
    fn emit_owned_string_rows<'a>(
        &self,
        syntax: &Syntax<'a, impl Instruments>,
        emit: impl FnMut(Position, Position, NameText<'a>),
    );
}
