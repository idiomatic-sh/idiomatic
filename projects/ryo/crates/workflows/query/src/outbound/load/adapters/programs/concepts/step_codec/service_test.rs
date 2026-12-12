//! Selection payload and scope encoding.
use super::super::pack_wire::service::{finish_reader, reader_new};
use super::super::pack_wire::types::{WireBytes, WireWriter};
use super::service::{StepEncoder, dec_prepared_step};
use ryo_operators::{
    BoundOperationSnapshot, CandidatesSnapshot, MultiplicitySnapshot, OperatorName,
    OptionalAdmission, PreparedStepSnapshot, RecipeScopeSnapshot, ScalarSnapshot,
    SelectionSnapshot,
};
use ryo_table::CellKind;

#[test]
fn writes_literal_probe_predicate_and_scope_in_wire_order() {
    let encoder = StepEncoder::new(instrumentation::Off);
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
    let mut reader = reader_new(WireBytes(&captured));
    assert_eq!(dec_prepared_step(&mut reader), Ok(step));
    assert_eq!(finish_reader(&reader), Ok(()));
}
