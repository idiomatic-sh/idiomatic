//! Check `string_literal` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::fixtures::reading::reading;
use ryo_language::StringLiteral;

#[test]
fn succeeds() {
    for (source, expected) in [("package p\nvar a = \"s\"\n", 1), ("package p\n", 0)] {
        let summary = reading::<StringLiteral>("item.go", source);
        check::<StringLiteral>(&summary, expected);
    }
}
