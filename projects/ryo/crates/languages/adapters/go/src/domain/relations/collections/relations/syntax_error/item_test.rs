//! Check `syntax_error` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::fixtures::reading::reading;
use ryo_language::SyntaxError;

#[test]
fn succeeds() {
    for (source, expected) in [("package p\nfunc (\n", 1), ("package p\n", 0)] {
        let summary = reading::<SyntaxError>("item.go", source);
        check::<SyntaxError>(&summary, expected);
    }
}
