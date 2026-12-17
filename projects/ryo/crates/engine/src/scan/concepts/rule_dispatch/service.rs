// ignore: idiomatic.arch/file-length - Cohesive per-rule dispatch service combining fast-path screening, certified publication, bounded split-rule carry, and file-local rule dispatch for one resolved binding.
//! Constructed [`RuleDispatchService`] owning fast-path screening, certified publication,
//! cut-rule carry, and file-local rule dispatch.
use super::interface::{RuleDispatchServicePort, RuleTurnServicePort};
use super::types::{
    GroupLayoutKey, ResolvedRuleGroup, RuleDispatchState, RuleLoopContext, RuleOutputs, RuleTarget,
};
use crate::answers::interface::{AnswersServicePort, LocationsServicePort};
use crate::answers::types::AnswerPlace;
use crate::answers::types::CertifiedLocationContext;
use crate::completeness::interface::CompletenessServicePort as _;
use crate::completeness::types::NamedPartial;
use crate::file_visit::types::{FrozenScan, GroupKey, GroupWorkerState};
use crate::scan::concepts::crossing_origins::service as crossing_origins;
use crate::scan::concepts::crossing_origins::service::FilteredCrossing;
use crate::scan::concepts::crossing_origins::types::{
    CarryRestriction, CarryTableOwnership, CrossingOutput, CrossingSlot, KeyWordTest,
    NodeColumnRole, NodeKeyFilter, StageCarry,
};
use crate::scan::concepts::file_relations::types::ExtentBounds;
use crate::scan::concepts::outcomes::interface::OutcomesServicePort;
use crate::scan::concepts::outcomes::types::CutCarry;
use crate::scan::concepts::outcomes::types::{QueuedFrontier, QueuedFrontierKind};
use crate::scan::concepts::rule_eval::interface::NodeWorkerServicePort as _;
use crate::scan::concepts::rule_eval::interface::{NodeFactoryServicePort, RuleEvalServicePort};
use crate::scan::concepts::rule_eval::types::{
    LentFile, LocalEmitRequest, MaterializedCut, NodeEvalContext,
};
use crate::scan::constants::{
    MSG_BINDING_MISSING, MSG_BINDING_OUT_OF_RANGE, MSG_TARGET_NOT_PREPARED,
};
use crate::scan::errors::{BindingRefusal, FileRefusal};
use crate::scan::types::CarriedInput;
use crate::scan::types::FileAnswers;
use crate::scan::types::PartialRead;
use crate::scan::types::RuleAnswer;
use crate::scan::types::RuleOutcome;
use crate::scan::types::ScanCounters;
use crate::scan::types::{
    BindingLayout, EnabledRule, FileBytes, FileLanguage, ScanOutcome, ScanPoint, SyntaxGate,
};
use crate::screen::types::LocatedNodesIter;
use crate::screen::types::Verdict;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::Instruments;
use rustc_hash::FxHashSet;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::StepCount;
use ryo_plan::partition::types::{Crossing, CrossingBound, Cut, NodeDemand, RuleCut};
use ryo_programs::bind::types::BoundKey;
use ryo_relations::catalog::types::NodeExtent;
use ryo_relations::cells::types::FileId;
use ryo_symbols::lookup::types::TextBytes;
use ryo_symbols::lookup::types::TextLookup;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{ByteSpan, CellKind, CellWord, Count, Position};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::{FileSummary, Presence};
use std::collections::BTreeMap;

/// Whether a split-rule crossing was proved absent by screening.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CrossingScreen {
    /// Screening proved the crossing produces no rows on this file.
    ScreenedAbsent,
    /// Crossing must be evaluated or checked for shared carry reuse.
    Active,
}

/// Appends `input` into a lazily allocated carried-input list, deferring allocation while every
/// preceding crossing is [`CarriedInput::Empty`].
fn push_carried_input(
    slot: &mut Option<Vec<CarriedInput>>,
    crossing_idx: Count,
    crossing_count: Count,
    input: CarriedInput,
) {
    if let Some(vec) = slot.as_mut() {
        vec.push(input);
    } else if matches!(input, CarriedInput::Block(_)) {
        let mut vec = Vec::with_capacity(usize::from(crossing_count));
        vec.resize(usize::from(crossing_idx), CarriedInput::Empty);
        vec.push(input);
        *slot = Some(vec);
    } else {
        // Keep frontier allocation deferred until a crossing produces at least one row.
    }
}

/// Adds `buffers`' current `step_runs` and `nodes_made` into `counters` before an `ended()` reset.
pub(crate) fn flush_buffer_counts<S, Exec: RunServicePort<S>>(
    buffers: &Exec,
    counters: &mut ScanCounters,
) where
    S: Tables,
{
    let run_counts = buffers.counts();
    counters.step_runs = StepCount::from(
        u64::from(counters.step_runs).saturating_add(u64::from(run_counts.step_runs)),
    );
    counters.nodes_made = StepCount::from(
        u64::from(counters.nodes_made).saturating_add(u64::from(run_counts.nodes_made)),
    );
}

