//! Renderer capabilities chosen by the language provider.
use crate::connection::constants::UNRENDERED_LANGUAGE_REASON;
use ryo_operators::operator_catalog::errors::RenderReason;

/// Marker `SyntaxRenderer` for languages that do not implement syntax rendering.
///
/// When a `FillersServicePort` implementation sets `type Renderer = NoSyntaxRenderer`, the `ProviderFactSource`
/// wrapper answers every render request uniformly with
/// `Ok(RenderOutcome::Unsupported(RenderReason::from(NoSyntaxRenderer)))`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoSyntaxRenderer;

impl From<NoSyntaxRenderer> for RenderReason {
    fn from(_: NoSyntaxRenderer) -> Self {
        Self::from(UNRENDERED_LANGUAGE_REASON)
    }
}
