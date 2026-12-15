//! Check how the compiler resumes or stops after a lowering decision.
use super::types::Lowering;

#[test]
fn only_a_compiled_stage_supplies_a_value() {
    assert_eq!(Option::<u32>::from(Lowering::Compiled(17)), Some(17));
    assert_eq!(Option::<u32>::from(Lowering::Declined), None);
}
