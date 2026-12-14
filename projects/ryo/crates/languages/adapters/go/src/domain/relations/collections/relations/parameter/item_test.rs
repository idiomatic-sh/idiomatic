//! Check `parameter` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::fixtures::reading::reading;
use ryo_language::Parameter;

#[test]
fn succeeds() {
    for (source, expected) in [("package p\nfunc f(a,b int){}\n", 2), ("package p\n", 0)] {
        let summary = reading::<Parameter>("item.go", source);
        check::<Parameter>(&summary, expected);
    }
}
