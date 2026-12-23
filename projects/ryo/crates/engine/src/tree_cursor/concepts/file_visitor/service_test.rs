//! Observe a bound walk.
use super::{factory, interface::FileVisitorServicePort};
use crate::tree_cursor::service_test::cursor_fixture::{Document, Leaves};
use instrumentation::Off;
use ryo_language::walk::concepts::tree_consumer::interface::TreeWalkServicePort as _;
use std::cell::Cell;
#[test]
fn borrowed_document() {
    fn check<C>(consumer: &mut C)
    where
        C: FileVisitorServicePort,
    {
        consumer.begin_file();
        C::Walk::from((consumer, &Document("bytes".into(), b"abc")))
            .walk()
            .expect("walk");
    }
    let count = Cell::new(0);
    let mut visitor = factory::new(Leaves(&count), Off);
    check(&mut visitor);
    visitor.finish_file();
    assert_eq!(count.get(), 3);
}
