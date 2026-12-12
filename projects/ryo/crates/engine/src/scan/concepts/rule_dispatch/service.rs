// ignore: idiomatic.arch/file-length - Cohesive per-rule dispatch service combining fast-path screening, certified publication, bounded split-rule carry, and file-local rule dispatch under one RuleDispatchService impl.
//! Constructed [`RuleDispatchService`] owning fast-path screening, certified publication,
//! cut-rule carry, and file-local rule dispatch.

use super::types::{
    GroupLayoutKey, QueuedFrontier, QueuedFrontierKind, ResolvedRuleGroup, RuleDispatchState,
    RuleLoopContext, RuleMutable, RuleTarget,
};
use crate::scan::concepts::answers::service::publish_certified;
use crate::scan::concepts::answers::types::{
    AnswerPlace, CertifiedOutputContext, CertifiedPublish,
};
use crate::scan::concepts::crossing_origins::service::{
    FilteredCrossing, ancestors_of, descendants_of, extent_limit, extract_filtered_node_ids,
    filter_crossing_table, find_node_column,
};
use crate::scan::concepts::crossing_origins::types::{
    CarriedInput, CarryRestriction, CarryTableOwnership, CrossingSlot, KeyWordTest, NodeColumnRole,
    NodeKeyFilter, StageCarry,
};
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_relations::types::ExtentBounds;
use crate::scan::concepts::file_visit::types::{FrozenScan, GroupKey, GroupWorkerState};
use crate::scan::concepts::outcomes::types::{
    FileAnswers, PartialRead, RuleAnswer, RuleCount, RuleOutcome, ScanCounters,
};
use crate::scan::concepts::rule_eval::service::RuleEvalService;
use crate::scan::concepts::rule_eval::types::{
    LentFile, LocalEmitRequest, MaterializedCut, NodeEvalContext, NodeRunRequest,
};
use crate::scan::constants::{
    MSG_BINDING_MISSING, MSG_BINDING_OUT_OF_RANGE, MSG_TARGET_NOT_PREPARED,
};
use crate::scan::errors::{BindingRefusal, FileRefusal};
use crate::scan::types::{
    BindingLayout, EnabledRule, FileBytes, FileLanguage, ScanOutcome, ScanPoint, SyntaxGate,
};
use crate::screen::types::Verdict;
use instrumentation::Instruments;
use ryo_operators::{FileBuffers, OperatorCatalog, PreparedProgram, Run, StepCount};
use ryo_plan::{Crossing, CrossingBound, Cut, NodeDemand, RuleCut};
use ryo_programs::BoundKey;
use ryo_relations::{FileId, NodeExtent};
use ryo_symbols::{Lookup as _, TextLookup};
use ryo_table::{
    ByteSpan, CellKind, CellWord, ColumnNumber, Count, Position, Shape, StoredRead as _, Tables,
};
use ryo_tree::{Presence, TreeRead as _};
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

/// Reports whether `partials` is empty, `verdict` permits screen-absent skips, and `crossing_idx`
/// was proved absent by screening.
fn crossing_screened_absent<S, P, O>(
    target: &RuleTarget<'_, S, P, O>,
    partials: &[PartialRead],
    worker_group: &GroupWorkerState<S>,
    crossing_idx: Count,
) -> CrossingScreen
where
    S: Tables,
{
    if partials.is_empty()
        && matches!(target.verdict, Verdict::Absent | Verdict::DeferredEmpty)
        && worker_group
            .screen_scratch
            .absent(target.binding_num)
            .get(usize::from(crossing_idx))
            == Some(&Presence::Absent)
    {
        CrossingScreen::ScreenedAbsent
    } else {
        CrossingScreen::Active
    }
}

