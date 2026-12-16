//! Verify worker resource wrapper conversions.
use crate::file_resources::types::CapturePath;
use crate::file_resources::types::OpenFileBytes;
use ryo_symbols::lookup::types::TextBytes;
use std::{path::Path, sync::Arc};

#[test]
fn round_trips_open_bytes_and_capture_path() {
    let bytes = OpenFileBytes::from(b"hi".as_slice());
    assert_eq!(<&[u8]>::from(bytes), b"hi");
    let path = CapturePath::from(Arc::<Path>::from(Path::new("a/b")));
    assert_eq!(<&[u8]>::from(TextBytes::from(&path)), b"a/b");
}