/// Resolves `enabled`'s prepared group, worker group, layout, and dense binding ordinal.
fn resolve_rule_group<'a, 's, S, H, Exec: RunServicePort<S>>(
    enabled: &EnabledRule,
    language: FileLanguage,
    shared: &'s FrozenScan<'s, H>,
    groups: &'a mut BTreeMap<GroupKey, GroupWorkerState<S, Exec>>,
) -> Result<ResolvedRuleGroup<'a, 's, S, Exec>, BindingRefusal>
where
    S: Tables,
{
    let spec = shared
        .bindings
        .get(usize::from(enabled.binding.0))
        .ok_or_else(|| BindingRefusal::from(MSG_BINDING_OUT_OF_RANGE.to_owned()))?;
    let key = GroupKey {
        load: spec.load,
        language,
    };
    let group = shared
        .groups
        .get(&key)
        .ok_or_else(|| BindingRefusal::from(MSG_TARGET_NOT_PREPARED.to_owned()))?;
    let worker_group = groups
        .get_mut(&key)
        .ok_or_else(|| BindingRefusal::from(MSG_TARGET_NOT_PREPARED.to_owned()))?;
    let &binding_num = group
        .place_to_binding
        .get(&enabled.binding)
        .ok_or_else(|| BindingRefusal::from(MSG_BINDING_MISSING.to_owned()))?;
    Ok(ResolvedRuleGroup {
        key,
        layout: spec.layout,
        group,
        worker_group,
        binding_num,
    })
}

/// Result of pre-evaluating a crossing's [`CrossingBound`] before gathering the crossing step.
enum ResolvedBound {
    /// Bound proved zero rows can match; skip gathering the crossing step.
    Empty,
    /// Bound does not filter (either `All` or fallback under partial reads).
    Unfiltered,
    /// Keep only crossing rows whose `column` value lies in the sorted node positions.
    FilterColumn(ColumnNumber, Vec<Position>),
}

/// Constructed sub-service owning per-rule dispatch and an injected node factory.
pub(super) struct RuleDispatchService<Nodes, Publication, I> {
    /// Split frontier publication and accounting.
    frontiers: Publication,
    /// Per-rule operator evaluation sub-service.
    eval: Nodes,
    /// Measuring adapter.
    instruments: I,
}

impl<Nodes, Publication, I> Debug for RuleDispatchService<Nodes, Publication, I> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(RuleDispatchService))
            .finish_non_exhaustive()
    }
}

impl<Nodes, Publication, I> RuleDispatchService<Nodes, Publication, I>
where
    I: Instruments,
{
    /// Constructs a [`RuleDispatchService`] owning the selected nodes, publication and instruments.
    #[must_use = "Store RuleDispatchService inside EvaluationService."]
    pub(super) fn new(nodes: Nodes, frontiers: Publication, instruments: I) -> Self {
        Self {
            frontiers,
            eval: nodes,
            instruments,
        }
    }

    /// Pushes a refused outcome (and a refused frontier when the binding is a cut rule).
    fn record_refused_slot<S>(
        &self,
        enabled: &EnabledRule,
        is_cut: Presence,
        refusal: FileRefusal,
        queued_frontiers: &mut Vec<QueuedFrontier>,
        findings: &mut FileAnswers<S>,
        counters: &mut ScanCounters,
    ) where
        S: Tables,
    {
        counters.refused.increment();
        self.instruments
            .outcome(ScanPoint::RuleEvaluate.into(), ScanOutcome::Refused.into());
        if is_cut == Presence::Present {
            queued_frontiers.push(QueuedFrontier {
                binding: enabled.binding,
                request: enabled.request,
                group: None,
                kind: QueuedFrontierKind::Refused(refusal.clone()),
            });
        }
        findings.rules.push(RuleOutcome {
            binding: enabled.binding,
            answer: RuleAnswer::Refused(refusal),
        });
    }
}

impl<
    S: Tables,
    Nodes: NodeFactoryServicePort<S, I>,
    Publication: OutcomesServicePort,
    I: Instruments,
> RuleDispatchServicePort<S> for RuleDispatchService<Nodes, Publication, I>
{
    fn verdict(&self, verdicts: &[Verdict], index: Count) -> Verdict {
        verdicts
            .get(usize::from(index))
            .copied()
            .unwrap_or(Verdict::Run)
    }
    type Turn<'a, 'data, 'f, 'state, 'scan, F, H, Loc, Exec>
        = RuleTurnSession<'a, 'data, 'f, 'state, 'scan, Nodes, Publication, S, F, H, Loc, I, Exec>
    where
        Self: 'a,
        'data: 'a,
        'state: 'a,
        'scan: 'state,
        'f: 'a,
        S: 'data + 'scan,
        F: FactAccess + 'f,
        H: 'scan,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace + 'a,
        Exec: RunServicePort<S> + 'state;
}

impl<
    'a,
    'data,
    'f,
    'state,
    'scan,
    Nodes,
    Publication,
    S: Tables,
    F: FactAccess,
    H,
    Loc,
    I,
    Exec: RunServicePort<S>,
>
    From<(
        &'a RuleDispatchService<Nodes, Publication, I>,
        &'a RuleLoopContext<'data, S>,
        &'a mut Option<LentFile<'f, F>>,
        &'a mut RuleDispatchState<'state, 'scan, S, H, Exec>,
        &'a mut Loc,
    )>
    for RuleTurnSession<'a, 'data, 'f, 'state, 'scan, Nodes, Publication, S, F, H, Loc, I, Exec>
{
    fn from(
        (dispatch, loop_ctx, lent, state, locate): (
            &'a RuleDispatchService<Nodes, Publication, I>,
            &'a RuleLoopContext<'data, S>,
            &'a mut Option<LentFile<'f, F>>,
            &'a mut RuleDispatchState<'state, 'scan, S, H, Exec>,
            &'a mut Loc,
        ),
    ) -> Self {
        Self {
            dispatch,
            loop_ctx,
            lent,
            state,
            locate,
        }
    }
}

