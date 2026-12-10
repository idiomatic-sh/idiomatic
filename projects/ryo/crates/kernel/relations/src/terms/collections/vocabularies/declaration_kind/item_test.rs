//! Verify the ordered vocabulary encoded in the original catalog.
use super::item::DeclarationKind;
use crate::terms::interface::{Term as _, Terms as _};
use crate::terms::service::TermsService;
use strum::IntoEnumIterator as _;

#[test]
fn spellings_and_ordinals_match_the_frozen_block() {
    let first = DeclarationKind::Function;
    let last = DeclarationKind::Implementation;
    assert_eq!(<&str>::from(first), "function");
    assert_eq!(<&str>::from(last), "implementation");
    for (index, word) in DeclarationKind::iter().enumerate() {
        let ordinal = u32::try_from(index).expect("vocabulary ordinal fits its frozen block");
        assert_eq!(u32::from(word.number()), ordinal);
        assert_eq!(
            u32::from(TermsService.term_symbol(word)),
            0xffff_0000_u32 + ordinal
        );
    }
}
