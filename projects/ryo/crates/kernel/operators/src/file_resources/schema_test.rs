//! Capture path encoding borrows the retained allocation without a text conversion.
use super::types::CapturePath;
use ryo_symbols::lookup::types::TextBytes;
use std::ffi::OsStr;
#[cfg(unix)]
use std::os::unix::ffi::OsStrExt as _;
use std::path::Path;
use std::ptr;
use std::sync::Arc;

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

#[test]
fn capture_paths_preserve_native_spellings() {
    #[cfg(unix)]
    let (native, expected) = (
        OsStr::from_bytes(b"dir/\xfffile"),
        b"dir/\xfffile".as_slice(),
    );
    #[cfg(not(unix))]
    let (native, expected) = (OsStr::new("dir/café"), "dir/café".as_bytes());
    let retained = CapturePath::from(Arc::<Path>::from(Path::new(native)));
    assert_eq!(<&[u8]>::from(TextBytes::from(&retained)), expected);
}
