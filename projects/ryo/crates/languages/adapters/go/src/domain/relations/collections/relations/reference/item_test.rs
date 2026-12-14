//! Check `reference` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::fixtures::reading::reading;
use ryo_language::Reference;

#[test]
fn succeeds() {
    for (source, expected) in [("package p\nfunc f(){ g() }\n", 1), ("package p\n", 0)] {
        let summary = reading::<Reference>("item.go", source);
        check::<Reference>(&summary, expected);
    }
}
