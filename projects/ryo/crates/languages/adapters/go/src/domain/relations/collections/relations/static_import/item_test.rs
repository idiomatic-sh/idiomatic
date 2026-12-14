//! Check `static_import` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::fixtures::reading::reading;
use ryo_language::StaticImport;

#[test]
fn succeeds() {
    for (source, expected) in [("package p\nimport \"fmt\"\n", 1), ("package p\n", 0)] {
        let summary = reading::<StaticImport>("item.go", source);
        check::<StaticImport>(&summary, expected);
    }
}
