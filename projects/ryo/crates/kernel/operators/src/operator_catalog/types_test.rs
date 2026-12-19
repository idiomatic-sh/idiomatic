//! Borrowed query words can arrive as part of a larger source buffer.
use super::interface::OperatorCatalogServicePort as _;
use super::types::{OperatorLookup, OperatorName, OperatorWord};
use crate::operator_catalog::concepts::operator_bindings;
use instrumentation::Off;
use std::ptr;

#[test]
fn lookup_borrows_the_exact_word_from_the_query_source() {
    let source = String::from("word=ordered-match");
    let (_, spelling) = source.split_once('=').unwrap();
    let word = OperatorWord::from(spelling);
    let borrowed = <&str>::from(word);
    assert!(ptr::eq(borrowed, spelling));
    let catalog = crate::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    assert!(matches!(
        catalog.find(borrowed.into()),
        OperatorLookup::Named(OperatorName::OrderedMatch)
    ));
    assert!(matches!(
        catalog.find(source.as_str().into()),
        OperatorLookup::Unknown
    ));
}
