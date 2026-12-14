//! Check `function` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::fixtures::reading::reading;
use ryo_language::Function;

#[test]
fn succeeds() {
    for (source, expected) in [("package p\nfunc f(){}\n", 1), ("package p\n", 0)] {
        let summary = reading::<Function>("item.go", source);
        check::<Function>(&summary, expected);
    }
}
