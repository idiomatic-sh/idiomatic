//! Per-rule step splitting and reachability counting.

use crate::expansion::service::{append_shared, bases, calls, shape};
use crate::expansion::types::{SharedSteps, Steps, StepsInner};
use crate::lower::concepts::split::types::{SplitRuleSteps, VisitState};
use crate::lower::types::{PlanEmit, RuleEmit};
use ryo_operators::{OperatorCall, OperatorCatalog, RuleOrdinal, StepCount, StepNumber};
use ryo_table::Shape;
use ryo_tree::Presence;
use std::collections::HashMap;

/// Extract the reachable step subset for one emitting rule, renumbered densely from 0.
pub(crate) fn split_rule_steps<O>(
    operators: &O,
    pack_steps: &Steps,
    ordinal: RuleOrdinal,
    rule_emit: &RuleEmit,
) -> SplitRuleSteps
where
    O: OperatorCatalog,
{
    let RuleEmit::Written(written) = rule_emit else {
        return SplitRuleSteps {
            steps: empty_steps(),
            emit: RuleEmit::Unwritten,
        };
    };
    let all_calls = calls(pack_steps);
    let total = all_calls.len();
    let reached = reachable_steps(operators, all_calls, written.step);
    let mut shared = SharedSteps::default();
    let mut map = vec![StepNumber::from(0_usize); total];
    let mut shapes = Vec::with_capacity(reached.len());
    let mut step_bases = Vec::with_capacity(reached.len());
    for &old in &reached {
        let old_idx = usize::from(old);
        let Some(call) = all_calls.get(old_idx) else {
            continue;
        };
        let new_step = append_shared(&mut shared, call, |src| {
            map.get(usize::from(src))
                .copied()
                .unwrap_or_else(|| StepNumber::from(0_usize))
        });
        if let Some(slot) = map.get_mut(old_idx) {
            *slot = new_step;
        }
        let new_idx = usize::from(new_step);
        if new_idx == shapes.len() {
            shapes.push(shape(pack_steps, old).clone());
            step_bases.push(bases(pack_steps, old).to_vec());
        }
    }
    let new_calls = shared.steps;
    let new_len = new_calls.len();
    let mut inputs = Vec::with_capacity(new_len);
    let mut readers = vec![Vec::new(); new_len];
    for (idx, call) in new_calls.iter().enumerate() {
        let step_num = StepNumber::from(idx);
        let ins = operators.inputs(call).0;
        for &src in &ins {
            if let Some(list) = readers.get_mut(usize::from(src))
                && !list.contains(&step_num)
            {
                list.push(step_num);
            }
        }
        inputs.push(ins);
    }
    let new_emit_step = map
        .get(usize::from(written.step))
        .copied()
        .unwrap_or_else(|| StepNumber::from(0_usize));
    let mut emitted = vec![Presence::Absent; new_len];
    if let Some(slot) = emitted.get_mut(usize::from(new_emit_step)) {
        *slot = Presence::Present;
    }
    let remapped_emit = RuleEmit::Written(PlanEmit {
        step: new_emit_step,
        subject: written.subject.clone(),
        key: written.key.clone(),
        subject_column: written.subject_column,
    });
    let mut emits = HashMap::new();
    drop(emits.insert(ordinal, remapped_emit.clone()));
    let steps = Steps::from(StepsInner {
        calls: new_calls,
        readers,
        inputs,
        shapes,
        emitted,
        emits,
        bases: step_bases,
        unwritten: RuleEmit::Unwritten,
        empty_shape: Shape::from(Vec::new()),
        file_inventory: pack_steps.as_ref().file_inventory,
    });
    SplitRuleSteps {
        steps,
        emit: remapped_emit,
    }
}

/// Construct an empty [`Steps`] container.
fn empty_steps() -> Steps {
    Steps::from(StepsInner {
        calls: Vec::new(),
        readers: Vec::new(),
        inputs: Vec::new(),
        shapes: Vec::new(),
        emitted: Vec::new(),
        emits: HashMap::new(),
        bases: Vec::new(),
        unwritten: RuleEmit::Unwritten,
        empty_shape: Shape::from(Vec::new()),
        file_inventory: None,
    })
}

/// Collect sorted step numbers reachable backward from `root`.
fn reachable_steps<O>(
    operators: &O,
    all_calls: &[OperatorCall],
    root: StepNumber,
) -> Vec<StepNumber>
where
    O: OperatorCatalog,
{
    let mut seen = vec![VisitState::Unseen; all_calls.len()];
    let mut reached = Vec::new();
    let mut stack = vec![root];
    while let Some(step) = stack.pop() {
        let idx = usize::from(step);
        let Some(slot) = seen.get_mut(idx) else {
            continue;
        };
        if *slot == VisitState::Seen {
            continue;
        }
        *slot = VisitState::Seen;
        reached.push(step);
        if let Some(call) = all_calls.get(idx) {
            for input in operators.inputs(call).0 {
                stack.push(input);
            }
        }
    }
    reached.sort_unstable();
    reached
}

/// Count distinct steps reachable from `root`.
pub(crate) fn count_reachable_steps<O>(
    operators: &O,
    step_calls: &[OperatorCall],
    root: StepNumber,
) -> StepCount
where
    O: OperatorCatalog,
{
    let mut seen = vec![VisitState::Unseen; step_calls.len()];
    let mut stack = vec![root];
    let mut count = 0_u64;
    while let Some(step) = stack.pop() {
        let idx = usize::from(step);
        let Some(slot) = seen.get_mut(idx) else {
            continue;
        };
        if *slot == VisitState::Seen {
            continue;
        }
        *slot = VisitState::Seen;
        count += 1;
        if let Some(call) = step_calls.get(idx) {
            stack.extend(operators.inputs(call).0);
        }
    }
    StepCount::from(count)
}
