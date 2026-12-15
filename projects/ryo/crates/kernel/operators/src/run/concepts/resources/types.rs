//! Captured file paths, borrowed bytes and renderer arguments.
use crate::operator_catalog::errors::{RenderContext, RenderReason};
use ::std::path::Path;
use ::std::sync::Arc;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::types::Position;

/// Shared path against which captures are matched.
#[derive(Clone, Debug)]
pub struct CapturePath(PathStorage);
/// Shared native path supplied by the caller for the duration of a capture.
#[derive(Clone, Debug)]
pub(super) struct PathStorage(pub Arc<Path>);
impl From<PathStorage> for CapturePath {
    fn from(value: PathStorage) -> Self {
        Self(value)
    }
}
impl AsRef<PathStorage> for CapturePath {
    fn as_ref(&self) -> &PathStorage {
        &self.0
    }
}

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

/// The bytes of the open file.
#[derive(Clone, Copy, Debug)]
pub struct OpenFileBytes<'a>(&'a [u8]);
impl<'a> From<&'a [u8]> for OpenFileBytes<'a> {
    fn from(value: &'a [u8]) -> Self {
        Self(value)
    }
}
impl<'a> From<OpenFileBytes<'a>> for &'a [u8] {
    fn from(value: OpenFileBytes<'a>) -> Self {
        value.0
    }
}

/// One node and the syntax context for rendering it.
#[derive(Debug)]
pub struct RenderRequest<'a> {
    /// Element position in the current tree.
    pub node: Position,
    /// Syntax rendering context.
    pub context: &'a RenderContext,
}
