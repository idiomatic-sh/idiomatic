//! Source and argument passes share one live projection.
use super::types::{Frame, MacroArgument};
use crate::domain::syntax::types::OpaqueMacros;
use std::collections::VecDeque;
pub(super) mod arguments;
pub(super) mod writer;

/// Visit-local parser borrows and pending macro roots in discovery order.
pub(super) struct RustPassesReader<'a, I, Tree, D> {
    /// Worker recorder.
    pub(super) instruments: &'a I,
    /// Writer supplied by the caller.
    pub(super) writer: &'a mut Tree,
    /// Numeric formatting policy.
    pub(super) decoded: &'a D,
    /// Macros whose arguments are data.
    pub(super) opaque: OpaqueMacros<'static>,
    /// Reusable traversal stack.
    pub(super) stack: Vec<Frame>,
    /// Live argument roots awaiting their own segment.
    pub(super) pending: VecDeque<MacroArgument>,
}
