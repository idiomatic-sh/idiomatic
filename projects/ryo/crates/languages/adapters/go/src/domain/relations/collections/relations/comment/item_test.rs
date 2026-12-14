//! Check `comment` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::fixtures::reading::reading;
use ryo_language::Comment;

#[test]
fn succeeds() {
    for (source, expected) in [("package p\n// hello\n", 1), ("package p\n", 0)] {
        let summary = reading::<Comment>("item.go", source);
        check::<Comment>(&summary, expected);
    }
}