/// Stages one gathered crossing result (or records a shared empty) and updates `inputs_carried`.
fn record_gathered_crossing<S, P, O, Loc>(
    target: &RuleTarget<'_, S, P, O>,
    crossing: &Crossing,
    reg_out: Option<crate::scan::concepts::crossing_origins::types::CrossingOutput>,
    partials: &[PartialRead],
    gathered: Option<FilteredCrossing<S::Table>>,
    muts: &mut RuleMutable<'_, S, Loc>,
) -> CarriedInput
where
    S: Tables,
{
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
        let batch = muts.group_batches.entry(target.key).or_default();
        batch.stage_entry(
            StageCarry {
                output: reg_out,
                restriction,
                table,
                row_count: rc,
                retained: &crossing.columns.0,
                ownership,
            },
            muts.next_block,
        )
    } else {
        if partials.is_empty()
            && let Some(out_id) = reg_out
        {
            muts.group_batches
                .entry(target.key)
                .or_default()
                .record_shared_empty(out_id);
        }
        CarriedInput::Empty
    }
}

/// Finalizes counters, queues a non-empty or partial/refused [`QueuedFrontier`] (leaving
/// partial-free empty cut frontiers implicit), and returns its local [`RuleAnswer`].
fn finish_cut_rule_frontier<S, P, O, Loc>(
    target: &RuleTarget<'_, S, P, O>,
    carry_error: Option<FileRefusal>,
    inputs_carried: Option<Vec<CarriedInput>>,
    partials: Vec<PartialRead>,
    muts: &mut RuleMutable<'_, S, Loc>,
) -> RuleAnswer<S>
where
    S: Tables,
{
    let (frontier_kind, answer) = if let Some(refusal) = carry_error {
        inc_rule(&mut muts.counters.refused);
        (
            Some(QueuedFrontierKind::Refused(refusal.clone())),
            RuleAnswer::Refused(refusal),
        )
    } else {
        let kind = if let Some(inputs) = inputs_carried {
            inc_rule(&mut muts.counters.productive);
            let frontier_partials = if partials.is_empty() {
                Vec::new()
            } else {
                partials.clone()
            };
            Some(QueuedFrontierKind::Rows {
                inputs,
                partial: frontier_partials,
            })
        } else {
            inc_rule(&mut muts.counters.empty);
            if partials.is_empty() {
                maybe_push_empty_request_witness(target.enabled, muts.queued_frontiers);
                None
            } else {
                Some(QueuedFrontierKind::Empty {
                    partial: partials.clone(),
                })
            }
        };
        (kind, RuleAnswer::Empty { partial: partials })
    };
    if let Some(kind) = frontier_kind {
        muts.queued_frontiers.push(QueuedFrontier {
            binding: target.enabled.binding,
            request: target.enabled.request,
            group: Some(target.key),
            kind,
        });
    }
    answer
}

/// Records at most one partial-free `Empty` witness per `(file, request)` when no frontier has
/// yet been queued for `enabled.request`, so `CrossFile` can distinguish a completed empty scan
/// from an aborted or never-visited file without materializing one slot per empty cut rule.
fn maybe_push_empty_request_witness(
    enabled: &EnabledRule,
    queued_frontiers: &mut Vec<QueuedFrontier>,
) {
    if queued_frontiers
        .iter()
        .any(|queued| queued.request == enabled.request)
    {
        return;
    }
    queued_frontiers.push(QueuedFrontier {
        binding: enabled.binding,
        request: enabled.request,
        group: None,
        kind: QueuedFrontierKind::Empty {
            partial: Vec::new(),
        },
    });
}

/// Helper to increment a [`RuleCount`] by one.
pub(crate) fn inc_rule(count: &mut RuleCount) {
    *count = RuleCount::from(u64::from(*count).saturating_add(1_u64));
}

/// Adds `buffers`' current `step_runs` and `nodes_made` into `counters` before an `ended()` reset.
pub(crate) fn flush_buffer_counts<S>(buffers: &FileBuffers<S>, counters: &mut ScanCounters)
where
    S: Tables,
{
    let run_counts = ryo_operators::run::service::counts(buffers);
    counters.step_runs = StepCount::from(
        u64::from(counters.step_runs).saturating_add(u64::from(run_counts.step_runs)),
    );
    counters.nodes_made = StepCount::from(
        u64::from(counters.nodes_made).saturating_add(u64::from(run_counts.nodes_made)),
    );
}

