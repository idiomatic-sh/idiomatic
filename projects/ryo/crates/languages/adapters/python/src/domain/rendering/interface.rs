//! The `rendering` concept's interface.

use super::types::{RenderRole, RenderedText};
use crate::domain::node_projection::types::SyntaxFile;
use ruff_python_ast::ExprRef;
use ryo_language::{Dictionary, Flag, Instruments, NameText, RenderOutcome, RenderRequest};

/// The `rendering` concept interface.
pub(crate) trait Rendering {
    /// Worker owning both the syntax tree and the output dictionary.
    type Instruments: Instruments;

    /// Interpret the requested syntax role and intern a supported rendering.
    #[must_use = "return the rendering to the caller"]
    fn render_file(
        &self,
        syntax: &SyntaxFile<'_, Self::Instruments>,
        request: &RenderRequest<'_>,
        words: &mut Dictionary<Self::Instruments>,
    ) -> RenderOutcome;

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
