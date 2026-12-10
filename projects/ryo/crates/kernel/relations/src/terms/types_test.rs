//! Representation boundaries used by the terms contract.
use super::types::{ReasonName, Symbol, UnknownReason};
#[test]
fn declared_reasons_and_symbol_ids_keep_their_wire_values() {
    assert_eq!(u8::from(UnknownReason::from(u8::MAX)), u8::MAX);
    assert_eq!(u32::from(Symbol::from(u32::MAX)), u32::MAX);
    assert_eq!(<&str>::from(ReasonName::from("unresolved")), "unresolved");
}
