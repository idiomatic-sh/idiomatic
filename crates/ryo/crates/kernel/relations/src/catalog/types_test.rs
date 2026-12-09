//! Representation boundaries used by the catalog contract.
use super::types::NameRef;
#[test]
fn borrowed_spelling_round_trips_without_reallocation() {
    let spelling = String::from("syntax-child");
    let name = NameRef::from(spelling.as_str());
    let borrowed = <&str>::from(name);
    assert_eq!(borrowed, spelling);
    assert_eq!(borrowed.as_ptr(), spelling.as_ptr());
}
