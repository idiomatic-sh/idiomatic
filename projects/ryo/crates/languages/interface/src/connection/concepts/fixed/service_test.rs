//! The empty text precedes every language's first word.
use super::factory;
use super::interface::FixedServicePort;
use crate::author::types::{FixedNames, FixedWord};
use instrumentation::Off;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::types::NameText;

#[test]
fn first_word_follows_empty_text() {
    check(&factory::new(Off));
}

fn check(service: &impl FixedServicePort) {
    let names = FixedNames(vec![NameText::from("if")]);
    assert_eq!(service.fixed(&names, FixedWord::from(0)), TextId::from(1));
}

#[test]
#[should_panic(expected = "past the 1 fixed names")]
fn invalid_word_cannot_alias_a_dictionary_entry() {
    let service = factory::new(Off);
    let _invalid = service.fixed(&FixedNames(vec![NameText::from("if")]), FixedWord::from(1));
}
