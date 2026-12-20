//! Recursive emptiness decisions for one active file.
use super::interface::DecisionServicePort;
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::concepts::scalar_vm::interface::ScalarVmServicePort as _;
use crate::compare::schema::FileDecision;
use crate::compare::types::Scalar;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::observation::interface::ObservationServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::prefix_file::interface::PrefixFileServicePort as _;
use crate::prepare::constants::{
    STOP_FLAG_BASE_FACT, STOP_FLAG_FACT_WORDS, STOP_FLAG_FILE, STOP_FLAG_KIND,
};
use crate::prepare::schema::StopMask;
use crate::prepare::types::{
    BoundNode, PreparedProgram, RelationOverflow, StepScope, StopDeps, StopFlags,
};
use crate::run::concepts::inputs::schema::StorageTable;
use crate::run::types::FileBuffers;
use crate::run::types::{
    EmptyRelationMask, KnownStop, NodeTable, OverflowEpoch, RunPhase, StopEpoch,
};
use crate::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::scalar_selection::interface::ScalarSelectionServicePort;
use crate::steps::schema::NodeAddress;
use crate::steps::types::PlanNodeId;
use crate::stop_file::interface::StopFileServicePort;
use crate::stops::concepts::proof::interface::ProofServicePort;
use crate::stops::concepts::sets::interface::SetsServicePort as _;
use crate::stops::concepts::sets_binding::interface::SetsBindingServicePort;
use crate::stops::types::{FactPredicate, StopAnswer};
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::Presence;

/// The evaluator, read-only probes and observer selected before any file opens.
#[derive(Clone)]
pub(super) struct DecisionPolicy<I, E, B> {
    /// Record stop outcomes.
    instruments: I,
    /// Evaluate file predicates.
    evaluation: E,
    /// Inspect previously established facts.
    sets: B,
}

/// Active file-scoped stop decision session.
pub(super) struct DecisionFile<'a, I, E, B, Prefix, F, P, R> {
    /// Worker-owned policies borrowed for this file.
    policy: &'a DecisionPolicy<I, E, B>,
    /// Match lazy file prefixes while a file is active.
    prefix: &'a Prefix,
    /// Active memo and table storage while a file is active.
    buffers: &'a mut F,
    /// Provider of already-known facts while a file is active.
    inputs: &'a P,
    /// File path and symbol dictionary while a file is active.
    resources: &'a mut R,
}

/// Share the selected policy between all files and scope each borrow to one check.
#[derive(Clone)]
pub(super) struct DecisionService<State>(State);
impl<I: Instruments, E: EvaluationBindingServicePort, B: SetsBindingServicePort>
    DecisionService<DecisionPolicy<I, E, B>>
{
    /// Retain all policies across file borrows.
    pub(super) const fn new(evaluation: E, sets: B, instruments: I) -> Self {
        Self(DecisionPolicy {
            instruments,
            evaluation,
            sets,
        })
    }
}
impl<I: Instruments, E, B> ObservationServicePort for DecisionService<DecisionPolicy<I, E, B>> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.0.instruments
    }
}
impl<
    I: Instruments,
    E: EvaluationBindingServicePort
        + ScalarBindingsServicePort<Selection: ScalarSelectionServicePort>
        + Send
        + Sync,
    B: SetsBindingServicePort,
> DecisionServicePort for DecisionService<DecisionPolicy<I, E, B>>
{
    type Policy = DecisionPolicy<I, E, B>;
    fn decision_policy(&self) -> &Self::Policy {
        &self.0
    }
    type Selection = E::Selection;
    type File<'a, Prefix, S, P, R>
        = DecisionService<DecisionFile<'a, I, E, B, Prefix, FileBuffers<S>, P, R>>
    where
        Self: 'a,
        Prefix: PrefixServicePort + 'a,
        S: Tables + 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}
