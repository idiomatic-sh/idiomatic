//! Check `entry` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::fixtures::reading::reading;
use ryo_language::Entry;

#[test]
fn succeeds() {
    for (source, expected) in [
        ("module m\nrequire example.com/x v1.0.0\n", 1),
        ("module m\n", 0),
    ] {
        let summary = reading::<Entry>("go.mod", source);
        check::<Entry>(&summary, expected);
    }
}
