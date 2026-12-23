//! Renderer capabilities chosen by the language provider.

/// Marker `SyntaxRenderer` for languages that do not implement syntax rendering.
///
/// When a `FillersServicePort` implementation sets `type Renderer = NoSyntaxRenderer`, the `ProviderFactSource`
/// wrapper answers every render request uniformly with
/// `Ok(RenderOutcome::Unsupported(RenderReason::from(NoSyntaxRenderer)))`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoSyntaxRenderer;

/// Rendering capability of a syntax provider.
#[derive(Debug)]
pub enum SyntaxRendering<C> {
    /// No syntax renderer is registered.
    Unsupported,
    /// Callback for the provider's syntax model.
    Supported(C),
}
