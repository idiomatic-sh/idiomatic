//! Check `assigns` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::fixtures::reading::reading;
use ryo_language::Assigns;

#[test]
fn succeeds() {
    for (source, expected) in [("package p\nvar a = \"s\"\n", 1), ("package p\n", 0)] {
        let summary = reading::<Assigns>("item.go", source);
        check::<Assigns>(&summary, expected);
    }
}
