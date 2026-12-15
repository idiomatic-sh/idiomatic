//! Verify the ordered vocabulary encoded in the original catalog.
use super::super::interface::VocabulariesItem as _;
use crate::catalog::interface::CatalogServicePort as _;
use crate::terms::interface::TermsServicePort as _;
use crate::terms::types::DependencyKind;
use instrumentation::Off;
use ryo_table::table::types::NameText;
use ryo_tree::tree_read::types::ChildOrdinal;
use strum::IntoEnumIterator as _;

#[test]
fn spellings_and_ordinals_match_the_frozen_block() {
    let terms = crate::factory::new(Off).terms();
    let member = super::factory::new(Off);
    let words = member.ordered_words();
    assert_eq!(words.len(), DependencyKind::iter().count());
    let first = DependencyKind::Normal;
    let last = DependencyKind::Peer;
    assert_eq!(<&str>::from(first), "normal");
    assert_eq!(<&str>::from(last), "peer");
    for (index, word) in DependencyKind::iter().enumerate() {
        let ordinal = u32::try_from(index).expect("vocabulary ordinal fits its frozen block");
        assert_eq!(u32::from(ChildOrdinal::from(word)), ordinal);
        assert_eq!(
            member.spelling_at(ordinal.into()),
            Some(NameText::from(word))
        );
        assert_eq!(words[index], NameText::from(word));
        assert_eq!(
            u32::from(terms.term_symbol(word)),
            0xffff_0400_u32 + ordinal
        );
    }
    assert_eq!(member.spelling_at(u32::MAX.into()), None);
}
