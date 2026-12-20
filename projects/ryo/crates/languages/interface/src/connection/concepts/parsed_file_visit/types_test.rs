//! Debugging a visit identifies the request without exposing source or model contents.
use super::types::ParsedFile;
use crate::author::types::{ByteSlice, SourcePath};
use crate::connection::types::{FieldRequest, FillDemand, WalkRequest};
use instrumentation::Off;
use ryo_relations::cells::types::FileId;
use ryo_tree::trees::interface::TreesServicePort as _;

#[test]
fn parsed_file_debug_identifies_the_request_without_dumping_the_model() {
    let tree = crate::author::types_test::fixture_trees::new(Off).empty();
    let mut model = String::from("private model");
    let payload = ParsedFile {
        tree: tree.as_ref(),
        request: WalkRequest {
            source: ByteSlice::from(&b"private source"[..]),
            file: FileId::from(3_u32),
            path: SourcePath::from("a.src"),
            fields: FieldRequest::Unwanted,
            fills: FillDemand::Unwanted,
        },
        model: &mut model,
    };
    let text = format!("{payload:?}");
    assert!(text.contains("ParsedFile"), "Debug output names ParsedFile");
    assert!(text.contains("a.src"), "Debug output includes path");
    assert!(!text.contains("private"), "source and model stay private");
}
