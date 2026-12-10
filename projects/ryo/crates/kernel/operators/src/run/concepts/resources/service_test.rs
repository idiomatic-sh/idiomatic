//! Verify capture path wrapping and native byte borrowing.
use super::service::{bytes, capture_path};
use std::{path::Path, sync::Arc};

#[test]
fn preserves_native_capture_path_bytes() {
    let path = capture_path(Arc::from(Path::new("dir/file")));
    assert_eq!(<&[u8]>::from(bytes(&path)), b"dir/file");
}
