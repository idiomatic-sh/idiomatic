//! The line index covers the original byte positions including trailing empty lines.
use super::schema::{FileCoordinates, SourceLineOffsets};
use ryo_language::NameText;

#[test]
fn line_offsets_use_original_source_bytes() {
    let file = FileCoordinates::from((NameText::from("sample"), b"".as_slice()));
    assert_eq!(file.file.0, "sample");
    assert!(file.starts.get().is_none());
    let offsets = SourceLineOffsets::from("é\r\nx\n".as_bytes());
    assert_eq!(offsets.0, [0, 4, 6]);
}