/// Collects project-layout and declared named partial reads relevant to one enabled binding.
///
/// Catalog relation partials from `FileFactCache` are NOT pre-attached here; they are attributed
/// dynamically per binding in `RuleEvalService` only for catalog relations that this binding
/// actually demands during evaluation, so enabling an unrelated rule cannot alter outcomes.
fn collect_rule_partials<S, P, O>(
    key: GroupKey,
    layout: BindingLayout,
    group: &crate::scan::concepts::file_visit::types::PreparedGroup,
    binding_num: ryo_plan::BindingNumber,
    loop_ctx: &RuleLoopContext<'_, S, P, O>,
) -> Vec<PartialRead>
where
    S: Tables,
{
    let mut partials = Vec::new();
    if let BindingLayout::Selected(layout_idx) = layout
        && let Some(extra) = loop_ctx.populated.partials.get(&GroupLayoutKey {
            group: key,
            layout: layout_idx,
        })
    {
        partials.extend(extra.iter().cloned());
    }
    if let Some(named_res) = loop_ctx.group_named.get(&key)
        && !named_res.partials.is_empty()
    {
        if let Ok(reads) = ryo_programs::reads(&group.bound, binding_num) {
            for entry in &named_res.partials {
                if reads.declared.contains(&entry.relation) {
                    partials.push(entry.value.clone());
                }
            }
        } else {
            partials.extend(named_res.partials.iter().map(|entry| entry.value.clone()));
        }
    }
    partials
}

/// Resolves `enabled`'s prepared group, worker group, layout, and dense binding ordinal.
fn resolve_rule_group<'a, 's, S, H>(
    enabled: &EnabledRule,
    language: FileLanguage,
    shared: &'s FrozenScan<'s, H>,
    groups: &'a mut BTreeMap<GroupKey, GroupWorkerState<S>>,
) -> Result<ResolvedRuleGroup<'a, 's, S>, BindingRefusal>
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

/// Shared immutable context passed through crossing bound resolution and gathering.
struct CrossingEvalCtx<'a, S, P, O>
where
    S: Tables,
{
    /// Target rule metadata and prepared group.
    target: &'a RuleTarget<'a, S, P, O>,
    /// Merged prepared operator graph.
    plan: &'a PreparedProgram,
    /// Per-file evaluation context.
    eval_ctx: &'a NodeEvalContext<'a, S>,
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

/// Constructed sub-service owning per-rule dispatch and its [`RuleEvalService`] child.
pub(crate) struct RuleDispatchService<Runner, Op, I> {
    /// Per-rule operator evaluation sub-service.
    eval: RuleEvalService<Runner, Op, I>,
    /// Measuring adapter.
    instruments: I,
}

impl<Runner, Op, I> core::fmt::Debug for RuleDispatchService<Runner, Op, I> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct(stringify!(RuleDispatchService))
            .finish_non_exhaustive()
    }
}

