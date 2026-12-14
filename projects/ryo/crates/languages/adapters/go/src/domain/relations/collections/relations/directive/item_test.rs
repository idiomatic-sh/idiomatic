//! Check `directive` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::fixtures::reading::reading;
use ryo_language::Directive;

#[test]
fn succeeds() {
    for (source, expected) in [("//go:build linux\n\npackage p\n", 1), ("package p\n", 0)] {
        let summary = reading::<Directive>("item.go", source);
        check::<Directive>(&summary, expected);
    }
}
