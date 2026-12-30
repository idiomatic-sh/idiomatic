//! Unit proofs for `vm_ir::schema` conversions and defaults.

use super::schema::{
    CLAUSE_FAST_GATE_EMPTY, CompiledNeedle, DESCEND_BITS_EMPTY, InlineKindsMatch, KindFilter,
    TRIE_EMPTY, TokScope, TrieId,
};
use crate::direct_match::concepts::vm_trie::schema::TrieNode;
use ryo_language::KindBits;
use ryo_language::walk::concepts::syntax_tree::schema::TokenSelection;

#[test]
fn vm_ir_schema_conversions_preserve_variants_and_defaults() {
    assert_eq!(TrieId(u32::MAX), TRIE_EMPTY);
    assert_eq!(CLAUSE_FAST_GATE_EMPTY.flags, 0);
    assert_eq!(DESCEND_BITS_EMPTY.0, [0_u64; 16]);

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

    assert!(
        size_of::<TrieNode>() <= 48,
        "TrieNode grew to {} bytes",
        size_of::<TrieNode>()
    );

    let filter = KindFilter::One(KindBits(3));
    assert!(matches!(
        InlineKindsMatch::from(&filter),
        InlineKindsMatch::Inline(_)
    ));
    assert_eq!(needle.as_ref(), b"abc");
    assert_eq!(TokenSelection::from(&TokScope::All), TokenSelection::All);
}
