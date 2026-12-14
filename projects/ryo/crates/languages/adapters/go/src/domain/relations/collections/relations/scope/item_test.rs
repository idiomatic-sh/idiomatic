//! Check `scope` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::fixtures::reading::reading;
use ryo_language::Scope;

#[test]
fn succeeds() {
    for (source, expected) in [("package p\nfunc f(){}\n", 2), ("package p\n", 1)] {
        let summary = reading::<Scope>("item.go", source);
        check::<Scope>(&summary, expected);
    }
}
