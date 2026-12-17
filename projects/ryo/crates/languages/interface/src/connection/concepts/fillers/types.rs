//! Renderer capabilities chosen by the language provider.
/// Static syntax renderer implemented only by languages that support `render-syntax`.
///
/// Non-rendering languages set `type Renderer = NoSyntaxRenderer` on `FillersServicePort`, so the
/// `ProviderFactSource` wrapper enforces a single uniform `RenderOutcome::Unsupported` response without
/// per-adapter boilerplate or `NotApplicable`/`Unsupported` drift.
pub trait SyntaxRenderer<W: ?Sized>: Send + Sync {
    /// Renderer chosen for this provider’s model.
    type Callback;
    /// Provider method, when this worker implements syntax rendering.
    const RENDER: Option<Self::Callback>;
}

/// Marker [`SyntaxRenderer`] for languages that do not implement syntax rendering.
///
/// When a `FillersServicePort` implementation sets `type Renderer = NoSyntaxRenderer`, the `ProviderFactSource`
/// wrapper answers every render request uniformly with
/// `Ok(RenderOutcome::Unsupported(RenderReason::from(UNRENDERED_LANGUAGE_REASON)))`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoSyntaxRenderer;

/// Bind a provider's concrete row destination without erasing the reader or the row type.
pub trait FillBindingFactory {
    /// Reader holding both the shared provider and the borrowed destination.
    type Reader<'a, Out>: From<(&'a Self, &'a mut Out)>
    where
        Self: 'a,
        Out: 'a;
}
