//! Single-rule dispatch (`evaluate_enabled_rule`) and local rule execution.

use super::schema::{
    collect_rule_partials, evaluate_cut_rule, flush_buffer_counts, inc_rule, record_refused_slot,
    try_fast_path,
};
use super::types::{GroupLayoutKey, QueuedFrontier, ResolvedRuleGroup, RuleLoopContext};
use crate::scan::concepts::crossing_origins::service::CarryBatch;
use crate::scan::concepts::crossing_origins::types::CarriedBlock;
use crate::scan::concepts::file_relations::types::ExtentBounds;
use crate::scan::concepts::file_visit::types::{
    FrozenScanState, GroupKey, GroupWorkerState, PreparedGroup, ScanScratchCore,
};
use crate::scan::concepts::outcomes::types::{
    FileAnswers, PartialRead, RuleAnswer, RuleOutcome, ScanCounters,
};
use crate::scan::concepts::rule_eval::schema::{NodeEvalContext, publish_local_emit};
use crate::scan::concepts::rule_eval::service::{
    EvalServices, LentFile, NodeRunTarget, run_node_with_optional_restriction,
};
use crate::scan::constants::{
    EXECUTE_RULE_COVERAGE, EXECUTE_RULE_EVALUATE, EXECUTE_RULE_FRAME, MSG_BINDING_MISSING,
    MSG_BINDING_OUT_OF_RANGE, MSG_TARGET_NOT_PREPARED, OUTCOME_EMPTY, OUTCOME_PRODUCTIVE,
    OUTCOME_REFUSED,
};
use crate::scan::errors::{BindingRefusal, FileRefusal};
use crate::scan::types::{BindingLayout, EnabledRule, FileLanguage};
use crate::screen::types::Verdict;
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_language::FactSource;
use ryo_operators::{PreparedProgram, Run};
use ryo_plan::{BindingNumber, RuleCut};
use ryo_relations::Catalog;
use ryo_table::{Count, Tables};
use ryo_tree::{Locate, Presence, TreeRead as _};
use std::collections::BTreeMap;

/// Evaluates and publishes one file-local rule emit node.
#[expect(
    clippy::too_many_arguments,
    reason = "Local rule evaluation updates operator buffers, locator, instruments, and counters."
)]
fn evaluate_local_rule<Pass, Runner, Cat, Inst, F, S, L>(
    services: EvalServices<'_, Pass, Runner, Cat, Inst>,
    plan: &PreparedProgram,
    group: &PreparedGroup,
    binding_num: BindingNumber,
    enabled: &EnabledRule,
    mut partials: Vec<PartialRead>,
    eval_ctx: &NodeEvalContext<'_, S>,
    worker_group: &mut GroupWorkerState<S>,
    locator: &mut L,
    lent: &mut Option<LentFile<'_, F>>,
    counters: &mut ScanCounters,
) -> RuleAnswer<S>
where
    S: Tables,
    L: Locate,
    Runner: Run<S>,
    Cat: Catalog,
    Inst: Instruments,
    F: FactSource + ?Sized,
{
    let rule_eval_start = services.instruments.enter(EXECUTE_RULE_EVALUATE);
    let emit_desc = ryo_programs::bound_emit(&group.bound, binding_num);
    let answer_words = worker_group.answer_words.clone();
    let ans = match run_node_with_optional_restriction(
        NodeRunTarget {
            runner: services.runner,
            catalog: services.catalog,
            plan,
            node: emit_desc.node,
        },
        &mut partials,
        eval_ctx,
        worker_group,
        lent,
        |bufs, dict, active_partials| {
            publish_local_emit(
                services.instruments,
                plan,
                emit_desc,
                enabled.rows,
                active_partials.to_vec(),
                eval_ctx,
                bufs,
                dict,
                &answer_words,
                locator,
            )
        },
    ) {
        Err(refusal) => {
            flush_buffer_counts(&worker_group.buffers, counters);
            ryo_operators::run::service::ended(&mut worker_group.buffers);
            ryo_operators::run::service::request_ended(&mut worker_group.buffers);
            inc_rule(&mut counters.refused);
            services
                .instruments
                .outcome(EXECUTE_RULE_EVALUATE, OUTCOME_REFUSED);
            RuleAnswer::Refused(refusal)
        }
        Ok(local_ans) => {
            let (bucket, label) = match &local_ans {
                RuleAnswer::Rows { .. } => (&mut counters.productive, OUTCOME_PRODUCTIVE),
                RuleAnswer::Empty { .. } | RuleAnswer::SyntaxRejected => {
                    (&mut counters.empty, OUTCOME_EMPTY)
                }
                RuleAnswer::Refused(_) => (&mut counters.refused, OUTCOME_REFUSED),
            };
            inc_rule(bucket);
            services.instruments.outcome(EXECUTE_RULE_EVALUATE, label);
            local_ans
        }
    };
    services.instruments.leave(rule_eval_start, &[]);
    ans
}

