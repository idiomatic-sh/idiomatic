//! Public behavior on a hit and a miss for the same compiled kind filter.
use ryo_tree::tree_read::types::Presence;

#[test]
fn only_an_unmatched_token_proves_the_selection_empty() {
    let mut hit = crate::syntax::scan(1);
    let mut miss = crate::syntax::scan(2);
    for _ in 0_u32..2 {
        assert_eq!(hit(), (1_usize.into(), Presence::Absent));
        assert_eq!(miss(), (1_usize.into(), Presence::Present));
    }
}
