//! Fast-path rule screening, certified publication, cut-rule carry, and partial collection.

use super::types::{GroupLayoutKey, QueuedFrontier, QueuedFrontierKind, RuleLoopContext};
use crate::scan::concepts::answers::service::{CertifiedLocationContext, publish_locations};
use crate::scan::concepts::answers::types::AnswerWords;
use crate::scan::concepts::completeness::service::{EmptinessProof, reachable_partials};
use crate::scan::concepts::crossing_origins::service::{
    CarryBatch, CarryRestriction, CrossingSlot, table_row_count,
};
use crate::scan::concepts::crossing_origins::types::{CarriedBlock, CarriedInput};
use crate::scan::concepts::file_visit::types::{GroupKey, GroupWorkerState, PreparedGroup};
use crate::scan::concepts::outcomes::types::{PartialRead, RuleAnswer, RuleCount, ScanCounters};
use crate::scan::concepts::rule_eval::schema::NodeEvalContext;
use crate::scan::concepts::rule_eval::service::{
    LentFile, NodeRunTarget, run_node_with_optional_restriction,
};
use crate::scan::constants::{
    EXECUTE_CARRY_GATHER, EXECUTE_RULE_CARRY, EXECUTE_RULE_REACHABLE_PARTIALS, EXECUTE_SCAN_CHECKS,
    EXECUTE_SCAN_PUBLISH, OUTCOME_CERTIFIED, OUTCOME_SKIPPED,
};
use crate::scan::errors::FileRefusal;
use crate::scan::types::{BindingLayout, EnabledRule, FileBytes, SyntaxGate};
use crate::screen::types::{LocatedNodes, Verdict};
use instrumentation::Instruments;
use ryo_language::FactSource;
use ryo_operators::{FileBuffers, NodeTable, PreparedProgram, Run, StepCount};
use ryo_plan::{BindingNumber, Cut};
use ryo_relations::{Catalog, FileId};
use ryo_table::{Count, StoredRead as _, Tables};
use ryo_tree::{FileTree, Locate, Presence};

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

/// Pushes a refused outcome (and a refused frontier when the binding is a cut rule).
pub(crate) fn record_refused_slot<Inst, S>(
    instruments: &Inst,
    enabled: &EnabledRule,
    is_cut: Presence,
    refusal: FileRefusal,
    queued_frontiers: &mut Vec<QueuedFrontier>,
    findings: &mut crate::scan::concepts::outcomes::types::FileAnswers<S>,
    counters: &mut ScanCounters,
) where
    Inst: Instruments,
    S: Tables,
{
    inc_rule(&mut counters.refused);
    instruments.outcome(
        crate::scan::constants::EXECUTE_RULE_EVALUATE,
        crate::scan::constants::OUTCOME_REFUSED,
    );
    if is_cut == Presence::Present {
        queued_frontiers.push(QueuedFrontier {
            binding: enabled.binding,
            request: enabled.request,
            group: None,
            kind: QueuedFrontierKind::Refused(refusal.clone()),
        });
    }
    findings
        .rules
        .push(crate::scan::concepts::outcomes::types::RuleOutcome {
            binding: enabled.binding,
            answer: RuleAnswer::Refused(refusal),
        });
}

/// Collects all catalog, project-layout, and named partial reads for one enabled binding.
pub(crate) fn collect_rule_partials<S, P>(
    key: GroupKey,
    layout: BindingLayout,
    worker_group: &GroupWorkerState<S>,
    loop_ctx: &RuleLoopContext<'_, S, P>,
) -> Vec<PartialRead>
where
    S: Tables,
{
    let mut partials = worker_group.fact_cache.partials_snapshot();
    if let BindingLayout::Selected(layout_idx) = layout
        && let Some(extra) = loop_ctx.populated.partials.get(&GroupLayoutKey {
            group: key,
            layout: layout_idx,
        })
    {
        partials.extend(extra.iter().cloned());
    }
    if let Some(named_res) = loop_ctx.group_named.get(&key) {
        partials.extend(named_res.partials.values().cloned());
    }
    partials
}