/// Executes either a split cut rule or a file-local rule after fast-path screening did not exit.
#[expect(
    clippy::too_many_arguments,
    reason = "Rule execution bridges services, group, worker group, lend, carry batches, frontiers, and counters."
)]
fn run_rule_body<Pass, Runner, Cat, Inst, F, S, L, P>(
    services: EvalServices<'_, Pass, Runner, Cat, Inst>,
    key: GroupKey,
    layout: BindingLayout,
    group: &PreparedGroup,
    binding_num: BindingNumber,
    enabled: &EnabledRule,
    partials: Vec<PartialRead>,
    loop_ctx: &RuleLoopContext<'_, S, P>,
    tree_ref: &ryo_tree::FileTree,
    worker_group: &mut GroupWorkerState<S>,
    core_reader_store: &S,
    core_host_by_number: &FxHashMap<ryo_operators::HostedNumber, Result<S::Table, FileRefusal>>,
    paths: &[ryo_language::SourcePath<'_>],
    locator: &mut L,
    lent: &mut Option<LentFile<'_, F>>,
    group_batches: &mut BTreeMap<GroupKey, CarryBatch<S>>,
    next_block: &mut CarriedBlock,
    queued_frontiers: &mut Vec<QueuedFrontier>,
    counters: &mut ScanCounters,
) -> RuleAnswer<S>
where
    S: Tables,
    L: Locate,
    Runner: Run<S>,
    Cat: Catalog,
    Inst: Instruments,
    F: FactSource + ?Sized,
{
    inc_rule(&mut counters.evaluated);
    let plan = ryo_programs::bound_plan(&group.bound);
    let project_map = match layout {
        BindingLayout::Selected(layout) => loop_ctx
            .populated
            .tables
            .get(&GroupLayoutKey { group: key, layout })
            .unwrap_or(loop_ctx.empty_map),
        BindingLayout::NoneNeeded => loop_ctx.empty_map,
    };
    let (named_tables_ref, named_errors_ref) = match loop_ctx.group_named.get(&key) {
        Some(res) => (&res.tables, &res.errors),
        None => (loop_ctx.empty_map, loop_ctx.empty_err_map),
    };
    let raw_bytes: &[u8] = loop_ctx.source_bytes.into();
    let eval_ctx = NodeEvalContext {
        file: loop_ctx.file.file,
        path: loop_ctx.file.path,
        source_bytes: loop_ctx.source_bytes,
        tree: tree_ref,
        bounds: ExtentBounds {
            home: loop_ctx.file.file,
            elements: Count::from(usize::from(tree_ref.element_count())),
            bytes: Count::from(raw_bytes.len()),
        },
        language_name: loop_ctx.language_name,
        walk: loop_ctx.walk_engine,
        group,
        reader_store: core_reader_store,
        hosted: core_host_by_number,
        named_tables: named_tables_ref,
        named_errors: named_errors_ref,
        project_tables: project_map,
        syntax_rejected: loop_ctx.syntax_rejected,
        paths,
    };
    let cut = ryo_programs::bound_cut(&group.bound, binding_num);
    if let RuleCut::Split(split_cut) = cut {
        let batch = group_batches.entry(key).or_default();
        evaluate_cut_rule(
            services.runner,
            services.catalog,
            services.instruments,
            key,
            plan,
            group,
            binding_num,
            enabled,
            split_cut,
            partials,
            &eval_ctx,
            worker_group,
            lent,
            batch,
            next_block,
            queued_frontiers,
            counters,
        )
    } else {
        evaluate_local_rule(
            services,
            plan,
            group,
            binding_num,
            enabled,
            partials,
            &eval_ctx,
            worker_group,
            locator,
            lent,
            counters,
        )
    }
}

/// Resolves `enabled`'s prepared group, worker group, layout, and dense binding ordinal.
fn resolve_rule_group<'a, 's, S, H>(
    enabled: &EnabledRule,
    language: FileLanguage,
    shared: &'s FrozenScanState<'s, H>,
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

/// Evaluates one enabled rule, updating `findings`, `group_batches`, `queued_frontiers`, and `counters`.
#[expect(
    clippy::too_many_arguments,
    reason = "Single-rule dispatch updates findings, carry batches, frontiers, and counters."
)]
pub(crate) fn evaluate_enabled_rule<Pass, Runner, Cat, Inst, F, S, L, H, P>(
    services: EvalServices<'_, Pass, Runner, Cat, Inst>,
    rule_idx: Count,
    enabled: &EnabledRule,
    loop_ctx: &RuleLoopContext<'_, S, P>,
    lent: &mut Option<LentFile<'_, F>>,
    core: &mut ScanScratchCore<'_, S, L, H>,
    group_batches: &mut BTreeMap<GroupKey, CarryBatch<S>>,
    next_block: &mut CarriedBlock,
    queued_frontiers: &mut Vec<QueuedFrontier>,
    findings: &mut FileAnswers<S>,
    counters: &mut ScanCounters,
) where
    S: Tables,
    L: Locate,
    Runner: Run<S>,
    Cat: Catalog,
    Inst: Instruments,
    F: FactSource + ?Sized,
{
    let frame_start = services.instruments.enter(EXECUTE_RULE_FRAME);
    let shared = core.shared.state();
    let known_cut = if shared.cut_bindings.contains(&enabled.binding) {
        Presence::Present
    } else {
        Presence::Absent
    };
    let resolved = match loop_ctx.initial_refusals.get(&rule_idx) {
        Some(refusal) => Err(refusal.clone()),
        None => resolve_rule_group(enabled, loop_ctx.file.language, shared, &mut core.groups)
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
            record_refused_slot(
                services.instruments,
                enabled,
                known_cut,
                refusal,
                queued_frontiers,
                findings,
                counters,
            );
            services.instruments.leave(frame_start, &[]);
            return;
        }
    };
    let paths = shared.paths;

    let cov_start = services.instruments.enter(EXECUTE_RULE_COVERAGE);
    let partials = collect_rule_partials(key, layout, worker_group, loop_ctx);
    services.instruments.leave(cov_start, &[]);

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
        .map_or(&core.empty_tree, |lent_file| lent_file.file.tree);
    let answer = match try_fast_path(
        services.instruments,
        key,
        enabled,
        verdict,
        layout,
        is_cut,
        partials,
        group,
        binding_num,
        loop_ctx,
        tree_ref,
        paths,
        worker_group,
        &mut core.locator,
        queued_frontiers,
        counters,
    ) {
        Ok(fast_answer) => fast_answer,
        Err(remaining) => run_rule_body::<Pass, Runner, Cat, Inst, F, S, L, P>(
            services,
            key,
            layout,
            group,
            binding_num,
            enabled,
            remaining,
            loop_ctx,
            tree_ref,
            worker_group,
            &core.reader_store,
            &core.host_by_number,
            paths,
            &mut core.locator,
            lent,
            group_batches,
            next_block,
            queued_frontiers,
            counters,
        ),
    };
    findings.rules.push(RuleOutcome {
        binding: enabled.binding,
        answer,
    });
    services.instruments.leave(frame_start, &[]);
}
