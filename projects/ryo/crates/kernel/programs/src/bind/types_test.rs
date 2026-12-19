//! Behavior proofs for [`BoundPrograms`] value conversions and projections.
use super::types;
use super::types::{BoundPlan, BoundState, BoundStateRef, InputSource};
use ryo_operators::prepare::types::PreparedProgram;
use ryo_plan::lower::types::StepNodes;
use std::collections::BTreeMap;
use std::sync::Arc;

#[test]
fn bound_programs_from_and_as_ref_preserve_state() {
    let state = BoundState {
        plan: BoundPlan::Direct(Arc::new(PreparedProgram::default())),
        nodes: StepNodes::from(BTreeMap::new()),
        inputs: vec![InputSource::Absent],
        refusals: BTreeMap::new(),
        bound_rules: Vec::new(),
        tail_splits: Vec::new(),
        bound_index: BTreeMap::new(),
        by_rule: BTreeMap::new(),
    };
    let bound = types::bound_programs(state);
    assert_eq!(
        BoundStateRef::from(&bound).0.inputs,
        vec![InputSource::Absent]
    );
}
