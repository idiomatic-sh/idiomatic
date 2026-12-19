//! The `rendering` concept's interface.

use super::types::{RenderRole, RenderedText};
use crate::domain::node::types::SyntaxFile;
use ruff_python_ast::ExprRef;
use ryo_language::Dictionary;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::RenderOutcome;
use ryo_language::RenderRequest;

/// The `rendering` concept interface.
pub(crate) trait RenderingServicePort {
    /// Worker owning both the syntax tree and the output dictionary.
    type Instruments: Instruments;

    /// Interpret the requested syntax role and intern a supported rendering.
    #[must_use = "return the rendering to the caller"]
    fn render_file(
        &self,
        syntax: &SyntaxFile<'_>,
        request: &RenderRequest<'_>,
        words: &mut Dictionary,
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
