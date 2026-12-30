//! Public contract proof for the language connection service.
use instrumentation::Off;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::interface::ConnectionServicePort as _;

#[test]
fn public_contract() {
    let service = ryo_language::factory::new(Off);
    let valid = service.validate_source(ByteSlice::from(b"let x = 1;".as_slice()));
    assert_eq!(<&str>::from(&valid), "let x = 1;");
    assert!(valid.as_ref().is_empty());
}
