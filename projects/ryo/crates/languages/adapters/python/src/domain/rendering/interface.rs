//! The `rendering` concept's interface.

use super::types::{RenderRole, RenderedText};
use ruff_python_ast::ExprRef;
use ryo_language::{Flag, NameText};

/// The `rendering` concept interface.
pub(crate) trait Rendering {
    /// Whether an expression is stored to: of the six kinds with a load or store context, the stored one.
    #[must_use = "returns a value that should be used by the caller"]
    fn target(&self, expr: ExprRef<'_>) -> Flag;

    /// The text of `expr` embedded in `role`; none for a form whose embedding the tree does not prove.
    #[must_use = "returns a value that should be used by the caller"]
    fn render(
        &self,
        expr: ExprRef<'_>,
        role: RenderRole,
        source: NameText<'_>,
    ) -> Option<RenderedText>;
}