/// A file worker loan scoped to one turn of the dispatch loop.
pub(super) struct RuleTurnSession<
    'a,
    'data,
    'f,
    'state,
    'scan,
    Nodes,
    Publication,
    S: Tables,
    F: FactAccess,
    H,
    Loc,
    I,
    Exec: RunServicePort<S>,
> {
    /// Shared dispatch collaborators.
    pub(super) dispatch: &'a RuleDispatchService<Nodes, Publication, I>,
    /// File inputs and screening verdicts.
    pub(super) loop_ctx: &'a RuleLoopContext<'data, S>,
    /// Optional provider for lazy fills.
    pub(super) lent: &'a mut Option<LentFile<'f, F>>,
    /// Exclusive loan of the worker and publication destinations.
    pub(super) state: &'a mut RuleDispatchState<'state, 'scan, S, H, Exec>,
    /// Span locator for this file.
    pub(super) locate: &'a mut Loc,
}

impl<Nodes, Publication: OutcomesServicePort, S, F, H, Loc, I, Exec: RunServicePort<S>>
    RuleTurnServicePort
    for RuleTurnSession<'_, '_, '_, '_, '_, Nodes, Publication, S, F, H, Loc, I, Exec>
where
    S: Tables,
    Nodes: NodeFactoryServicePort<S, I>,
    F: FactAccess,
    Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    I: Instruments,
{
    fn evaluate_enabled_rule(self, rule_idx: Count, enabled: &EnabledRule) {
        let Self {
            dispatch,
            loop_ctx,
            lent,
            state,
            locate,
        } = self;
        let frame_start = dispatch.instruments.enter(ScanPoint::RuleFrame.into());
        let shared = state.shared.state();
        let known_cut = if shared.cut_bindings.contains(&enabled.binding) {
            Presence::Present
        } else {
            Presence::Absent
        };
        let resolved = match loop_ctx.initial_refusals.get(&rule_idx) {
            Some(refusal) => Err(refusal.clone()),
            None => resolve_rule_group(enabled, loop_ctx.file.language, shared, state.groups)
                .map_err(FileRefusal::Unbound),
        };
        let ResolvedRuleGroup {
            key,
            layout,
            group,
            worker_group,
            binding_num,
        } = match resolved {
            Ok(found) => found,
            Err(refusal) => {
                dispatch.record_refused_slot(
                    enabled,
                    known_cut,
                    refusal,
                    state.queued_frontiers,
                    state.findings,
                    state.counters,
                );
                dispatch.instruments.leave(frame_start, &[]);
                return;
            }
        };

        let layout_partials = match layout {
            BindingLayout::Selected(layout) => loop_ctx
                .populated
                .partials
                .get(&GroupLayoutKey { group: key, layout })
                .map_or(&[][..], Vec::as_slice),
            BindingLayout::NoneNeeded => &[],
        };
        let named = loop_ctx
            .group_named
            .get(&key)
            .into_iter()
            .flat_map(|result| &result.partials)
            .map(|entry| NamedPartial {
                relation: &entry.relation,
                partial: &entry.value,
            });
        let partials = dispatch.eval.classifier().collect_rule_partials(
            &group.bound,
            binding_num,
            layout_partials,
            named,
        );
        let verdict = dispatch.verdict(loop_ctx.verdicts, rule_idx);
        let tree_ref = lent
            .as_ref()
            .map_or(state.empty_tree, |lent_file| lent_file.tree);
        let target = RuleTarget {
            key,
            layout,
            group,
            binding_num,
            enabled,
            verdict,
            is_cut: known_cut,
            loop_ctx,
            tree_ref,
            paths: shared.paths,
            catalog: &shared.catalog,
            reader_store: state.reader_store,
            host_tables: state
                .group_host_tables
                .get(&key)
                .unwrap_or(state.empty_hosts),
            binding_hosted: shared
                .bindings
                .get(usize::from(enabled.binding.0))
                .map_or(&[][..], |spec| spec.hosted.as_ref()),
        };
        let outputs = RuleOutputs {
            group_batches: state.group_batches,
            next_block: state.next_block,
            queued_frontiers: state.queued_frontiers,
            counters: state.counters,
        };
        let answer = ResolvedRule {
            dispatch,
            target: &target,
            lent,
            worker_group,
            locate,
            outputs,
        }
        .evaluate(partials);
        state.findings.rules.push(RuleOutcome {
            binding: enabled.binding,
            answer,
        });
        dispatch.instruments.leave(frame_start, &[]);
    }
}

/// A resolved binding borrows the worker only until this rule returns.
struct ResolvedRule<
    'a,
    'f,
    Nodes,
    Publication,
    S: Tables,
    F: FactAccess,
    Loc,
    I,
    Exec: RunServicePort<S>,
> {
    /// Shared dispatch collaborators.
    dispatch: &'a RuleDispatchService<Nodes, Publication, I>,
    /// Prepared group and binding identity.
    target: &'a RuleTarget<'a, S>,
    /// Optional provider loan for lazy reads.
    lent: &'a mut Option<LentFile<'f, F>>,
    /// Worker buffers and screen scratch.
    worker_group: &'a mut GroupWorkerState<S, Exec>,
    /// Span locator bound to the file.
    locate: &'a mut Loc,
    /// Publication destinations.
    outputs: RuleOutputs<'a, S>,
}

/// Only a rule that survives screening needs the resolved input tables.
struct ActiveRule<
    'a,
    'f,
    Nodes,
    Publication,
    S: Tables,
    F: FactAccess,
    Loc,
    I,
    Exec: RunServicePort<S>,
