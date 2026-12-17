//! Renderer capabilities chosen by the language provider.
use super::interface::FillersServicePort;
use crate::connection::errors::WalkError;
use ryo_operators::render_rows::types::{RenderOutcome, RenderRequest};
use ryo_symbols::intern::types::Dictionary;
/// Static syntax renderer implemented only by languages that support `render-syntax`.
///
/// Non-rendering languages set `type Renderer = NoSyntaxRenderer` on [`FillersServicePort`], so the
/// `ProviderFactSource` wrapper enforces a single uniform `RenderOutcome::Unsupported` response without
/// per-adapter boilerplate or `NotApplicable`/`Unsupported` drift.
pub trait SyntaxRenderer<W: FillersServicePort + ?Sized>: Send + Sync {
    /// Provider method, when this worker implements syntax rendering.
    const RENDER: Option<SyntaxWriter<W>>;
}

/// Render a single node using the worker's configured readers.
pub type SyntaxWriter<W> = fn(
    &W,
    &mut <W as FillersServicePort>::File<'_>,
    RenderRequest<'_>,
    &mut Dictionary,
) -> Result<RenderOutcome, WalkError>;

/// Marker [`SyntaxRenderer`] for languages that do not implement syntax rendering.
///
/// When a [`FillersServicePort`] implementation sets `type Renderer = NoSyntaxRenderer`, the `ProviderFactSource`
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
