//! Check `static_call` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::fixtures::reading::reading;
use ryo_language::StaticCall;

#[test]
fn succeeds() {
    for (source, expected) in [("package p\nfunc f(){ g() }\n", 1), ("package p\n", 0)] {
        let summary = reading::<StaticCall>("item.go", source);
        check::<StaticCall>(&summary, expected);
    }
}
