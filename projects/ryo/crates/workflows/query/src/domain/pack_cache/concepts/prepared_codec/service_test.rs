//! Round-trip binary encoding for [`PreparedSnapshot`] and scope tags.

use super::super::call_args_codec::factory as call_args_codec_factory;
use super::super::call_codec::factory as call_codec_factory;
use super::super::operator_codec::factory as operator_codec_factory;
use super::super::pack_wire::factory as pack_wire_factory;
use super::super::pack_wire::interface::PackWireServicePort;
use super::super::pack_wire::types::{WireBytes, WireOwnedBytes};
use super::super::prefix_codec::factory as prefix_codec_factory;
use super::super::prefix_pattern_codec::factory as prefix_pattern_codec_factory;
use super::super::step_codec::factory as step_codec_factory;
use super::factory;
use super::interface::PreparedCodecServicePort;
use crate::cases_test::pack_cache as fixtures;
use instrumentation::Off;
use ryo_operators::prepare::types::{StepScope, SubjectScope};
use ryo_operators::snapshot::schema::{PrefixFingerprintValue, SyntaxPrefixSnapshot};
use ryo_operators::snapshot::types::{EmissionModeSnapshot, PreparedSnapshot};
use ryo_table::table::schema::ColumnNumber;

/// Verify the [`PreparedCodecServicePort`] contract against any conforming implementation.
fn check(codec: &impl PreparedCodecServicePort, wire: &impl PackWireServicePort) {
    let mut scope_bytes = WireOwnedBytes::default();
    codec.enc_scope(&mut scope_bytes, StepScope::PerFile);
    codec.enc_subject(
        &mut scope_bytes,
        SubjectScope::AdmittedBy(ColumnNumber::from(2_u32)),
    );
    let mut unread = WireBytes(&scope_bytes.0);
    assert_eq!(codec.dec_scope(&mut unread), Ok(StepScope::PerFile));
    assert_eq!(
        codec.dec_subject(&mut unread),
        Ok(SubjectScope::AdmittedBy(ColumnNumber::from(2_u32)))
    );
    assert_eq!(wire.check_exhausted(unread), Ok(()));

    let snapshot = PreparedSnapshot {
        shapes: Vec::new(),
        regexes: Vec::new(),
        globs: Vec::new(),
        calls: Vec::new(),
        symbol_sets: Vec::new(),
        nodes: Vec::new(),
        demands: Vec::new(),
        rule_demands: Vec::new(),
        refused: Vec::new(),
        emission: EmissionModeSnapshot::Declared,
        partition_subgraphs: Vec::new(),
        prefix: SyntaxPrefixSnapshot {
            prefix_fingerprint: PrefixFingerprintValue(0_u64),
            kind_words: Vec::new(),
            byte_predicates: Vec::new(),
            const_texts: Vec::new(),
            matchers: Vec::new(),
            node_bindings: Vec::new(),
            node_matchers: Vec::new(),
        },
    };
    let mut encoded = WireOwnedBytes::default();
    codec
        .enc_prepared(&mut encoded, &snapshot)
        .expect("encode prepared snapshot");
    let mut unread_snap = WireBytes(&encoded.0);
    let decoded = codec
        .dec_prepared(&mut unread_snap)
        .expect("decode prepared snapshot");
    assert_eq!(format!("{decoded:?}"), format!("{snapshot:?}"));
    assert_eq!(wire.check_exhausted(unread_snap), Ok(()));
}

#[test]
fn round_trips_scopes_and_prepared_snapshots() {
    let kit = Off;
    let wire = pack_wire_factory::new(kit);
    let operators = operator_codec_factory::new(wire.clone(), fixtures::shared_catalog(kit), kit);
    let arguments = call_args_codec_factory::new(wire.clone(), operators.clone(), kit);
    let calls = call_codec_factory::new(wire.clone(), operators.clone(), arguments, kit);
    let steps = step_codec_factory::new(wire.clone(), operators.clone(), kit);
    let patterns = prefix_pattern_codec_factory::new(wire.clone(), operators.clone(), kit);
    let prefixes = prefix_codec_factory::new(wire.clone(), operators.clone(), patterns, kit);
    let codec = factory::new(wire.clone(), operators, calls, steps, prefixes, kit);
    check(&codec, &wire);
}
