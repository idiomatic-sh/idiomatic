//! Verify worker resource wrapper conversions.
use crate::file_resources::types::CapturePath;
use crate::file_resources::types::OpenFileBytes;
use ryo_symbols::lookup::types::TextBytes;
use std::ptr;
use std::{path::Path, sync::Arc};

#[test]
fn round_trips_open_bytes_and_capture_path() {
    let bytes = OpenFileBytes::from(b"hi".as_slice());
    assert_eq!(<&[u8]>::from(bytes), b"hi");
    let path = CapturePath::from(Arc::<Path>::from(Path::new("a/b")));
    assert_eq!(<&[u8]>::from(TextBytes::from(&path)), b"a/b");
}

#[test]
fn preserves_native_capture_path_bytes() {
    let supplied: Arc<Path> = Arc::from(Path::new("dir/file"));
    let handle = Arc::downgrade(&supplied);
    let path = CapturePath::from(supplied);
    assert_eq!(handle.strong_count(), 1);
    let retained = handle
        .upgrade()
        .expect("capture retains the supplied allocation");
    let actual = <&[u8]>::from(TextBytes::from(&path));
    assert_eq!(actual, b"dir/file");
    assert!(ptr::eq(actual, retained.as_os_str().as_encoded_bytes()));
    drop(path);
    assert_eq!(handle.strong_count(), 1);
    drop(retained);
    assert_eq!(handle.strong_count(), 0);
}
