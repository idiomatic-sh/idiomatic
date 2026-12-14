//! Check `defines` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::fixtures::reading::reading;
use ryo_language::Defines;

#[test]
fn succeeds() {
    for (source, expected) in [("package p\nvar a,b int\n", 2), ("package p\n", 0)] {
        let summary = reading::<Defines>("item.go", source);
        check::<Defines>(&summary, expected);
    }
}
