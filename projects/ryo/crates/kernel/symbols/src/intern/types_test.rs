//! Mutable dictionary storage layout checks.

use super::types::{Dictionary, OwnedSuffix, PublishedView, ReadPrefix};
use crate::lookup::types::{FrozenDictionary, TextCount};

#[test]
fn dictionary_fields_stay_accessible_within_the_crate() {
    let mut dictionary: Dictionary = Dictionary {
        base: FrozenDictionary::empty(),
        own: OwnedSuffix::Empty,
        published: PublishedView::empty(),
        prefix: ReadPrefix::Base,
        next: TextCount::from(0),
    };
    assert_eq!(dictionary.next, TextCount::from(0));
    dictionary.next = TextCount::from(3);
    assert_eq!(dictionary.next, TextCount::from(3));
}
