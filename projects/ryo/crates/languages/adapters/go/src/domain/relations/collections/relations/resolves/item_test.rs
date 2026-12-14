//! Check `resolves` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::fixtures::reading::reading;
use ryo_language::Resolves;

#[test]
fn succeeds() {
    for (source, expected) in [("package p\ntype T int\nvar x T\n", 1), ("package p\n", 0)] {
        let summary = reading::<Resolves>("item.go", source);
        check::<Resolves>(&summary, expected);
    }
}