/// Publishes one screen-certified `ExactCandidate` rule directly from proved tree locations.
#[expect(
    clippy::too_many_arguments,
    reason = "Certified publication updates counters, instruments, buffers, and locator."
)]
pub(crate) fn evaluate_certified_candidate<I, S, L>(
    instruments: &I,
    group: &PreparedGroup,
    binding_num: BindingNumber,
    enabled: &EnabledRule,
    located: LocatedNodes<'_>,
    file_id: FileId,
    paths: &[ryo_language::SourcePath<'_>],
    tree: &FileTree,
    source_bytes: FileBytes<'_>,
    answer_words: &AnswerWords,
    buffers: &mut FileBuffers<S>,
    locator: &mut L,
    counters: &mut ScanCounters,
) -> RuleAnswer<S>
where
    I: Instruments,
    S: Tables,
    L: Locate,
{
    let pub_start = instruments.enter(EXECUTE_SCAN_PUBLISH);
    let emit_desc = ryo_programs::bound_emit(&group.bound, binding_num);
    let ctx = CertifiedLocationContext {
        located,
        subject: emit_desc.subject,
        keys: &emit_desc.key,
        rows: enabled.rows,
        file: file_id,
        paths,
        tree,
        source_bytes,
    };
    let res = publish_locations(answer_words, buffers, &ctx, locator);
    instruments.leave(pub_start, &[]);
    match res {
        Ok(rows) if usize::from(rows.rows()) > 0_usize => {
            inc_rule(&mut counters.certified);
            inc_rule(&mut counters.productive);
            instruments.outcome(EXECUTE_SCAN_PUBLISH, OUTCOME_CERTIFIED);
            RuleAnswer::Rows {
                rows,
                words: answer_words.clone(),
                partial: Vec::new(),
            }
        }
        Ok(_) => {
            inc_rule(&mut counters.certified);
            inc_rule(&mut counters.empty);
            instruments.outcome(EXECUTE_SCAN_PUBLISH, OUTCOME_CERTIFIED);
            RuleAnswer::Empty {
                partial: Vec::new(),
            }
        }
        Err(refusal) => {
            inc_rule(&mut counters.refused);
            RuleAnswer::Refused(refusal)
        }
    }
}

/// Attempts fast-path outcomes (syntax rejection, screen skip, or certified exact candidate).
#[expect(
    clippy::too_many_arguments,
    reason = "Fast-path dispatch checks syntax gate, partials, screening verdict, and certified candidates."
)]
pub(crate) fn try_fast_path<I, S, L, P>(
    instruments: &I,
    key: GroupKey,
    enabled: &EnabledRule,
    verdict: Verdict,
    layout: BindingLayout,
    is_cut: Presence,
    partials: Vec<PartialRead>,
    group: &PreparedGroup,
    binding_num: BindingNumber,
    loop_ctx: &RuleLoopContext<'_, S, P>,
    tree_ref: &FileTree,
    paths: &[ryo_language::SourcePath<'_>],
    worker_group: &mut GroupWorkerState<S>,
    locator: &mut L,
    queued_frontiers: &mut Vec<QueuedFrontier>,
    counters: &mut ScanCounters,
) -> Result<RuleAnswer<S>, Vec<PartialRead>>
where
    I: Instruments,
    S: Tables,
    L: Locate,
{
    if enabled.syntax == SyntaxGate::AcceptedOnly && loop_ctx.syntax_rejected == Presence::Present {
        inc_rule(&mut counters.skipped);
        instruments.outcome(EXECUTE_SCAN_CHECKS, OUTCOME_SKIPPED);
        if is_cut == Presence::Present {
            queued_frontiers.push(QueuedFrontier {
                binding: enabled.binding,
                request: enabled.request,
                group: Some(key),
                kind: QueuedFrontierKind::SyntaxRejected,
            });
        }
        return Ok(RuleAnswer::SyntaxRejected);
    }
    if verdict == Verdict::Skip || (verdict == Verdict::DeferredEmpty && partials.is_empty()) {
        inc_rule(&mut counters.skipped);
        instruments.outcome(EXECUTE_SCAN_CHECKS, OUTCOME_SKIPPED);
        if is_cut == Presence::Present {
            queued_frontiers.push(QueuedFrontier {
                binding: enabled.binding,
                request: enabled.request,
                group: Some(key),
                kind: QueuedFrontierKind::Empty {
                    partial: partials.clone(),
                },
            });
        }
        return Ok(RuleAnswer::Empty { partial: partials });
    }
    if verdict == Verdict::ExactCandidate
        && is_cut == Presence::Absent
        && layout == BindingLayout::NoneNeeded
        && partials.is_empty()
        && let Some(located) = worker_group
            .screen_scratch
            .located(&group.screens, binding_num)
            .next()
    {
        return Ok(evaluate_certified_candidate(
            instruments,
            group,
            binding_num,
            enabled,
            located,
            loop_ctx.file.file,
            paths,
            tree_ref,
            loop_ctx.source_bytes,
            &worker_group.answer_words,
            &mut worker_group.buffers,
            locator,
            counters,
        ));
    }
    Err(partials)
}

/// Evaluates all crossing steps of one split cut rule, staging blocks and queueing its frontier.
#[expect(
    clippy::too_many_arguments,
    reason = "Cut rule evaluation coordinates runner, catalog, instruments, batch, frontiers, and counters."
)]
pub(crate) fn evaluate_cut_rule<Runner, Cat, I, F, S>(
    runner: &Runner,
    catalog: &Cat,
    instruments: &I,
    key: GroupKey,
    plan: &PreparedProgram,
    group: &PreparedGroup,
    binding_num: BindingNumber,
    enabled: &EnabledRule,
    split_cut: &Cut,
    mut partials: Vec<PartialRead>,
    eval_ctx: &NodeEvalContext<'_, S>,
    worker_group: &mut GroupWorkerState<S>,
    lent: &mut Option<LentFile<'_, F>>,
    batch: &mut CarryBatch<S>,
    next_block: &mut CarriedBlock,
    queued_frontiers: &mut Vec<QueuedFrontier>,
    counters: &mut ScanCounters,
) -> RuleAnswer<S>
where
    S: Tables,
    Runner: Run<S>,
    Cat: Catalog,
    I: Instruments,
    F: FactSource + ?Sized,
{
    let carry_start = instruments.enter(EXECUTE_RULE_CARRY);
    let mut inputs_carried = Vec::with_capacity(split_cut.crossing.len());
    let mut carry_error: Option<FileRefusal> = None;

    for (c_idx, crossing) in split_cut.crossing.iter().enumerate() {
        let gather_start = instruments.enter(EXECUTE_CARRY_GATHER);
        let node = ryo_programs::node(&group.bound, binding_num, crossing.step);
        let eval_res = run_node_with_optional_restriction(
            NodeRunTarget {
                runner,
                catalog,
                plan,
                node,
            },
            &mut partials,
            eval_ctx,
            worker_group,
            lent,
            |bufs, _, _| match ryo_operators::run::service::table(bufs, node) {
                NodeTable::Materialized(table) => {
                    let rc = table_row_count(bufs, &table);
                    Some((table, rc))
                }
                NodeTable::Absent | NodeTable::Empty => None,
            },
        );
        instruments.leave(gather_start, &[]);
        match eval_res {
            Ok(Some((table, rc))) => {
                let restriction = if partials.is_empty() {
                    CarryRestriction::Unrestricted
                } else {
                    CarryRestriction::Restricted
                };
                let reg_out = group.crossings.output_of(CrossingSlot {
                    binding: binding_num,
                    index: Count::from(c_idx),
                });
                let input = batch.stage(
                    reg_out,
                    restriction,
                    table,
                    rc,
                    &crossing.columns.0,
                    next_block,
                );
                inputs_carried.push(input);
            }
            Ok(None) => inputs_carried.push(CarriedInput::Empty),
            Err(refusal) => {
                flush_buffer_counts(&worker_group.buffers, counters);
                ryo_operators::run::service::ended(&mut worker_group.buffers);
                ryo_operators::run::service::request_ended(&mut worker_group.buffers);
                carry_error = Some(refusal);
                break;
            }
        }
    }
    let reach_start = instruments.enter(EXECUTE_RULE_REACHABLE_PARTIALS);
    if !partials.is_empty() && carry_error.is_none() {
        let _reached = reachable_partials(
            plan,
            ryo_programs::bound_emit(&group.bound, binding_num).node,
            |_| EmptinessProof::NotProved,
        );
    }
    instruments.leave(reach_start, &[]);
    instruments.leave(carry_start, &[]);

    let (frontier_kind, answer) = if let Some(refusal) = carry_error {
        inc_rule(&mut counters.refused);
        (
            QueuedFrontierKind::Refused(refusal.clone()),
            RuleAnswer::Refused(refusal),
        )
    } else {
        let any_rows = inputs_carried
            .iter()
            .any(|input| matches!(input, CarriedInput::Block(_)));
        let kind = if any_rows {
            inc_rule(&mut counters.productive);
            QueuedFrontierKind::Rows {
                inputs: inputs_carried,
                partial: partials.clone(),
            }
        } else {
            inc_rule(&mut counters.empty);
            QueuedFrontierKind::Empty {
                partial: partials.clone(),
            }
        };
        (kind, RuleAnswer::Empty { partial: partials })
    };
    queued_frontiers.push(QueuedFrontier {
        binding: enabled.binding,
        request: enabled.request,
        group: Some(key),
        kind: frontier_kind,
    });
    answer
}
