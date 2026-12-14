//! Check `inherits` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::fixtures::reading::reading;
use ryo_language::Inherits;

#[test]
fn succeeds() {
    for (source, expected) in [("package p\ntype S struct { T }\n", 1), ("package p\n", 0)] {
        let summary = reading::<Inherits>("item.go", source);
        check::<Inherits>(&summary, expected);
    }
}
