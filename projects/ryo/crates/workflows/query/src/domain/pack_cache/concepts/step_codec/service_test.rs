//! Selection payload and scope encoding.

use super::super::operator_codec::factory as operator_codec_factory;
use super::super::pack_wire::factory as pack_wire_factory;
use super::super::pack_wire::interface::PackWireServicePort;
use super::super::pack_wire::types::{WireBytes, WireOwnedBytes};
use super::factory;
use super::interface::StepCodecServicePort;
use crate::cases_test::pack_cache as fixtures;
use instrumentation::Off;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::snapshot::types::{
    BoundOperationSnapshot, CandidatesSnapshot, MultiplicitySnapshot, OptionalAdmission,
    PreparedStepSnapshot, RecipeScopeSnapshot, ScalarSnapshot, SelectionSnapshot,
};
use ryo_table::table::types::CellKind;

/// Verify the [`StepCodecServicePort`] contract against any conforming implementation.
fn check(codec: &impl StepCodecServicePort, wire: &impl PackWireServicePort) {
    let mut encoded = WireOwnedBytes::default();
    let step = PreparedStepSnapshot {
        operator: OperatorName::Select,
        payload: BoundOperationSnapshot::Select(SelectionSnapshot {
            select_admission: OptionalAdmission::Absent,
            select_candidates: CandidatesSnapshot::Literal {
                column: 1_u32.into(),
                key: 58_u64.into(),
            },
            select_values: Vec::new(),
            select_condition: ScalarSnapshot::Value(CellKind::Flag, 1_u64.into()),
            select_multiplicity: MultiplicitySnapshot::Distinct,
        }),
        recipe_scope: RecipeScopeSnapshot::Worker,
    };
    codec.enc_prepared_step(&mut encoded, &step);
    let captured = [27, 2, 0, 1, 1, 58, 0, 1, 5, 1, 1, 1];
    assert_eq!(encoded.0, captured);
    let mut unread = WireBytes(&captured);
    assert_eq!(codec.dec_prepared_step(&mut unread), Ok(step));
    assert_eq!(wire.check_exhausted(unread), Ok(()));
}

#[test]
fn writes_literal_probe_predicate_and_scope_in_wire_order() {
    let kit = Off;
    let wire = pack_wire_factory::new(kit);
    let operators = operator_codec_factory::new(wire.clone(), fixtures::shared_catalog(kit), kit);
    let codec = factory::new(wire.clone(), operators, kit);
    check(&codec, &wire);
}
