//! Unit proofs for `vm_ir::schema` conversions and defaults.

use super::schema::{CompiledNeedle, InlineKindsMatch, KindFilter, TRIE_EMPTY, TokScope, TrieId};
use super::trie::{ClauseSet, KindLut, TextTrie, TrieNode};
use ryo_language::KindBits;
use ryo_language::walk::concepts::syntax_tree::schema::TokenSelection;

#[test]
fn vm_ir_schema_conversions_preserve_variants_and_defaults() {
    assert_eq!(TrieId(u32::MAX), TRIE_EMPTY);
    let empty_set = ClauseSet::from(Vec::new());
    assert_eq!(empty_set.mask0, 0);
    let set = ClauseSet::from(vec![0, 65, 0]);
    assert_eq!(set.word0, 0);
    assert_eq!(set.mask0, 1);
    assert_eq!(set.extra.len(), 1);

    let needle = CompiledNeedle::from(Box::<[u8]>::from(*b"abc"));
    assert!(matches!(needle, CompiledNeedle::Finder(_, _)));
    assert!(matches!(
        CompiledNeedle::from(Box::<[u8]>::from(*b"x")),
        CompiledNeedle::Byte(b'x')
    ));
    assert!(matches!(
        CompiledNeedle::from(Box::<[u8]>::from([])),
        CompiledNeedle::Empty
    ));

    let raw = vec![(Box::<[u8]>::from(*b"alpha"), TrieId(1))];
    assert!(matches!(TextTrie::from(raw), TextTrie::One { .. }));
    let raw2 = vec![
        (Box::<[u8]>::from(*b"alpha"), TrieId(1)),
        (Box::<[u8]>::from(*b"beta"), TrieId(2)),
    ];
    assert!(matches!(TextTrie::from(raw2), TextTrie::Small(_)));

    let lut = KindLut::from(vec![(1, TrieId(0)), (2, TrieId(1)), (5, TrieId(2))]);
    assert!(matches!(lut, KindLut::Table(_)));
    assert!(
        size_of::<TrieNode>() <= 48,
        "TrieNode grew to {} bytes",
        size_of::<TrieNode>()
    );

    let filter = KindFilter::from((&[KindBits(3)][..], TokenSelection::All));
    assert!(matches!(filter, KindFilter::One(KindBits(3))));
    assert!(matches!(
        InlineKindsMatch::from(&filter),
        InlineKindsMatch::Inline(_)
    ));
    assert_eq!(needle.as_ref(), b"abc");
    assert_eq!(TokenSelection::from(&TokScope::All), TokenSelection::All);
}
