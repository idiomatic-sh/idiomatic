//! Behavior proofs for [`BoundPrograms`] value conversions and projections.
use super::types::BoundPlan;
use super::types::BoundPrograms;
use super::types::BoundState;
use super::types::InputSource;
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
    let bound = BoundPrograms::from(state);
    assert_eq!(bound.as_ref().inputs, vec![InputSource::Absent]);
}