impl<'a, Prefix, I: Instruments, E, B, S: Tables, P, R>
    From<(
        &'a DecisionPolicy<I, E, B>,
        &'a Prefix,
        FrameLoan<&'a mut FileBuffers<S>>,
        &'a P,
        &'a mut R,
    )> for DecisionService<DecisionFile<'a, I, E, B, Prefix, FileBuffers<S>, P, R>>
{
    fn from(
        (policy, prefix, buffers, inputs, resources): (
            &'a DecisionPolicy<I, E, B>,
            &'a Prefix,
            FrameLoan<&'a mut FileBuffers<S>>,
            &'a P,
            &'a mut R,
        ),
    ) -> Self {
        let start = policy
            .instruments
            .enter(crate::stops::constants::BIND.into());
        let file = Self(DecisionFile {
            policy,
            prefix,
            buffers: buffers.0,
            inputs,
            resources,
        });
        policy.instruments.leave(start, &[]);
        file
    }
}
impl<
    I: Instruments,
    Prefix: PrefixServicePort,
    E: EvaluationBindingServicePort + ScalarBindingsServicePort<Selection: ScalarSelectionServicePort>,
    B: SetsBindingServicePort,
    S: Tables,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
> ProofServicePort for DecisionService<DecisionFile<'_, I, E, B, Prefix, FileBuffers<S>, P, R>>
{
    /// Stop only when an existing result is logically or physically empty.
    fn stored_stop(&self, node: PlanNodeId) -> StopAnswer {
        match StorageTable::from((&self.0.buffers.scratch, node)).0 {
            NodeTable::Empty => StopAnswer::Empty,
            NodeTable::Materialized(table)
                if usize::from(self.0.buffers.store.read(table.as_ref()).rows()) == 0 =>
            {
                StopAnswer::Empty
            }
            NodeTable::Absent | NodeTable::Materialized(_) => StopAnswer::Proceed,
        }
    }
    /// Preceding producers form a DAG. Cache per-file stop answers in O(1); any overwrite of a
    /// previously populated slot (`replace_frame` / `replace` / `seed`) advances `known_epoch`.
    fn known(&mut self, program: &PreparedProgram, node: PlanNodeId, file: CellWord) -> StopAnswer {
        let index = NodeAddress::from(node).0;
        let Some(bound) = program.as_ref().nodes.get(index) else {
            return StopAnswer::Proceed;
        };
        match StorageTable::from((&self.0.buffers.scratch, node)).0 {
            NodeTable::Empty => return StopAnswer::Empty,
            NodeTable::Materialized(table) => {
                return if usize::from(StoredReadServicePort::rows(
                    &self.0.buffers.store.read(table.as_ref()),
                )) == 0
                {
                    StopAnswer::Empty
                } else {
                    StopAnswer::Proceed
                };
            }
            NodeTable::Absent => {}
        }
        if bound.lifetime == StepScope::CrossFile || bound.fault.is_some() {
            return StopAnswer::Proceed;
        }
        let (cached, try_prefix) = {
            let state = &self.0.buffers.scratch;
            let entry = state
                .known
                .get(index)
                .copied()
                .filter(|item| item.epoch == state.known_epoch);
            let prefix_eligible = state.prefix.as_deref().is_some_and(|prefix| {
                prefix.suspended_depth.0 == 0
                    && prefix.evaluated_fingerprint == program.as_ref().prefix.fingerprint
            }) && program
                .as_ref()
                .prefix
                .node_to_matcher
                .get(index)
                .is_some_and(Option::is_some);
            (entry, prefix_eligible)
        };
        if cached.is_some_and(|entry| entry.answer == StopAnswer::Empty) {
            return StopAnswer::Empty;
        }
        if try_prefix
            && Prefix::File::from((
                self.0.prefix,
                FrameLoan(&mut *self.0.buffers),
                self.0.inputs,
                &mut *self.0.resources,
            ))
            .probe_active_matcher(program, node)
                == Presence::Present
        {
            return StopAnswer::Empty;
        }
        if let Some(entry) = cached {
            let after = &self.0.buffers.scratch;
            let deps = bound.profile.relation_deps;
            let mask_clean =
                (deps.mask.0 & (after.empty_fills_mask.0 ^ entry.seen_empty_mask.0)) == 0;
            let overflow_clean = deps.overflow == RelationOverflow::Bounded
                || entry.seen_overflow == after.empty_fills_overflow;
            if mask_clean && overflow_clean {
                return StopAnswer::Proceed;
            }
        }
        let decision = self.uncached(program, bound, file);
        let writable = &mut self.0.buffers.scratch;
        let entry = KnownStop {
            epoch: writable.known_epoch,
            seen_empty_mask: writable.empty_fills_mask,
            seen_overflow: writable.empty_fills_overflow,
            answer: decision,
        };
        if let Some(slot) = writable.known.get_mut(index) {
            *slot = entry;
        } else {
            writable.known.resize(
                index,
                KnownStop {
                    epoch: StopEpoch(0),
                    seen_empty_mask: EmptyRelationMask(0),
                    seen_overflow: OverflowEpoch(0),
                    answer: StopAnswer::Proceed,
                },
            );
            writable.known.push(entry);
        }
        decision
    }

    /// Preserve short-circuit order across syntax, file, upstream and relation checks.
    fn uncached(
        &mut self,
        program: &PreparedProgram,
        bound: &BoundNode,
        file: CellWord,
    ) -> StopAnswer {
        let flags = bound.stop_flags;
        let select_mask = StopFlags(STOP_FLAG_KIND.0 | STOP_FLAG_FILE.0 | STOP_FLAG_FACT_WORDS.0);
        let select = if Presence::from(StopMask(flags, select_mask)) == Presence::Present {
            condition(bound)
        } else {
            None
        };
        let fact_mask = StopFlags(STOP_FLAG_BASE_FACT.0 | STOP_FLAG_FACT_WORDS.0);
        let known_empty = (Presence::from(StopMask(flags, STOP_FLAG_KIND)) == Presence::Present
            && select.is_some_and(|test| {
                B::Probe::from((
                    self.0.policy.sets.probe_policy(),
                    self.0.policy.evaluation.selected_functions(),
                    &*self.0.buffers,
                    self.0.inputs,
                ))
                .excludes_kinds(program, bound, test)
                    == StopAnswer::Empty
            }))
            || (Presence::from(StopMask(flags, STOP_FLAG_FILE)) == Presence::Present
                && select.is_some_and(|test| {
                    matches!(
                        self.0.policy.evaluation.evaluation()(self.0.resources).file_rejection(
                            test,
                            file,
                            bound.profile.file_domain
                        ),
                        FileDecision::Rejected(_)
                    )
                }))
            || self.needs_known(program, bound, file) == StopAnswer::Empty
            || (Presence::from(StopMask(flags, fact_mask)) == Presence::Present && {
                let predicate = match select {
                    Some(test) => FactPredicate::Select(
                        test,
                        self.0.resources.find_word([].as_slice().into()),
                    ),
                    None => FactPredicate::Base,
                };
                B::Probe::from((
                    self.0.policy.sets.probe_policy(),
                    self.0.policy.evaluation.selected_functions(),
                    &*self.0.buffers,
                    self.0.inputs,
                ))
                .excludes_facts(program, bound, predicate)
                    == StopAnswer::Empty
            });
        if known_empty {
            StopAnswer::Empty
        } else {
            StopAnswer::Proceed
        }
    }

    /// Check whether required upstream producers are already known empty in this file.
    fn needs_known(
        &mut self,
        program: &PreparedProgram,
        bound: &BoundNode,
        file: CellWord,
    ) -> StopAnswer {
        let empty = match &bound.stop_deps {
            StopDeps::None => false,
            StopDeps::One(id) => self.known(program, *id, file) == StopAnswer::Empty,
            StopDeps::AnyTwo(first, second) => {
                self.known(program, *first, file) == StopAnswer::Empty
                    || self.known(program, *second, file) == StopAnswer::Empty
            }
            StopDeps::AnyMany(ids) => {
                let mut any_empty = false;
                for &id in ids {
                    if self.known(program, id, file) == StopAnswer::Empty {
                        any_empty = true;
                        break;
                    }
                }
                any_empty
            }
            StopDeps::AllOf(ids) => {
                let mut all_empty = !ids.is_empty();
                for &id in ids {
                    if self.known(program, id, file) != StopAnswer::Empty {
                        all_empty = false;
                        break;
                    }
                }
                all_empty
            }
        };
        if empty {
            StopAnswer::Empty
        } else {
            StopAnswer::Proceed
        }
    }

    /// Check precomputed upstream stop dependencies against already-stored per-file tables.
    fn needs_stored(&self, bound: &BoundNode) -> StopAnswer {
        let empty = match &bound.stop_deps {
            StopDeps::None => false,
            StopDeps::One(id) => self.stored_stop(*id) == StopAnswer::Empty,
            StopDeps::AnyTwo(first, second) => {
                self.stored_stop(*first) == StopAnswer::Empty
                    || self.stored_stop(*second) == StopAnswer::Empty
            }
            StopDeps::AnyMany(ids) => ids
                .iter()
                .any(|&id| self.stored_stop(id) == StopAnswer::Empty),
            StopDeps::AllOf(ids) => {
                !ids.is_empty()
                    && ids
                        .iter()
                        .all(|&id| self.stored_stop(id) == StopAnswer::Empty)
            }
        };
        if empty {
            StopAnswer::Empty
        } else {
            StopAnswer::Proceed
        }
    }
}
impl<
    I: Instruments,
    Prefix: PrefixServicePort,
    E: EvaluationBindingServicePort + ScalarBindingsServicePort<Selection: ScalarSelectionServicePort>,
    B: SetsBindingServicePort,
    S: Tables,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
