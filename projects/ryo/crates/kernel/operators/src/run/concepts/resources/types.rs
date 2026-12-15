//! Captured file paths, borrowed bytes and renderer arguments.
use crate::operator_catalog::errors::{RenderContext, RenderReason};
use ::std::path::Path;
use ::std::sync::Arc;
use ryo_symbols::lookup::types::{TextBytes, TextId};
use ryo_table::table::types::Position;

/// Retain the caller's path allocation across capture operations.
///
/// Consumers borrow native bytes from the handle. Its shared allocation stays opaque.
///
/// ```compile_fail,E0277
/// use std::{path::Path, sync::Arc};
/// let original = Arc::<Path>::from(Path::new("source"));
/// let captured = ryo_operators::run::types::CapturePath::from(original);
/// let _: Arc<Path> = captured.into();
/// ```
///
/// Borrowed text is available through conversion. The handle cannot be dereferenced as a path.
///
/// ```compile_fail,E0277
/// use std::{ops::Deref, path::Path, sync::Arc};
/// fn pointer<T: Deref<Target = Arc<Path>>>() {}
/// pointer::<ryo_operators::run::types::CapturePath>();
/// ```
///
/// ```compile_fail,E0277
/// use std::{path::Path, sync::Arc};
/// fn shared<T: AsRef<Arc<Path>>>() {}
/// shared::<ryo_operators::run::types::CapturePath>();
/// ```
#[derive(Clone, Debug)]
pub struct CapturePath(Arc<Path>);
impl From<Arc<Path>> for CapturePath {
    fn from(value: Arc<Path>) -> Self {
        Self(value)
    }
}
impl<'a> From<&'a CapturePath> for TextBytes<'a> {
    fn from(value: &'a CapturePath) -> Self {
        value.0.as_os_str().as_encoded_bytes().into()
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
