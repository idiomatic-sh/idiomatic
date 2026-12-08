//! Verify the ordered vocabulary encoded in the original catalog.
use super::item::MappingKind;
use crate::terms::interface::{Term as _, Terms as _};
use crate::terms::service::TermsService;
use strum::IntoEnumIterator as _;

#[test]
fn spellings_and_ordinals_match_the_frozen_block() {
    let first = MappingKind::Standard;
    let last = MappingKind::SequenceMember;
    assert_eq!(<&str>::from(first), "standard");
    assert_eq!(<&str>::from(last), "sequence-member");
    for (index, word) in MappingKind::iter().enumerate() {
        let ordinal = u32::try_from(index).expect("vocabulary ordinal fits its frozen block");
        assert_eq!(u32::from(word.number()), ordinal);
        assert_eq!(
            u32::from(TermsService.term_symbol(word)),
            0xffff_0300_u32 + ordinal
        );
    }
}
