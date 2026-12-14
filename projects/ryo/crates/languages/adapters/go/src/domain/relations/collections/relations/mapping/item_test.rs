//! Check `mapping` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::fixtures::reading::reading;
use ryo_language::Mapping;

#[test]
fn succeeds() {
    for (source, expected) in [
        ("module m\nrequire (\n example.com/x v1.0.0\n)\n", 2),
        ("module m\n", 1),
    ] {
        let summary = reading::<Mapping>("go.mod", source);
        check::<Mapping>(&summary, expected);
    }
}