> StopFileServicePort for DecisionService<DecisionFile<'_, I, E, B, Prefix, FileBuffers<S>, P, R>>
{
    type Selection = E::Selection;
    fn stopped(&mut self, program: &PreparedProgram, node: PlanNodeId) -> StopAnswer {
        let instruments = &self.0.policy.instruments;
        let start = instruments.enter(crate::stops::constants::STOP.into());
        // A speculative stop can only act on a node in this program. Demand
        // remains responsible for reporting an invalid plan address.
        let decision = match self.0.inputs.phase() {
            RunPhase::AfterLastFile(_) => StopAnswer::Proceed,
            RunPhase::File(file) => match program.as_ref().nodes.get(NodeAddress::from(node).0) {
                None => StopAnswer::Proceed,
                Some(bound) => match StorageTable::from((&self.0.buffers.scratch, node)).0 {
                    NodeTable::Empty => StopAnswer::Empty,
                    NodeTable::Materialized(table) => {
                        if usize::from(StoredReadServicePort::rows(
                            &self.0.buffers.store.read(table.as_ref()),
                        )) == 0
                        {
                            StopAnswer::Empty
                        } else {
                            StopAnswer::Proceed
                        }
                    }
                    NodeTable::Absent => {
                        if bound.lifetime == StepScope::PerFile && bound.fault.is_none() {
                            if self.needs_stored(bound) == StopAnswer::Empty {
                                StopAnswer::Empty
                            } else {
                                self.known(program, node, file)
                            }
                        } else {
                            match self.known(program, node, file) {
                                StopAnswer::Empty => StopAnswer::Empty,
                                StopAnswer::Proceed => self.needs_stored(bound),
                            }
                        }
                    }
                },
            },
        };
        instruments.outcome(
            crate::stops::constants::STOP.into(),
            match decision {
                StopAnswer::Empty => crate::stops::constants::EMPTY.into(),
                StopAnswer::Proceed => crate::stops::constants::PROCEED.into(),
            },
        );
        instruments.leave(start, &[]);
        decision
    }
}

/// Inspect only a Select's prepared predicate when proving a node empty.
fn condition(bound: &BoundNode) -> Option<&Scalar> {
    let step = bound.binding.as_ref()?;
    match &step.as_ref().0.data {
        BoundOperation::Select(select) => Some(&select.condition),
        BoundOperation::Read
        | BoundOperation::Pattern(_)
        | BoundOperation::Ranks(_)
        | BoundOperation::Columns(_)
        | BoundOperation::Rows(_) => None,
    }
}
