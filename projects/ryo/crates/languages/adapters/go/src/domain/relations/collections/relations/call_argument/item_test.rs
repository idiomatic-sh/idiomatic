//! Check `call_argument` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::fixtures::reading::reading;
use ryo_language::CallArgument;

#[test]
fn succeeds() {
    for (source, expected) in [("package p\nfunc f(){ g(1,2) }\n", 2), ("package p\n", 0)] {
        let summary = reading::<CallArgument>("item.go", source);
        check::<CallArgument>(&summary, expected);
    }
}
