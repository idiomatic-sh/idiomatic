//! Selection payload and scope encoding.
use super::super::super::types::CodecPrimitives;
use super::super::operator_codec::service::OperatorCodecService;
use super::super::pack_wire::service::PackWire as _;
use super::super::pack_wire::service::PackWireService;
use super::super::pack_wire::types::{WireBytes, WireOwnedBytes};
use super::service::{StepCodec as _, StepCodecService};
use ryo_operators::{
    BoundOperationSnapshot, CandidatesSnapshot, MultiplicitySnapshot, OperatorName,
    OptionalAdmission, PreparedStepSnapshot, RecipeScopeSnapshot, ScalarSnapshot,
    SelectionSnapshot,
};
use ryo_table::table::types::CellKind;

#[test]
fn writes_literal_probe_predicate_and_scope_in_wire_order() {
    let kit = instrumentation::Off;
    let wire = PackWireService::new(kit);
    let operators = OperatorCodecService::new(wire.clone(), ryo_relations::CatalogService, kit);
    let codec = StepCodecService::new(
        CodecPrimitives {
            wire: wire.clone(),
            operators,
        },
        kit,
    );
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
