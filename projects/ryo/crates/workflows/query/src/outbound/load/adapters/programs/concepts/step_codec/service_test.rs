//! Selection payload and scope encoding.
use super::super::super::types::CodecPrimitives;
use super::super::operator_codec::service::OperatorCodecService;
use super::super::pack_wire::service::PackWire as _;
use super::super::pack_wire::service::PackWireService;
use super::super::pack_wire::types::{WireBytes, WireWriter};
use super::service::{StepCodec as _, StepCodecService};
use ryo_operators::{
    BoundOperationSnapshot, CandidatesSnapshot, MultiplicitySnapshot, OperatorName,
    OptionalAdmission, PreparedStepSnapshot, RecipeScopeSnapshot, ScalarSnapshot,
    SelectionSnapshot,
};
use ryo_table::CellKind;

#[test]
fn writes_literal_probe_predicate_and_scope_in_wire_order() {
    let kit = instrumentation::Off;
    let wire = PackWireService::new(kit);
    let operators = OperatorCodecService::new(wire.clone(), ryo_relations::CatalogService, kit);
    let encoder = StepCodecService::new(
        CodecPrimitives {
            wire: wire.clone(),
            operators,
        },
        kit,
    );
    let mut writer = WireWriter::default();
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
    encoder.enc_prepared_step(&mut writer, &step);
    let captured = [27, 2, 0, 1, 1, 58, 0, 1, 5, 1, 1, 1];
    assert_eq!(writer.bytes.0, captured);
    let mut reader = wire.reader_new(WireBytes(&captured));
    assert_eq!(encoder.dec_prepared_step(&mut reader), Ok(step));
    assert_eq!(wire.finish_reader(&reader), Ok(()));
}