> {
    /// Resolved rule and its borrowed worker.
    rule: ResolvedRule<'a, 'f, Nodes, Publication, S, F, Loc, I, Exec>,
    /// Immutable file view shared across recursive demands.
    eval_ctx: NodeEvalContext<'a, S>,
    /// Merged plan of this binding.
    plan: &'a PreparedProgram,
}

impl<Nodes, Publication: OutcomesServicePort, S, F, Loc, I, Exec: RunServicePort<S>>
    ResolvedRule<'_, '_, Nodes, Publication, S, F, Loc, I, Exec>
where
    S: Tables,
    Nodes: NodeFactoryServicePort<S, I>,
    F: FactAccess,
    Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    I: Instruments,
{
    /// Run the resolved rule after accounting for the initial coverage.
    fn evaluate(mut self, partials: Vec<PartialRead>) -> RuleAnswer<S> {
        let partials = match self.try_fast_path(partials) {
            Ok(answer) => return answer,
            Err(remaining) => remaining,
        };
        self.outputs.counters.evaluated.increment();
        let target = self.target;
        let project_map: &[_] = match target.layout {
            BindingLayout::Selected(layout) => target
                .loop_ctx
                .populated
                .tables
                .get(&GroupLayoutKey {
                    group: target.key,
                    layout,
                })
                .map_or(&[], Vec::as_slice),
            BindingLayout::NoneNeeded => &[],
        };
        let (named_tables_ref, named_errors_ref): (&[_], &[_]) =
            match target.loop_ctx.group_named.get(&target.key) {
                Some(res) => (res.tables.as_slice(), res.errors.as_slice()),
                None => (&[], &[]),
            };
        let raw_bytes: &[u8] = target.loop_ctx.source_bytes.into();
        let eval_ctx = NodeEvalContext {
            file: target.loop_ctx.file.file,
            path: target.loop_ctx.file.path,
            source_bytes: target.loop_ctx.source_bytes,
            tree: target.tree_ref,
            bounds: ExtentBounds {
                home: target.loop_ctx.file.file,
                elements: Count::from(usize::from(FileSummary::from(target.tree_ref).elements)),
                bytes: Count::from(raw_bytes.len()),
            },
            language_name: target.loop_ctx.language_name,
            walk: &target.group.walk,
            catalog: target.catalog,
            group: target.group,
            reader_store: target.reader_store,
            hosted: target.host_tables,
            binding_hosted: target.binding_hosted,
            named_tables: named_tables_ref,
            named_errors: named_errors_ref,
            project_tables: project_map,
            syntax_rejected: target.loop_ctx.syntax_rejected,
            paths: target.paths,
            file_language: target.key.language,
        };
        let mut active = ActiveRule {
            eval_ctx,
            rule: self,
            plan: ryo_programs::bind::types::BoundPlanView::from(&target.group.bound).0,
        };

        match ryo_programs::bind::types::BoundCutView::from((
            &target.group.bound,
            target.binding_num,
        ))
        .0
        {
            Err(err) => active.refuse_binding(BindingRefusal::from(err.to_string())),
            Ok(RuleCut::Split(split_cut)) => active.evaluate_cut_rule(split_cut, partials),
            Ok(RuleCut::FileLocal) => active.evaluate_local_rule(partials),
            Ok(RuleCut::ProjectOnly) => {
                active.rule.outputs.counters.empty.increment();
                RuleAnswer::Empty {
                    partial: Vec::new(),
                }
            }
        }
    }

    /// Attempts fast-path outcomes (syntax rejection, screen skip, or certified exact candidate).
    fn try_fast_path(
        &mut self,
        partials: Vec<PartialRead>,
    ) -> Result<RuleAnswer<S>, Vec<PartialRead>> {
        let target = self.target;
        let outputs = &mut self.outputs;
        if target.enabled.syntax == SyntaxGate::AcceptedOnly
            && target.loop_ctx.syntax_rejected == Presence::Present
        {
            outputs.counters.skipped.increment();
            self.dispatch
                .instruments
                .outcome(ScanPoint::ScanChecks.into(), ScanOutcome::Skipped.into());
            if target.is_cut == Presence::Present {
                outputs.queued_frontiers.push(QueuedFrontier {
                    binding: target.enabled.binding,
                    request: target.enabled.request,
                    group: Some(target.key),
                    kind: QueuedFrontierKind::SyntaxRejected,
                });
            }
            return Ok(RuleAnswer::SyntaxRejected);
        }
        if target.verdict == Verdict::Skip
            || (target.verdict == Verdict::DeferredEmpty && partials.is_empty())
        {
            outputs.counters.skipped.increment();
            self.dispatch
                .instruments
                .outcome(ScanPoint::ScanChecks.into(), ScanOutcome::Skipped.into());
            if target.is_cut == Presence::Present {
                if partials.is_empty() {
                    self.dispatch
                        .frontiers
                        .witness_empty_request(target.enabled, outputs.queued_frontiers);
                } else {
                    outputs.queued_frontiers.push(QueuedFrontier {
                        binding: target.enabled.binding,
                        request: target.enabled.request,
                        group: Some(target.key),
                        kind: QueuedFrontierKind::Empty {
                            partial: partials.clone(),
                        },
                    });
                }
            }
            return Ok(RuleAnswer::Empty { partial: partials });
        }
        if target.verdict == Verdict::ExactCandidate
            && target.is_cut == Presence::Absent
            && target.layout == BindingLayout::NoneNeeded
            && partials.is_empty()
            && let Some(located) = LocatedNodesIter::from((
                &self.worker_group.screen_scratch,
                &target.group.screens,
                target.binding_num,
            ))
            .next()
        {
            let answer_words = &self.worker_group.answer_words;
            let buffers = &mut self.worker_group.buffers;
            let counters = &mut *outputs.counters;
            let Ok(emit_desc) = ryo_programs::bind::types::BoundEmitView::from((
                &target.group.bound,
                target.binding_num,
            ))
            .0
            else {
                return Err(partials);
            };
            let file_id: FileId = target.loop_ctx.file.file;
            let source_bytes: FileBytes<'_> = target.loop_ctx.source_bytes;
            let ctx = CertifiedLocationContext {
                located,
                subject: emit_desc.subject,
                keys: &emit_desc.key,
                rows: target.enabled.rows,
                file: file_id,
                paths: target.paths,
                tree: target.tree_ref,
            };
            let mut locate = |span| (self.locate)(span, source_bytes);
            let res = LocationsServicePort::publish_locations(
                &mut <Nodes::Publisher as AnswersServicePort>::Locations::from((
                    self.dispatch.eval.publisher(),
                    buffers,
                    &mut locate,
                )),
                answer_words,
                &ctx,
            );
            return Ok(match res {
                Ok(rows) if usize::from(rows.rows()) > 0_usize => {
                    counters.certified.increment();
                    counters.productive.increment();
                    RuleAnswer::Rows {
                        rows,
                        words: answer_words.clone(),
                        partial: Vec::new(),
                    }
                }
                Ok(_) => {
                    counters.certified.increment();
                    counters.empty.increment();
                    RuleAnswer::Empty {
                        partial: Vec::new(),
                    }
                }
                Err(refusal) => {
                    counters.refused.increment();
                    RuleAnswer::Refused(refusal)
                }
            });
        }
        Err(partials)
    }
}

