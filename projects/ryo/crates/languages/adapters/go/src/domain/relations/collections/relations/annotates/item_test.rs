//! Check `annotates` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::fixtures::reading::reading;
use ryo_language::Annotates;

#[test]
fn succeeds() {
    for (source, expected) in [("package p\nvar a int\n", 1), ("package p\n", 0)] {
        let summary = reading::<Annotates>("item.go", source);
        check::<Annotates>(&summary, expected);
    }
}
