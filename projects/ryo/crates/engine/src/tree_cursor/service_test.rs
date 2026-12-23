//! A single file passes through selection and traversal.
use self::cursor_fixture::{Bytes, Leaves};
use super::{concepts::file_visitor, factory, interface::TreeCursorServicePort};
use instrumentation::Off;
use std::cell::Cell;

#[test]
fn empty_document() {
    assert_eq!(cursor_fixture::run(b"xyz", Off), Ok(3));
    let count = Cell::new(0);
    let mut cursor = factory::new(Bytes, file_visitor::factory::new(Leaves(&count), Off), Off);
    check(&mut cursor);
    assert_eq!(count.get(), 0);
}

fn check(subject: &mut impl TreeCursorServicePort) {
    assert_eq!(subject.walk_file("bytes".into(), b""), Ok(()));
}

#[path = "../../tests/support/tree_cursor/factory.rs"]
pub(crate) mod cursor_fixture;
