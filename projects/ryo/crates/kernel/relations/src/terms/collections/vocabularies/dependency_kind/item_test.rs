//! Verify the ordered vocabulary encoded in the original catalog.
use super::super::interface::VocabulariesItem as _;
use crate::terms::interface::{Term as _, Terms as _};
use crate::terms::service::TermsService;
use crate::terms::types::DependencyKind;
use strum::IntoEnumIterator as _;

#[test]
fn spellings_and_ordinals_match_the_frozen_block() {
    let member = super::factory::new(&TermsService);
    let words = member.ordered_words();
    assert_eq!(words.len(), DependencyKind::iter().count());
    let first = DependencyKind::Normal;
    let last = DependencyKind::Peer;
    assert_eq!(<&str>::from(first), "normal");
    assert_eq!(<&str>::from(last), "peer");
    for (index, word) in DependencyKind::iter().enumerate() {
        let ordinal = u32::try_from(index).expect("vocabulary ordinal fits its frozen block");
        assert_eq!(u32::from(word.number()), ordinal);
        assert_eq!(member.spelling_at(ordinal.into()), Some(word.text()));
        assert_eq!(words[index], word.text());
        assert_eq!(
            u32::from(TermsService.term_symbol(word)),
            0xffff_0400_u32 + ordinal
        );
    }
    assert_eq!(member.spelling_at(u32::MAX.into()), None);
}
