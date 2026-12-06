//! Read-only dictionary guarantees.

use super::interface::Lookup as _;
use super::service::same;
use super::types::{BodyMatch, FrozenDictionary, TextBytes, TextLookup};
use crate::intern::{
    interface::Intern as _,
    service::{freeze, layer},
};

#[test]
fn same_is_shared_for_clones_and_separate_for_equal_freezes() {
    let make = || {
        let mut words = layer(&FrozenDictionary::default());
        let _id = words.intern(b"text".as_slice().into());
        freeze(words)
    };
    let original = make();
    assert_eq!(same(&original, &original.clone()), BodyMatch::Shared);
    assert_eq!(same(&original, &make()), BodyMatch::Separate);
}

#[test]
fn text_at_or_above_count_is_the_empty_text() {
    let mut words = layer(&FrozenDictionary::default());
    let _id = words.intern(b"one".as_slice().into());
    let check = |text: TextBytes<'_>| assert_eq!(text, b"".as_slice().into());
    check(words.text(1.into()));
    check(freeze(words).text(u32::MAX.into()));
}

#[test]
fn find_never_adds() {
    let dict = layer(&FrozenDictionary::default());
    assert_eq!(dict.find(b"missing".as_slice().into()), TextLookup::Missing);
    assert_eq!(dict.count(), 0.into());
}

#[test]
fn a_file_word_reads_back_as_its_text() {
    let mut file = layer(&FrozenDictionary::default());
    let text = b"local".as_slice().into();
    let id = file.intern(text);
    assert_eq!(file.text(id), text);
    assert_eq!(file.text(9.into()), b"".as_slice().into());
}
