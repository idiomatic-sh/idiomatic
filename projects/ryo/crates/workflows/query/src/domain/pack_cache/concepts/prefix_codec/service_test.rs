//! Round-trip binary encoding for [`SyntaxPrefixSnapshot`].

use super::super::operator_codec::factory as operator_codec_factory;
use super::super::pack_wire::factory as pack_wire_factory;
use super::super::pack_wire::interface::PackWireServicePort;
use super::super::pack_wire::types::{WireBytes, WireOwnedBytes};
use super::super::prefix_pattern_codec::factory as prefix_pattern_codec_factory;
use super::factory;
use super::interface::PrefixCodecServicePort;
use crate::cases_test::pack_cache as fixtures;
use instrumentation::Off;
use ryo_operators::snapshot::schema::{
    BytePredicateSnapshot, MatcherIndex, MatcherPlanSnapshot, OptionalEdges, OptionalMatcherIndex,
    OptionalNodeBinding, PatternRegIndex, PrefixConditionSnapshot, PrefixDedupSnapshot,
    PrefixFingerprintValue, PrefixMatcherSnapshot, PrefixMaterializeModeSnapshot,
    PrefixNodeBindingSnapshot, PrefixOutColSnapshot, PrefixPhysicalColSnapshot, SnapshotBytes,
    SnapshotWord, SyntaxPrefixSnapshot,
};
use ryo_operators::steps::types::RelationInput;
use ryo_tree::tree_read::types::Presence;

/// Verify the [`PrefixCodecServicePort`] contract against any conforming implementation.
fn check(codec: &impl PrefixCodecServicePort, wire: &impl PackWireServicePort) {
    let prefix = SyntaxPrefixSnapshot {
        prefix_fingerprint: PrefixFingerprintValue(0x0123_4567_89ab_cdef_u64),
        kind_words: vec![SnapshotWord(7_u64)],
        byte_predicates: vec![BytePredicateSnapshot::Eq(SnapshotBytes(b"fn".to_vec()))],
        const_texts: vec![SnapshotBytes(b"id".to_vec())],
        matchers: vec![PrefixMatcherSnapshot {
            tree_relation: RelationInput::from(0_u32),
            edges_input: OptionalEdges::Absent,
            matcher_plan: MatcherPlanSnapshot::SingleNode {
                required_kinds: vec![SnapshotWord(7_u64)],
                condition: PrefixConditionSnapshot::Always,
                reads_base_text: Presence::Absent,
                needs_text: Presence::Present,
                needs_span: Presence::Absent,
            },
        }],
        node_bindings: vec![OptionalNodeBinding::Bound(PrefixNodeBindingSnapshot {
            bound_matcher: MatcherIndex(0_u32),
            bound_output: vec![PrefixOutColSnapshot::Tree(
                PatternRegIndex(0_u8),
                PrefixPhysicalColSnapshot::Id,
            )],
            bound_dedup: PrefixDedupSnapshot::Distinct,
            bound_mode: PrefixMaterializeModeSnapshot::Direct,
        })],
        node_matchers: vec![OptionalMatcherIndex::Matcher(MatcherIndex(0_u32))],
    };
    let mut encoded = WireOwnedBytes::default();
    codec.enc_prefix(&mut encoded, &prefix);
    let mut unread = WireBytes(&encoded.0);
    assert_eq!(codec.dec_prefix(&mut unread), Ok(prefix));
    assert_eq!(wire.check_exhausted(unread), Ok(()));
}

#[test]
fn round_trips_a_single_node_prefix_snapshot() {
    let kit = Off;
    let wire = pack_wire_factory::new(kit);
    let operators = operator_codec_factory::new(wire.clone(), fixtures::shared_catalog(kit), kit);
    let patterns = prefix_pattern_codec_factory::new(wire.clone(), operators.clone(), kit);
    let codec = factory::new(wire.clone(), operators, patterns, kit);
    check(&codec, &wire);
}
