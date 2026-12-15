//! One syntax batch request and its outcome.
use crate::operator_catalog::errors::{RenderContext, RenderReason};
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::types::Position;

/// Outcome for one syntax rendering request.
/// Rendered identifiers compare by slot in the same dictionary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderOutcome {
    /// This node does not render in this context.
    NotApplicable,
    /// ID of the rendered spelling.
    Rendered(TextId),
    /// The renderer rejected this context.
    Unsupported(RenderReason),
}

/// One node and the syntax context for rendering it.
#[derive(Debug)]
pub struct RenderRequest<'a> {
    /// Element position in the current tree.
    pub node: Position,
    /// Syntax rendering context.
    pub context: &'a RenderContext,
}
