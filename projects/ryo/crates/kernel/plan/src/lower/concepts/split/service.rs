//! Per-rule step splitting and reachability counting.
use super::interface::SplitServicePort;
use crate::expansion::concepts::state::interface::StateServicePort;
use crate::expansion::constants::UNMAPPED_STEP;
use crate::expansion::types::BaseUses;
use crate::expansion::types::PlanEmit;
use crate::expansion::types::RuleEmit;
use crate::expansion::types::{SharedSteps, Steps, StepsInner};
use crate::lower::concepts::split::types::VisitState;
use crate::lower::types::SplitRuleSteps;
use hashbrown::{DefaultHashBuilder, HashTable};
use instrumentation::Instruments;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::run::types::StepCount;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::catalog::types::RelationLookup;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::Presence;
use std::collections::{BTreeSet, HashMap};

/// Construct an empty [`Steps`] container.
fn empty_steps() -> Steps {
    Steps(StepsInner {
        calls: Vec::new(),
        readers: Vec::new(),
        inputs: Vec::new(),
        shapes: Vec::new(),
        emitted: Vec::new(),
        emits: HashMap::new(),
        bases: Vec::new(),
        unwritten: RuleEmit::Unwritten,
        empty_shape: Shape::from(Vec::new()),
        file_inventory: RelationLookup::NotARelation,
    })
}

/// Collect reachable step numbers backward from `root` in lexicographically smallest topological order.
fn reachable_steps(all_inputs: &[Vec<StepNumber>], root: StepNumber) -> Vec<StepNumber> {
    let total = all_inputs.len();
    let mut seen = vec![VisitState::Unseen; total];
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
        if let Some(ins) = all_inputs.get(idx) {
            stack.extend(ins.iter().copied());
        }
    }
    let already_topological = reached.iter().all(|&step| {
        let idx = usize::from(step);
        all_inputs
            .get(idx)
            .is_none_or(|ins| ins.iter().all(|&src| usize::from(src) < idx))
    });
    if already_topological {
        reached.sort_unstable();
        return reached;
    }

    let mut in_degree = vec![Count::from(0_usize); total];
    let mut dependents: Vec<Vec<StepNumber>> = vec![Vec::new(); total];
    for &step in &reached {
        let idx = usize::from(step);
        let mut unique_preds: Vec<StepNumber> = Vec::new();
        if let Some(ins) = all_inputs.get(idx) {
            for &src in ins {
                if src != step
                    && seen.get(usize::from(src)) == Some(&VisitState::Seen)
                    && !unique_preds.contains(&src)
                {
                    unique_preds.push(src);
                }
            }
        }
        if let Some(deg) = in_degree.get_mut(idx) {
            *deg = Count::from(unique_preds.len());
        }
        for pred in unique_preds {
            if let Some(deps) = dependents.get_mut(usize::from(pred)) {
                deps.push(step);
            }
        }
    }

    let mut ready = BTreeSet::new();
    for &step in &reached {
        if in_degree.get(usize::from(step)) == Some(&Count::from(0_usize)) {
            let _ins = ready.insert(step);
        }
    }

    let mut ordered = Vec::with_capacity(reached.len());
    while let Some(step) = ready.pop_first() {
        ordered.push(step);
        if let Some(deps) = dependents.get(usize::from(step)) {
            for &dep in deps {
                if let Some(deg) = in_degree.get_mut(usize::from(dep)) {
                    let remaining = usize::from(*deg).saturating_sub(1_usize);
                    *deg = Count::from(remaining);
                    if remaining == 0_usize {
                        let _ins = ready.insert(dep);
                    }
                }
            }
        }
    }
    if ordered.len() == reached.len() {
        ordered
    } else {
        reached.sort_unstable();
        reached
    }
}

/// Count the distinct dependencies of each emitted result.
#[derive(Debug)]
pub(super) struct SplitService<I, State> {
    /// Apply the selected step mapping.
    state: State,
    /// Shared with the lowering service.
    instruments: I,
}

impl<I: Instruments, State: StateServicePort> SplitService<I, State> {
    /// Bind the measuring adapter once at planner construction.
    pub(super) const fn new(state: State, instruments: I) -> Self {
        Self { state, instruments }
    }
}

