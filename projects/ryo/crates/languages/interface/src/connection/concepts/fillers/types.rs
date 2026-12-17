//! Renderer capabilities chosen by the language provider.
/// Marker `SyntaxRenderer` for languages that do not implement syntax rendering.
///
/// When a `FillersServicePort` implementation sets `type Renderer = NoSyntaxRenderer`, the `ProviderFactSource`
/// wrapper answers every render request uniformly with
/// `Ok(RenderOutcome::Unsupported(RenderReason::from(UNRENDERED_LANGUAGE_REASON)))`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoSyntaxRenderer;