impl<Runner, Op, I> RuleDispatchService<Runner, Op, I>
where
    Op: OperatorCatalog,
    I: Instruments,
{
    /// Constructs a [`RuleDispatchService`] owning `runner`, `operators`, and `instruments`.
    #[must_use = "Store RuleDispatchService inside EvaluationService."]
    pub(crate) fn new(runner: Runner, operators: Op, instruments: I) -> Self {
        let eval = RuleEvalService::new(runner, operators, instruments.clone());
        Self { eval, instruments }
    }

    /// Evaluates one enabled rule, updating `state`'s findings, carry batches, frontiers, and counters.
    pub(crate) fn evaluate_enabled_rule<S, F, H, P, O, Loc>(
        &self,
        rule_idx: Count,
        enabled: &EnabledRule,
        loop_ctx: &RuleLoopContext<'_, S, P, O>,
        lent: &mut Option<LentFile<'_, F>>,
        state: &mut RuleDispatchState<'_, '_, S, H>,
        locate: &mut Loc,
    ) where
        S: Tables,
        Runner: Run<S>,
        F: FactAccess,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    {
        let frame_start = self.instruments.enter(ScanPoint::RuleFrame.into());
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
                self.record_refused_slot(
                    enabled,
                    known_cut,
                    refusal,
                    state.queued_frontiers,
                    state.findings,
                    state.counters,
                );
                self.instruments.leave(frame_start, &[]);
                return;
            }
        };

        let cov_start = self.instruments.enter(ScanPoint::RuleCoverage.into());
        let partials = collect_rule_partials(key, layout, group, binding_num, loop_ctx);
        self.instruments.leave(cov_start, &[]);

        let is_cut = if matches!(
            ryo_programs::bound_cut(&group.bound, binding_num),
            RuleCut::Split(_)
        ) {
            Presence::Present
        } else {
            Presence::Absent
        };
        let verdict = loop_ctx
            .verdicts
            .get(usize::from(rule_idx))
            .copied()
            .unwrap_or(Verdict::Run);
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
            is_cut,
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
        let mut muts = RuleMutable {
            worker_group,
            locate,
            group_batches: state.group_batches,
            next_block: state.next_block,
            queued_frontiers: state.queued_frontiers,
            counters: state.counters,
        };
        let answer = match self.try_fast_path(&target, partials, &mut muts) {
            Ok(fast_answer) => fast_answer,
            Err(remaining) => self.run_rule_body(&target, remaining, lent, &mut muts),
        };
        state.findings.rules.push(RuleOutcome {
            binding: enabled.binding,
            answer,
        });
        self.instruments.leave(frame_start, &[]);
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
        inc_rule(&mut counters.refused);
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

    /// Attempts fast-path outcomes (syntax rejection, screen skip, or certified exact candidate).
    fn try_fast_path<S, P, O, Loc>(
        &self,
        target: &RuleTarget<'_, S, P, O>,
        partials: Vec<PartialRead>,
        muts: &mut RuleMutable<'_, S, Loc>,
    ) -> Result<RuleAnswer<S>, Vec<PartialRead>>
    where
        S: Tables,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    {
        if target.enabled.syntax == SyntaxGate::AcceptedOnly
            && target.loop_ctx.syntax_rejected == Presence::Present
        {
            inc_rule(&mut muts.counters.skipped);
            self.instruments
                .outcome(ScanPoint::ScanChecks.into(), ScanOutcome::Skipped.into());
            if target.is_cut == Presence::Present {
                muts.queued_frontiers.push(QueuedFrontier {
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
            inc_rule(&mut muts.counters.skipped);
            self.instruments
                .outcome(ScanPoint::ScanChecks.into(), ScanOutcome::Skipped.into());
            if target.is_cut == Presence::Present {
                if partials.is_empty() {
                    maybe_push_empty_request_witness(target.enabled, muts.queued_frontiers);
                } else {
                    muts.queued_frontiers.push(QueuedFrontier {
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
            && let Some(answer) = self.evaluate_certified_candidate(target, muts)
        {
            return Ok(answer);
        }
        Err(partials)
    }

    /// Publishes one screen-certified `ExactCandidate` rule directly from proved tree positions,
    /// returning `None` if no certificate is attached or span/UTF-8/kind validation requires fallback.
    fn evaluate_certified_candidate<S, P, O, Loc>(
        &self,
        target: &RuleTarget<'_, S, P, O>,
        muts: &mut RuleMutable<'_, S, Loc>,
    ) -> Option<RuleAnswer<S>>
    where
        S: Tables,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    {
        let certified = muts
            .worker_group
            .screen_scratch
            .certified(&target.group.screens, target.binding_num)
            .next()?;
        let pub_start = self.instruments.enter(ScanPoint::ScanPublish.into());
        let emit_desc = ryo_programs::bound_emit(&target.group.bound, target.binding_num);
        let plan = ryo_programs::bound_plan(&target.group.bound);
        let shape = ryo_operators::prepare::service::shape(plan, emit_desc.node);
        let file_id: FileId = target.loop_ctx.file.file;
        let source_bytes: FileBytes<'_> = target.loop_ctx.source_bytes;
        let ctx = CertifiedOutputContext {
            certified,
            shape,
            subject: emit_desc.subject,
            keys: &emit_desc.key,
            rows: target.enabled.rows,
            file: file_id,
            paths: target.paths,
            tree: target.tree_ref,
            source_bytes: ryo_language::ByteSlice::from(<&[u8]>::from(source_bytes)),
            kind_words: target.group.kind_words.as_slice(),
            text_kinds: target.group.text_kinds.as_ref(),
            absent: target.group.absent,
            dictionary: &muts.worker_group.dictionary,
        };
        let res = publish_certified(
            &muts.worker_group.answer_words,
            &mut muts.worker_group.buffers,
            &ctx,
            |span| (muts.locate)(span, source_bytes),
        );
        self.instruments.leave(pub_start, &[]);
        match res {
            Ok(CertifiedPublish::Fallback) => None,
            Ok(CertifiedPublish::Published(rows)) if usize::from(rows.rows()) > 0_usize => {
                inc_rule(&mut muts.counters.certified);
                inc_rule(&mut muts.counters.productive);
                self.instruments
                    .outcome(ScanPoint::ScanPublish.into(), ScanOutcome::Certified.into());
                Some(RuleAnswer::Rows {
                    rows,
                    words: muts.worker_group.answer_words.clone(),
                    partial: Vec::new(),
                })
            }
            Ok(CertifiedPublish::Published(_)) => {
                inc_rule(&mut muts.counters.certified);
                inc_rule(&mut muts.counters.empty);
                self.instruments
                    .outcome(ScanPoint::ScanPublish.into(), ScanOutcome::Certified.into());
                Some(RuleAnswer::Empty {
                    partial: Vec::new(),
                })
            }
            Err(refusal) => {
                inc_rule(&mut muts.counters.refused);
                Some(RuleAnswer::Refused(refusal))
            }
        }
    }

    /// Executes a split cut rule or a file-local rule after fast-path screening did not exit,
    /// returning an empty local answer for project-only rules evaluated by `CrossFile`.
    fn run_rule_body<S, F, P, O, Loc>(
        &self,
        target: &RuleTarget<'_, S, P, O>,
        partials: Vec<PartialRead>,
        lent: &mut Option<LentFile<'_, F>>,
        muts: &mut RuleMutable<'_, S, Loc>,
    ) -> RuleAnswer<S>
    where
        S: Tables,
        Runner: Run<S>,
        F: FactAccess,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    {
        inc_rule(&mut muts.counters.evaluated);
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
                elements: Count::from(usize::from(target.tree_ref.element_count())),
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
        let cut = ryo_programs::bound_cut(&target.group.bound, target.binding_num);
        match cut {
            RuleCut::Split(split_cut) => {
                self.evaluate_cut_rule(target, split_cut, partials, &eval_ctx, lent, muts)
            }
            RuleCut::FileLocal => self.evaluate_local_rule(target, partials, &eval_ctx, lent, muts),
            RuleCut::ProjectOnly => {
                inc_rule(&mut muts.counters.empty);
                RuleAnswer::Empty {
                    partial: Vec::new(),
                }
            }
        }
    }

    /// Evaluates all crossing steps of one split cut rule, staging blocks and queueing its frontier.
    fn evaluate_cut_rule<S, F, P, O, Loc>(
        &self,
        target: &RuleTarget<'_, S, P, O>,
        split_cut: &Cut,
        mut partials: Vec<PartialRead>,
        eval_ctx: &NodeEvalContext<'_, S>,
        lent: &mut Option<LentFile<'_, F>>,
        muts: &mut RuleMutable<'_, S, Loc>,
    ) -> RuleAnswer<S>
    where
        S: Tables,
        Runner: Run<S>,
        F: FactAccess,
    {
        let plan = ryo_programs::bound_plan(&target.group.bound);
        let bound_crossings = ryo_programs::crossings(&target.group.bound, target.binding_num);
        let carry_start = self.instruments.enter(ScanPoint::RuleCarry.into());
        let crossing_count = Count::from(split_cut.crossing.len());
        let mut inputs_carried: Option<Vec<CarriedInput>> = None;
        let mut carry_error: Option<FileRefusal> = None;

        let all_screened_absent = !split_cut.crossing.is_empty()
            && (0_usize..usize::from(crossing_count)).all(|idx| {
                crossing_screened_absent(target, &partials, muts.worker_group, Count::from(idx))
                    == CrossingScreen::ScreenedAbsent
            });

        if !all_screened_absent {
            for (c_idx, crossing) in split_cut.crossing.iter().enumerate() {
                let crossing_ord = Count::from(c_idx);
                if crossing_screened_absent(target, &partials, muts.worker_group, crossing_ord)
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
                    && let Some(existing) = muts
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
                let gather_start = self.instruments.enter(ScanPoint::CarryGather.into());
                let crossing_ctx = CrossingEvalCtx {
                    target,
                    plan,
                    eval_ctx,
                };
                let eval_res = self.gather_crossing(
                    &crossing_ctx,
                    crossing,
                    bound_keys,
                    &mut partials,
                    muts.worker_group,
                    lent,
                );
                self.instruments.leave(gather_start, &[]);
                match eval_res {
                    Ok(gathered) => {
                        let input = record_gathered_crossing(
                            target, crossing, reg_out, &partials, gathered, muts,
                        );
                        push_carried_input(
                            &mut inputs_carried,
                            crossing_ord,
                            crossing_count,
                            input,
                        );
                    }
                    Err(refusal) => {
                        flush_buffer_counts(&muts.worker_group.buffers, muts.counters);
                        ryo_operators::run::service::ended(&mut muts.worker_group.buffers);
                        ryo_operators::run::service::request_ended(&mut muts.worker_group.buffers);
                        carry_error = Some(refusal);
                        break;
                    }
                }
            }
        }
        let reach_start = self
            .instruments
            .enter(ScanPoint::RuleReachablePartials.into());
        self.instruments.leave(reach_start, &[]);
        self.instruments.leave(carry_start, &[]);

        finish_cut_rule_frontier(target, carry_error, inputs_carried, partials, muts)
    }

    /// Evaluates one crossing step, enforcing its [`CrossingBound`] and [`BoundKey`] filters
    /// whenever local coverage is complete.
    fn gather_crossing<S, F, P, O>(
        &self,
        cx: &CrossingEvalCtx<'_, S, P, O>,
        crossing: &Crossing,
        bound_keys: &[BoundKey],
        partials: &mut Vec<PartialRead>,
        worker_group: &mut GroupWorkerState<S>,
        lent: &mut Option<LentFile<'_, F>>,
    ) -> Result<Option<FilteredCrossing<S::Table>>, FileRefusal>
    where
        S: Tables,
        Runner: Run<S>,
        F: FactAccess,
    {
        let node = ryo_programs::node(&cx.target.group.bound, cx.target.binding_num, crossing.step);
        if partials.is_empty()
            && cx.eval_ctx.syntax_rejected == Presence::Absent
            && matches!(
                ryo_operators::run::service::table(&worker_group.buffers, node),
                ryo_operators::NodeTable::Empty
            )
        {
            return Ok(None);
        }
        let shape = ryo_operators::prepare::service::shape(cx.plan, node);
        let key_filter = if partials.is_empty() {
            match self.resolve_crossing_bound(
                cx,
                shape,
                &crossing.bound,
                partials,
                worker_group,
                lent,
            )? {
                ResolvedBound::Empty => return Ok(None),
                ResolvedBound::Unfiltered => None,
                ResolvedBound::FilterColumn(col, nodes) => Some((col, nodes)),
            }
        } else {
            None
        };
        let run_req = NodeRunRequest {
            plan: cx.plan,
            node,
            ctx: cx.eval_ctx,
        };
        let Some(MaterializedCut { table, rows }) =
            self.eval
                .evaluate_cut_step(&run_req, partials, worker_group, lent)?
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
        Ok(filter_crossing_table(
            cx.eval_ctx.reader_store,
            &mut worker_group.buffers,
            shape,
            table,
            rows,
            active_key_filter,
            bound_keys,
        ))
    }

    /// Resolves a crossing's [`CrossingBound`] into an optional `(column, sorted_nodes)` filter
    /// or an early `Empty` proof before evaluating the crossing step itself.
    fn resolve_crossing_bound<S, F, P, O>(
        &self,
        cx: &CrossingEvalCtx<'_, S, P, O>,
        crossing_shape: &Shape,
        bound: &CrossingBound,
        partials: &mut Vec<PartialRead>,
        worker_group: &mut GroupWorkerState<S>,
        lent: &mut Option<LentFile<'_, F>>,
    ) -> Result<ResolvedBound, FileRefusal>
    where
        S: Tables,
        Runner: Run<S>,
        F: FactAccess,
    {
        match bound {
            CrossingBound::All => Ok(ResolvedBound::Unfiltered),
            CrossingBound::BelowAncestorDomain(domain_step) => {
                let domain_node =
                    ryo_programs::node(&cx.target.group.bound, cx.target.binding_num, *domain_step);
                let domain_shape = ryo_operators::prepare::service::shape(cx.plan, domain_node);
                let Some(id_col) = find_node_column(domain_shape, NodeColumnRole::Id) else {
                    return Ok(ResolvedBound::Unfiltered);
                };
                let Some(child_col) = find_node_column(crossing_shape, NodeColumnRole::Child)
                    .or_else(|| {
                        ryo_table::table::service::columns(crossing_shape)
                            .get(1_usize)
                            .filter(|col| col.kind == CellKind::Node)
                            .map(|_| ColumnNumber::from(1_u32))
                    })
                else {
                    return Ok(ResolvedBound::Unfiltered);
                };
                let run_req = NodeRunRequest {
                    plan: cx.plan,
                    node: domain_node,
                    ctx: cx.eval_ctx,
                };
                let Some(MaterializedCut { table, rows }) =
                    self.eval
                        .evaluate_cut_step(&run_req, partials, worker_group, lent)?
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
                let limit = extent_limit(cx.eval_ctx.tree, NodeExtent::Embedded);
                let seeds = extract_filtered_node_ids(
                    cx.eval_ctx.reader_store,
                    &table,
                    rows,
                    id_col,
                    &[],
                    limit,
                );
                let descendants = descendants_of(cx.eval_ctx.tree, &seeds, limit);
                if descendants.is_empty() {
                    Ok(ResolvedBound::Empty)
                } else {
                    Ok(ResolvedBound::FilterColumn(child_col, descendants))
                }
            }
            CrossingBound::KeyedBy { column, nodes } => {
                let demanded = self.eval_node_demand(cx, nodes, partials, worker_group, lent)?;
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
                let Some(id_col) = find_node_column(crossing_shape, NodeColumnRole::Id) else {
                    return Ok(ResolvedBound::Unfiltered);
                };
                let demanded = self.eval_node_demand(cx, nodes, partials, worker_group, lent)?;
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
    fn eval_node_demand<S, F, P, O>(
        &self,
        cx: &CrossingEvalCtx<'_, S, P, O>,
        demand: &NodeDemand,
        partials: &mut Vec<PartialRead>,
        worker_group: &mut GroupWorkerState<S>,
        lent: &mut Option<LentFile<'_, F>>,
    ) -> Result<Vec<Position>, FileRefusal>
    where
        S: Tables,
        Runner: Run<S>,
        F: FactAccess,
    {
        let mut out = match demand {
            NodeDemand::Column { step, column, keys } => {
                let step_node =
                    ryo_programs::node(&cx.target.group.bound, cx.target.binding_num, *step);
                let run_req = NodeRunRequest {
                    plan: cx.plan,
                    node: step_node,
                    ctx: cx.eval_ctx,
                };
                let Some(MaterializedCut { table, rows }) =
                    self.eval
                        .evaluate_cut_step(&run_req, partials, worker_group, lent)?
                else {
                    return Ok(Vec::new());
                };
                if !partials.is_empty() || usize::from(rows) == 0_usize {
                    return Ok(Vec::new());
                }
                let mut key_words = Vec::with_capacity(keys.len());
                for key in keys {
                    match worker_group
                        .dictionary
                        .find(ryo_plan::partition::service::bytes(&key.text))
                    {
                        TextLookup::Found(word) => {
                            key_words.push(KeyWordTest {
                                column: key.column,
                                word: CellWord::from(u64::from(u32::from(word))),
                            });
                        }
                        TextLookup::Missing => return Ok(Vec::new()),
                    }
                }
                let limit = extent_limit(cx.eval_ctx.tree, NodeExtent::Embedded);
                extract_filtered_node_ids(
                    cx.eval_ctx.reader_store,
                    &table,
                    rows,
                    *column,
                    &key_words,
                    limit,
                )
            }
            NodeDemand::Children(inner, extent) => {
                let parents = self.eval_node_demand(cx, inner, partials, worker_group, lent)?;
                if !partials.is_empty() || parents.is_empty() {
                    return Ok(Vec::new());
                }
                let limit_raw = u32::from(extent_limit(cx.eval_ctx.tree, *extent));
                let mut rows = Vec::new();
                for parent in parents {
                    for child in cx.eval_ctx.tree.child_rows(parent) {
                        if u32::from(child) < limit_raw {
                            rows.push(child);
                        }
                    }
                }
                rows
            }
            NodeDemand::Below(inner, extent) => {
                let from = self.eval_node_demand(cx, inner, partials, worker_group, lent)?;
                if !partials.is_empty() || from.is_empty() {
                    return Ok(Vec::new());
                }
                let limit = extent_limit(cx.eval_ctx.tree, *extent);
                descendants_of(cx.eval_ctx.tree, &from, limit)
            }
            NodeDemand::Above(inner, extent) => {
                let from = self.eval_node_demand(cx, inner, partials, worker_group, lent)?;
                if !partials.is_empty() || from.is_empty() {
                    return Ok(Vec::new());
                }
                let limit = extent_limit(cx.eval_ctx.tree, *extent);
                ancestors_of(cx.eval_ctx.tree, &from, limit)
            }
            NodeDemand::Union(parts) => {
                let mut all = Vec::new();
                for part in parts {
                    let sub = self.eval_node_demand(cx, part, partials, worker_group, lent)?;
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
    fn evaluate_local_rule<S, F, P, O, Loc>(
        &self,
        target: &RuleTarget<'_, S, P, O>,
        partials: Vec<PartialRead>,
        eval_ctx: &NodeEvalContext<'_, S>,
        lent: &mut Option<LentFile<'_, F>>,
        muts: &mut RuleMutable<'_, S, Loc>,
    ) -> RuleAnswer<S>
    where
        S: Tables,
        Runner: Run<S>,
        F: FactAccess,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    {
        let plan = ryo_programs::bound_plan(&target.group.bound);
        let rule_eval_start = self.instruments.enter(ScanPoint::RuleEvaluate.into());
        let emit_desc = ryo_programs::bound_emit(&target.group.bound, target.binding_num);
        let source_bytes = eval_ctx.source_bytes;
        let local_req = LocalEmitRequest {
            plan,
            emit_desc,
            rows: target.enabled.rows,
            partials,
            ctx: eval_ctx,
        };
        let ans = match self
            .eval
            .evaluate_local_emit(local_req, muts.worker_group, lent, |span| {
                (muts.locate)(span, source_bytes)
            }) {
            Err(refusal) => {
                flush_buffer_counts(&muts.worker_group.buffers, muts.counters);
                ryo_operators::run::service::ended(&mut muts.worker_group.buffers);
                ryo_operators::run::service::request_ended(&mut muts.worker_group.buffers);
                inc_rule(&mut muts.counters.refused);
                self.instruments
                    .outcome(ScanPoint::RuleEvaluate.into(), ScanOutcome::Refused.into());
                RuleAnswer::Refused(refusal)
            }
            Ok(local_ans) => {
                let (bucket, label) = match &local_ans {
                    RuleAnswer::Rows { .. } => {
                        (&mut muts.counters.productive, ScanOutcome::Productive)
                    }
                    RuleAnswer::Empty { .. } | RuleAnswer::SyntaxRejected => {
                        (&mut muts.counters.empty, ScanOutcome::Empty)
                    }
                    RuleAnswer::Refused(_) => (&mut muts.counters.refused, ScanOutcome::Refused),
                };
                inc_rule(bucket);
                self.instruments
                    .outcome(ScanPoint::RuleEvaluate.into(), label.into());
                local_ans
            }
        };
        self.instruments.leave(rule_eval_start, &[]);
        ans
    }
}
