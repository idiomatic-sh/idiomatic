//! Retained and borrowed file contents.
use ryo_symbols::lookup::types::TextBytes;
use std::path::Path;
use std::sync::Arc;

/// Retain the caller's path allocation across capture operations.
///
/// Consumers borrow native bytes from the handle. Its shared allocation stays opaque.
///
/// ```compile_fail,E0277
/// use std::{path::Path, sync::Arc};
/// let original = Arc::<Path>::from(Path::new("source"));
/// let captured = ryo_operators::file_resources::types::CapturePath::from(original);
/// let _: Arc<Path> = captured.into();
/// ```
///
/// Borrowed text is available through conversion. The handle cannot be dereferenced as a path.
///
/// ```compile_fail,E0277
/// use std::{ops::Deref, path::Path, sync::Arc};
/// fn pointer<T: Deref<Target = Arc<Path>>>() {}
/// pointer::<ryo_operators::file_resources::types::CapturePath>();
/// ```
///
/// ```compile_fail,E0277
/// use std::{path::Path, sync::Arc};
/// fn shared<T: AsRef<Arc<Path>>>() {}
/// shared::<ryo_operators::file_resources::types::CapturePath>();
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