impl<I: Instruments, State: StateServicePort> SplitServicePort for SplitService<I, State> {
    /// Count distinct steps reachable from `root`.
    fn count_reachable_steps(&self, steps: &Steps, root: StepNumber) -> StepCount {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::count_reachable_steps)).into(),
            || {
                let all_inputs = &steps.0.inputs;
                let mut seen = vec![VisitState::Unseen; all_inputs.len()];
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
                    if let Some(ins) = all_inputs.get(idx) {
                        stack.extend(ins.iter().copied());
                    }
                }
                StepCount::from(count)
            },
        )
    }
    /// A rewrite can leave a single-rule plan with unconsumed intermediate steps.
    /// In a DAG every disconnected branch ends at a sink other than the rule's emit.
    /// Check after kind validation so even an unused invalid kind still refuses the rule.
    fn compact_disconnected(&self, steps: &mut Steps, ordinal: RuleOrdinal, emit: &mut RuleEmit) {
        let RuleEmit::Written(written) = emit else {
            return;
        };
        let root = usize::from(written.step);
        let disconnected = steps
            .0
            .readers
            .iter()
            .enumerate()
            .any(|(index, readers)| readers.is_empty() && index != root);
        let non_topological = steps
            .0
            .inputs
            .iter()
            .enumerate()
            .any(|(index, ins)| ins.iter().any(|&src| usize::from(src) >= index));
        if disconnected || non_topological {
            let compacted = self.split_rule_steps(steps, ordinal, emit);
            *steps = compacted.steps;
            *emit = compacted.emit;
        }
    }
    /// Extract the reachable step subset for one emitting rule, renumbered densely from 0.
    fn split_rule_steps(
        &self,
        pack_steps: &Steps,
        ordinal: RuleOrdinal,
        rule_emit: &RuleEmit,
    ) -> SplitRuleSteps {
        let RuleEmit::Written(written) = rule_emit else {
            return SplitRuleSteps {
                steps: empty_steps(),
                emit: RuleEmit::Unwritten,
            };
        };
        let all_calls = &pack_steps[..];
        let all_inputs = &pack_steps.0.inputs;
        let total = all_calls.len();
        let reached = reachable_steps(all_inputs, written.step);
        let mut shared = SharedSteps {
            steps: Vec::with_capacity(reached.len()),
            numbers: HashTable::with_capacity(reached.len()),
            hasher: DefaultHashBuilder::default(),
        };
        // Step zero is a real dependency. Unassigned slots cannot name any shared step.
        let unmapped = StepNumber::from(UNMAPPED_STEP);
        let mut map = vec![unmapped; total];
        let mut shapes = Vec::with_capacity(reached.len());
        let mut step_bases = Vec::with_capacity(reached.len());
        let mut inputs = Vec::with_capacity(reached.len());
        for &old in &reached {
            let old_idx = usize::from(old);
            let Some(call) = all_calls.get(old_idx) else {
                continue;
            };
            let new_step = self.state.append_shared(&mut shared, call, &map);
            let new_idx = usize::from(new_step);
            if new_idx == shapes.len() {
                shapes.push(pack_steps[old].clone());
                step_bases.push(pack_steps[BaseUses(old)].to_vec());
                let remapped_ins = all_inputs
                    .get(old_idx)
                    .into_iter()
                    .flatten()
                    .map(|&src| {
                        let input = map.get(usize::from(src)).copied().unwrap_or(unmapped);
                        assert!(
                            usize::from(input) < new_idx,
                            "missing predecessor for {src:?}"
                        );
                        input
                    })
                    .collect();
                inputs.push(remapped_ins);
            }
            if let Some(slot) = map.get_mut(old_idx) {
                *slot = new_step;
            }
        }
        let mut new_calls = shared.steps;
        new_calls.shrink_to_fit();
        let new_len = new_calls.len();
        let mut readers = vec![Vec::new(); new_len];
        for (idx, ins) in inputs.iter().enumerate() {
            let step_num = StepNumber::from(idx);
            for &src in ins {
                if let Some(list) = readers.get_mut(usize::from(src))
                    && !list.contains(&step_num)
                {
                    list.push(step_num);
                }
            }
        }
        let new_emit_step = map
            .get(usize::from(written.step))
            .copied()
            .unwrap_or(unmapped);
        assert!(
            usize::from(new_emit_step) < new_len,
            "missing compacted emit"
        );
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
        let steps = Steps(StepsInner {
            calls: new_calls,
            readers,
            inputs,
            shapes,
            emitted,
            emits,
            bases: step_bases,
            unwritten: RuleEmit::Unwritten,
            empty_shape: Shape::from(Vec::new()),
            file_inventory: pack_steps.0.file_inventory,
        });
        SplitRuleSteps {
            steps,
            emit: remapped_emit,
        }
    }
}
