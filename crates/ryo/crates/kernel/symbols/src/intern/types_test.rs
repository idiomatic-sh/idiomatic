//! Mutable dictionary wrapper conversions.

use super::types::{Dictionary, DictionaryState, ReadPrefix};
use crate::lookup::types::{FrozenDictionary, TextCount};

#[test]
fn dictionary_state_round_trips_through_borrow_and_mutable_access() {
    let mut dictionary = Dictionary::from(DictionaryState {
        base: FrozenDictionary::default(),
        own: None,
        prefix: ReadPrefix::Base,
        next: TextCount::from(0),
    });
    assert_eq!(dictionary.as_ref().next, TextCount::from(0));
    dictionary.as_mut().next = TextCount::from(3);
    assert_eq!(dictionary.as_ref().next, TextCount::from(3));
}
