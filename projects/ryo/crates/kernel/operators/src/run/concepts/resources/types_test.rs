//! Verify worker resource wrapper conversions.
use super::types::{CapturePath, OpenFileBytes, PathStorage};
use std::{path::Path, sync::Arc};

#[test]
fn round_trips_open_bytes_and_capture_path() {
    let bytes = OpenFileBytes::from(b"hi".as_slice());
    assert_eq!(<&[u8]>::from(bytes), b"hi");
    let path = CapturePath::from(PathStorage(Arc::from(Path::new("a/b"))));
    assert_eq!(path.as_ref().0.as_ref(), Path::new("a/b"));
}