impl<Nodes, Publication: OutcomesServicePort, S, F, Loc, I, Exec: RunServicePort<S>>
    ActiveRule<'_, '_, Nodes, Publication, S, F, Loc, I, Exec>
where
    S: Tables,
    Nodes: NodeFactoryServicePort<S, I>,
    F: FactAccess,
    Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    I: Instruments,
{
    /// Keep lookup failures in the same accounting and frontier stream as dispatch refusals.
    fn refuse_binding(&mut self, reason: BindingRefusal) -> RuleAnswer<S> {
        let refusal = FileRefusal::Unbound(reason);
        let target = self.rule.target;
        self.rule.outputs.counters.refused.increment();
        self.rule
            .dispatch
            .instruments
            .outcome(ScanPoint::RuleEvaluate.into(), ScanOutcome::Refused.into());
        if target.is_cut == Presence::Present {
            self.rule.outputs.queued_frontiers.push(QueuedFrontier {
                binding: target.enabled.binding,
                request: target.enabled.request,
                group: Some(target.key),
                kind: QueuedFrontierKind::Refused(refusal.clone()),
            });
        }
        RuleAnswer::Refused(refusal)
    }

    /// Strict descendants of `seeds` strictly below `limit`, returned sorted and distinct.
    #[must_use = "Use the sorted descendant positions to restrict bounded crossings."]
    fn descendants_of(&self, seeds: &[Position], limit: Position) -> Vec<Position> {
        let limit_raw = u32::from(limit);
        let mut seen: FxHashSet<Position> = FxHashSet::default();
        let mut pending: Vec<Position> = seeds
            .iter()
            .copied()
            .filter(|&pos| u32::from(pos) < limit_raw)
            .collect();
        while let Some(parent) = pending.pop() {
            for child in self
                .rule
                .dispatch
                .eval
                .child_rows(self.eval_ctx.tree, parent)
            {
                if u32::from(child) < limit_raw && seen.insert(child) {
                    pending.push(child);
                }
            }
        }
        let mut out: Vec<Position> = seen.into_iter().collect();
        out.sort_unstable();
        out
    }

    /// Reports whether `partials` is empty, `verdict` permits screen-absent skips, and `crossing_idx`
    /// was proved absent by screening.
    fn crossing_screened_absent(
        &self,
        partials: &[PartialRead],
        crossing_idx: Count,
    ) -> CrossingScreen {
        if partials.is_empty()
            && matches!(
                self.rule.target.verdict,
                Verdict::Absent | Verdict::DeferredEmpty
            )
            && self.rule.worker_group.screen_scratch[self.rule.target.binding_num]
                .get(usize::from(crossing_idx))
                == Some(&Presence::Absent)
        {
            CrossingScreen::ScreenedAbsent
        } else {
            CrossingScreen::Active
        }
    }

    /// Stages one gathered crossing result (or records a shared empty) and updates `inputs_carried`.
    fn record_gathered_crossing(
        &mut self,
        crossing: &Crossing,
        reg_out: Option<CrossingOutput>,
        partials: &[PartialRead],
        gathered: Option<FilteredCrossing<S::Table>>,
    ) -> CarriedInput {
        if let Some(FilteredCrossing {
            table,
            rows: rc,
            ownership,
        }) = gathered
        {
            let restriction = if partials.is_empty() {
                CarryRestriction::Unrestricted
            } else {
                CarryRestriction::Restricted
            };
            let batch = self
                .rule
                .outputs
                .group_batches
                .entry(self.rule.target.key)
                .or_default();
            batch.stage_entry(
                StageCarry {
                    output: reg_out,
                    restriction,
                    table,
                    row_count: rc,
                    retained: &crossing.columns.0,
                    ownership,
                },
                self.rule.outputs.next_block,
            )
        } else {
            if partials.is_empty()
                && let Some(out_id) = reg_out
            {
                self.rule
                    .outputs
                    .group_batches
                    .entry(self.rule.target.key)
                    .or_default()
                    .record_shared_empty(out_id);
            }
            CarriedInput::Empty
        }
    }

    /// Reborrow the worker for one node while keeping recursive demands independent.
    fn node_execution(&mut self) -> impl RuleEvalServicePort<S> {
        Nodes::Worker::new(
            &self.rule.dispatch.eval,
            &self.eval_ctx,
            self.rule.worker_group,
            self.rule.lent,
            self.rule.locate,
        )
    }

    /// Evaluates all crossing steps of one split cut rule, staging blocks and queueing its frontier.
    fn evaluate_cut_rule(
        &mut self,
        split_cut: &Cut,
        mut partials: Vec<PartialRead>,
    ) -> RuleAnswer<S> {
        let target = self.rule.target;
        let instruments = &self.rule.dispatch.instruments;
        let bound_crossings = match ryo_programs::bind::types::BoundCrossingsView::from((
            &target.group.bound,
            target.binding_num,
        ))
        .0
        {
            Ok(crossings) => crossings,
            Err(err) => {
                return self.refuse_binding(BindingRefusal::from(err.to_string()));
            }
        };
        let carry_start = instruments.enter(ScanPoint::RuleCarry.into());
        let crossing_count = Count::from(split_cut.crossing.len());
        let mut inputs_carried: Option<Vec<CarriedInput>> = None;
        let mut carry_error: Option<FileRefusal> = None;

        let all_screened_absent = !split_cut.crossing.is_empty()
            && (0_usize..usize::from(crossing_count)).all(|idx| {
                self.crossing_screened_absent(&partials, Count::from(idx))
                    == CrossingScreen::ScreenedAbsent
            });

        if !all_screened_absent {
            for (c_idx, crossing) in split_cut.crossing.iter().enumerate() {
                let crossing_ord = Count::from(c_idx);
                if self.crossing_screened_absent(&partials, crossing_ord)
                    == CrossingScreen::ScreenedAbsent
                {
                    push_carried_input(
                        &mut inputs_carried,
                        crossing_ord,
                        crossing_count,
                        CarriedInput::Empty,
                    );
                    continue;
                }
                let reg_out = target.group.crossings.output_of(CrossingSlot {
                    binding: target.binding_num,
                    index: crossing_ord,
                });
                if partials.is_empty()
                    && let Some(out_id) = reg_out
                    && let Some(existing) = self
                        .rule
                        .outputs
                        .group_batches
                        .get(&target.key)
                        .and_then(|batch| batch.shared_input(out_id))
                {
                    push_carried_input(&mut inputs_carried, crossing_ord, crossing_count, existing);
                    continue;
                }
                let bound_keys = bound_crossings
                    .get(c_idx)
                    .map_or(&[][..], |bc| bc.keys.as_ref());
                let gather_start = instruments.enter(ScanPoint::CarryGather.into());
                let eval_res = self.gather_crossing(crossing, bound_keys, &mut partials);
                instruments.leave(gather_start, &[]);
                match eval_res {
                    Ok(gathered) => {
                        let input =
                            self.record_gathered_crossing(crossing, reg_out, &partials, gathered);
                        push_carried_input(
                            &mut inputs_carried,
                            crossing_ord,
                            crossing_count,
                            input,
                        );
                    }
                    Err(refusal) => {
                        flush_buffer_counts(
                            &self.rule.worker_group.buffers,
                            self.rule.outputs.counters,
                        );
                        self.rule.worker_group.buffers.ended();
                        self.rule.worker_group.buffers.request_ended();
                        carry_error = Some(refusal);
                        break;
                    }
                }
            }
        }
        instruments.outcome(
            ScanPoint::RuleCarry.into(),
            carry_outcome(carry_error.as_ref(), &partials).into(),
        );
        instruments.leave(carry_start, &[]);

        let carry = match (carry_error, inputs_carried) {
            (Some(error), _) => CutCarry::Refused(error),
            (None, Some(inputs)) => CutCarry::Rows(inputs),
            (None, None) => CutCarry::Empty,
        };
        match self.rule.dispatch.frontiers.finish_cut_rule_frontier(
            target.enabled,
            target.key,
            carry,
            partials,
            self.rule.outputs.queued_frontiers,
            self.rule.outputs.counters,
        ) {
            Ok(partial) => RuleAnswer::Empty { partial },
            Err(refusal) => RuleAnswer::Refused(refusal),
        }
    }

    /// Evaluates one crossing step, enforcing its [`CrossingBound`] and [`BoundKey`] filters
    /// whenever local coverage is complete.
    fn gather_crossing(
        &mut self,
        crossing: &Crossing,
        bound_keys: &[BoundKey],
        partials: &mut Vec<PartialRead>,
    ) -> Result<Option<FilteredCrossing<S::Table>>, FileRefusal> {
        let node = ryo_programs::bind::types::BoundNodeView::from((
            &self.rule.target.group.bound,
            self.rule.target.binding_num,
            crossing.step,
        ))
        .0
        .map_err(|err| FileRefusal::Unbound(BindingRefusal::from(err.to_string())))?;
        if partials.is_empty()
            && self.eval_ctx.syntax_rejected == Presence::Absent
            && matches!(
                self.rule.worker_group.buffers.table(node),
                ryo_operators::run::types::NodeTable::Empty
            )
        {
            return Ok(None);
        }
        let shape = ryo_operators::prepare::types::PreparedNode::from((self.plan, node)).shape;
        let key_filter = if partials.is_empty() {
            match self.resolve_crossing_bound(shape, &crossing.bound, partials)? {
                ResolvedBound::Empty => return Ok(None),
                ResolvedBound::Unfiltered => None,
                ResolvedBound::FilterColumn(col, nodes) => Some((col, nodes)),
            }
        } else {
            None
        };
        let Some(MaterializedCut { table, rows }) =
            self.node_execution().evaluate_cut_step(node, partials)?
        else {
            return Ok(None);
        };
        if usize::from(rows) == 0_usize {
            return Ok(None);
        }
        if !partials.is_empty() {
            return Ok(Some(FilteredCrossing {
                table,
                rows,
                ownership: CarryTableOwnership::Borrowed,
            }));
        }
        let active_key_filter = key_filter.as_ref().map(|(col, nodes)| NodeKeyFilter {
            column: *col,
            allowed: nodes.as_slice(),
        });
        Ok(crossing_origins::filter_crossing_table(
            self.eval_ctx.reader_store,
            &mut self.rule.worker_group.buffers,
            shape,
            table,
            rows,
            active_key_filter,
            bound_keys,
        ))
    }

    /// Resolves a crossing's [`CrossingBound`] into an optional `(column, sorted_nodes)` filter
    /// or an early `Empty` proof before evaluating the crossing step itself.
    fn resolve_crossing_bound(
        &mut self,
        crossing_shape: &Shape,
        bound: &CrossingBound,
        partials: &mut Vec<PartialRead>,
    ) -> Result<ResolvedBound, FileRefusal> {
        match bound {
            CrossingBound::All => Ok(ResolvedBound::Unfiltered),
            CrossingBound::BelowAncestorDomain(domain_step) => {
                let domain_node = ryo_programs::bind::types::BoundNodeView::from((
                    &self.rule.target.group.bound,
                    self.rule.target.binding_num,
                    *domain_step,
                ))
                .0
                .map_err(|err| FileRefusal::Unbound(BindingRefusal::from(err.to_string())))?;
                let domain_shape =
                    ryo_operators::prepare::types::PreparedNode::from((self.plan, domain_node))
                        .shape;
                let Some(id_col) =
                    crossing_origins::find_node_column(domain_shape, NodeColumnRole::Id)
                else {
                    return Ok(ResolvedBound::Unfiltered);
                };
                let Some(child_col) =
                    crossing_origins::find_node_column(crossing_shape, NodeColumnRole::Child)
                        .or_else(|| {
                            Shape::as_ref(crossing_shape)
                                .get(1_usize)
                                .filter(|col| col.kind == CellKind::Node)
                                .map(|_| ColumnNumber::from(1_u32))
                        })
                else {
                    return Ok(ResolvedBound::Unfiltered);
                };
                let Some(MaterializedCut { table, rows }) = self
                    .node_execution()
                    .evaluate_cut_step(domain_node, partials)?
                else {
                    return Ok(if partials.is_empty() {
                        ResolvedBound::Empty
                    } else {
                        ResolvedBound::Unfiltered
                    });
                };
                if !partials.is_empty() {
                    return Ok(ResolvedBound::Unfiltered);
                }
                if usize::from(rows) == 0_usize {
                    return Ok(ResolvedBound::Empty);
                }
                let limit =
                    crossing_origins::extent_limit(self.eval_ctx.tree, NodeExtent::Embedded);
                let seeds = crossing_origins::extract_filtered_node_ids(
                    self.eval_ctx.reader_store,
                    &table,
                    rows,
                    id_col,
                    &[],
                    limit,
                );
                let descendants = self.descendants_of(&seeds, limit);
                if descendants.is_empty() {
                    Ok(ResolvedBound::Empty)
                } else {
                    Ok(ResolvedBound::FilterColumn(child_col, descendants))
                }
            }
            CrossingBound::KeyedBy { column, nodes } => {
                let demanded = self.eval_node_demand(nodes, partials)?;
                if !partials.is_empty() {
                    return Ok(ResolvedBound::Unfiltered);
                }
                if demanded.is_empty() {
                    Ok(ResolvedBound::Empty)
                } else {
                    Ok(ResolvedBound::FilterColumn(*column, demanded))
                }
            }
            CrossingBound::Reachable(nodes) => {
                let Some(id_col) =
                    crossing_origins::find_node_column(crossing_shape, NodeColumnRole::Id)
                else {
                    return Ok(ResolvedBound::Unfiltered);
                };
                let demanded = self.eval_node_demand(nodes, partials)?;
                if !partials.is_empty() {
                    return Ok(ResolvedBound::Unfiltered);
                }
                if demanded.is_empty() {
                    Ok(ResolvedBound::Empty)
                } else {
                    Ok(ResolvedBound::FilterColumn(id_col, demanded))
                }
            }
        }
    }

    /// Evaluates a [`NodeDemand`] tree in the current file, returning sorted distinct node positions.
    fn eval_node_demand(
        &mut self,
        demand: &NodeDemand,
        partials: &mut Vec<PartialRead>,
    ) -> Result<Vec<Position>, FileRefusal> {
        let mut out = match demand {
            NodeDemand::Column { step, column, keys } => {
                let step_node = ryo_programs::bind::types::BoundNodeView::from((
                    &self.rule.target.group.bound,
                    self.rule.target.binding_num,
                    *step,
                ))
                .0
                .map_err(|err| FileRefusal::Unbound(BindingRefusal::from(err.to_string())))?;
                let Some(MaterializedCut { table, rows }) = self
                    .node_execution()
                    .evaluate_cut_step(step_node, partials)?
                else {
                    return Ok(Vec::new());
                };
                if !partials.is_empty() || usize::from(rows) == 0_usize {
                    return Ok(Vec::new());
                }
                let mut key_words = Vec::with_capacity(keys.len());
                for key in keys {
                    match self.rule.dispatch.eval.find_word(
                        &self.rule.worker_group.dictionary,
                        TextBytes::from(&key.text),
                    ) {
                        TextLookup::Found(word) => {
                            key_words.push(KeyWordTest {
                                column: key.column,
                                word: CellWord::from(u64::from(u32::from(word))),
                            });
                        }
                        TextLookup::Missing => return Ok(Vec::new()),
                    }
                }
                let limit =
                    crossing_origins::extent_limit(self.eval_ctx.tree, NodeExtent::Embedded);
                crossing_origins::extract_filtered_node_ids(
                    self.eval_ctx.reader_store,
                    &table,
                    rows,
                    *column,
                    &key_words,
                    limit,
                )
            }
            NodeDemand::Children(inner, extent) => {
                let parents = self.eval_node_demand(inner, partials)?;
                if !partials.is_empty() || parents.is_empty() {
                    return Ok(Vec::new());
                }
                let limit_raw =
                    u32::from(crossing_origins::extent_limit(self.eval_ctx.tree, *extent));
                let mut rows = Vec::new();
                for parent in parents {
                    for child in self
                        .rule
                        .dispatch
                        .eval
                        .child_rows(self.eval_ctx.tree, parent)
                    {
                        if u32::from(child) < limit_raw {
                            rows.push(child);
                        }
                    }
                }
                rows
            }
            NodeDemand::Below(inner, extent) => {
                let from = self.eval_node_demand(inner, partials)?;
                if !partials.is_empty() || from.is_empty() {
                    return Ok(Vec::new());
                }
                let limit = crossing_origins::extent_limit(self.eval_ctx.tree, *extent);
                self.descendants_of(&from, limit)
            }
            NodeDemand::Above(inner, extent) => {
                let from = self.eval_node_demand(inner, partials)?;
                if !partials.is_empty() || from.is_empty() {
                    return Ok(Vec::new());
                }
                let limit = crossing_origins::extent_limit(self.eval_ctx.tree, *extent);
                crossing_origins::ancestors_of(self.eval_ctx.tree, &from, limit)
            }
            NodeDemand::Union(parts) => {
                let mut all = Vec::new();
                for part in parts {
                    let sub = self.eval_node_demand(part, partials)?;
                    if !partials.is_empty() {
                        return Ok(Vec::new());
                    }
                    all.extend(sub);
                }
                all
            }
        };
        out.sort_unstable();
        out.dedup();
        Ok(out)
    }

    /// Evaluates and publishes one file-local rule emit node.
    fn evaluate_local_rule(&mut self, partials: Vec<PartialRead>) -> RuleAnswer<S> {
        let target = self.rule.target;
        let instruments = &self.rule.dispatch.instruments;
        let rule_eval_start = instruments.enter(ScanPoint::RuleEvaluate.into());
        let emit_desc = match ryo_programs::bind::types::BoundEmitView::from((
            &target.group.bound,
            target.binding_num,
        ))
        .0
        {
            Ok(emit) => emit,
            Err(err) => {
                let answer = self.refuse_binding(BindingRefusal::from(err.to_string()));
                instruments.leave(rule_eval_start, &[]);
                return answer;
            }
        };
        let local_req = LocalEmitRequest {
            emit_desc,
            rows: target.enabled.rows,
            partials,
        };
        let evaluated = self.node_execution().evaluate_local_emit(local_req);
        let ans = match evaluated {
            Err(refusal) => {
                flush_buffer_counts(&self.rule.worker_group.buffers, self.rule.outputs.counters);
                self.rule.worker_group.buffers.ended();
                self.rule.worker_group.buffers.request_ended();
                self.rule.outputs.counters.refused.increment();
                instruments.outcome(ScanPoint::RuleEvaluate.into(), ScanOutcome::Refused.into());
                RuleAnswer::Refused(refusal)
            }
            Ok(local_ans) => {
                let (bucket, label) = match &local_ans {
                    RuleAnswer::Rows { .. } => (
                        &mut self.rule.outputs.counters.productive,
                        ScanOutcome::Productive,
                    ),
                    RuleAnswer::Empty { .. } | RuleAnswer::SyntaxRejected => {
                        (&mut self.rule.outputs.counters.empty, ScanOutcome::Empty)
                    }
                    RuleAnswer::Refused(_) => (
                        &mut self.rule.outputs.counters.refused,
                        ScanOutcome::Refused,
                    ),
                };
                bucket.increment();
                instruments.outcome(ScanPoint::RuleEvaluate.into(), label.into());
                local_ans
            }
        };
        instruments.leave(rule_eval_start, &[]);
        ans
    }
}

/// Refusal takes precedence because no carried rows or partial reads are published on error.
pub(super) fn carry_outcome(error: Option<&FileRefusal>, partials: &[PartialRead]) -> ScanOutcome {
    match (error, partials) {
        (Some(_), _) => ScanOutcome::Refused,
        (None, []) => ScanOutcome::Complete,
        (None, _) => ScanOutcome::Partial,
    }
}
