//! Unit contract tests for `ConnectionService`.

use super::factory;
use super::interface::ConnectionServicePort;
use crate::author::types::ByteSlice;
use instrumentation::Off;

#[test]
fn connection_service_validates_utf8_source_without_copy() {
    check(&factory::new(Off));
    check(&crate::factory::new(Off));
}

fn check(service: &impl ConnectionServicePort) {
    let valid = service.validate_source(ByteSlice::from(b"let x = 1;".as_slice()));
    assert_eq!(<&str>::from(&valid), "let x = 1;");
    assert!(valid.as_ref().is_empty());
}
