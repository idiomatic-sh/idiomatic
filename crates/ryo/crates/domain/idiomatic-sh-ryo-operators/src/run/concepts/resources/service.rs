//! Retain and borrow the native path supplied to a capture.

/// Retain the caller's path allocation across capture operations.
///
/// Consumers borrow native bytes from the handle. Its shared allocation stays opaque.
///
/// ```compile_fail,E0277
/// use std::{path::Path, sync::Arc};
/// let original = Arc::<Path>::from(Path::new("source"));
/// let captured = ryo_operators::run::service::capture_path(original);
/// let _: Arc<Path> = captured.into();
/// ```
///
/// The handle exposes its bytes through the capture service.
///
/// ```compile_fail,E0277
/// use std::{ops::Deref, path::Path, sync::Arc};
/// fn pointer<T: Deref<Target = Arc<Path>>>() {}
/// pointer::<ryo_operators::CapturePath>();
/// ```
///
/// ```compile_fail,E0277
/// use std::{path::Path, sync::Arc};
/// fn shared<T: AsRef<Arc<Path>>>() {}
/// shared::<ryo_operators::CapturePath>();
/// ```
#[must_use = "the returned path owns the storage used by future captures"]
pub fn capture_path(path: ::std::sync::Arc<::std::path::Path>) -> super::types::CapturePath {
    super::types::CapturePath::from(super::types::PathStorage(path))
}
/// Borrow the native encoded path spelling without making a second path buffer.
#[must_use = "the borrowed bytes are the path representation"]
pub fn bytes(path: &super::types::CapturePath) -> ryo_symbols::TextBytes<'_> {
    path.as_ref().0.as_os_str().as_encoded_bytes().into()
}
