//! Check `source_location` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::fixtures::reading::reading;
use ryo_language::SourceLocation;

#[test]
fn succeeds() {
    // File, package keyword, space, identifier node and token, plus the optional newline.
    for (source, expected) in [("package p\n", 6), ("package p", 5)] {
        let summary = reading::<SourceLocation>("item.go", source);
        check::<SourceLocation>(&summary, expected);
    }
}
