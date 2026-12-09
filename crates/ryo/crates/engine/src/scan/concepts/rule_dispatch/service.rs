//! Single-rule dispatch (`evaluate_enabled_rule`) and local rule execution.

use super::schema::{collect_rule_partials, evaluate_cut_rule, inc_rule, try_fast_path};
use super::types::{QueuedFrontier, RuleLoopContext};
use crate::scan::concepts::crossing_origins::service::CarryBatch;
use crate::scan::concepts::file_relations::types::ExtentBounds;
use crate::scan::concepts::file_visit::types::{
    GroupKey, GroupWorkerState, PreparedGroup, ScanScratchCore,
};
use crate::scan::concepts::outcomes::types::{
    FileAnswers, PartialRead, RuleAnswer, RuleOutcome, ScanCounters,
};
use crate::scan::concepts::rule_eval::schema::publish_local_emit;
use crate::scan::concepts::rule_eval::service::{
    EvalServices, LentFile, NodeEvalContext, NodeRunTarget, run_node_with_optional_restriction,
};
use crate::scan::constants::{
    EXECUTE_RULE_COVERAGE, EXECUTE_RULE_EVALUATE, EXECUTE_RULE_FRAME, OUTCOME_EMPTY,
    OUTCOME_PRODUCTIVE, OUTCOME_REFUSED,
};
use crate::scan::errors::FileRefusal;
use crate::scan::types::{BindingLayout, EnabledRule};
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
    partials: Vec<PartialRead>,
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
    let emit_desc = ryo_programs::bind::service::emit(&group.bound, binding_num);
    let ans = if let Err(fault) = run_node_with_optional_restriction(
        NodeRunTarget {
            runner: services.runner,
            catalog: services.catalog,
            plan,
            node: emit_desc.node,
        },
        &[],
        eval_ctx,
        worker_group,
        lent,
    ) {
        ryo_operators::run::service::ended(&mut worker_group.buffers);
        ryo_operators::run::service::request_ended(&mut worker_group.buffers);
        inc_rule(&mut counters.refused);
        services
            .instruments
            .outcome(EXECUTE_RULE_EVALUATE, OUTCOME_REFUSED);
        RuleAnswer::Refused(FileRefusal::Operator(fault))
    } else {
        let local_ans = publish_local_emit(
            services.instruments,
            plan,
            emit_desc,
            enabled.rows,
            partials,
            eval_ctx,
            worker_group,
            locator,
        );
        match &local_ans {
            RuleAnswer::Rows { .. } => {
                inc_rule(&mut counters.productive);
                services
                    .instruments
                    .outcome(EXECUTE_RULE_EVALUATE, OUTCOME_PRODUCTIVE);
            }
            RuleAnswer::Empty { .. } | RuleAnswer::SyntaxRejected => {
                inc_rule(&mut counters.empty);
                services
                    .instruments
                    .outcome(EXECUTE_RULE_EVALUATE, OUTCOME_EMPTY);
            }
            RuleAnswer::Refused(_) => {
                inc_rule(&mut counters.refused);
                services
                    .instruments
                    .outcome(EXECUTE_RULE_EVALUATE, OUTCOME_REFUSED);
            }
        }
        local_ans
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
    let plan = ryo_programs::bind::service::plan(&group.bound);
    let project_map = match layout {
        BindingLayout::Selected(idx) => match loop_ctx.populated.tables.get(&idx) {
            Some(map) => map,
            None => loop_ctx.empty_map,
        },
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
        paths,
    };
    let cut = ryo_programs::bind::service::cut(&group.bound, binding_num);
    if let RuleCut::Split(split_cut) = cut {
        let batch = group_batches.entry(key).or_default();
        evaluate_cut_rule(
            services.runner,
            services.catalog,
            services.instruments,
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
    if let Some(refusal) = loop_ctx.initial_refusals.get(&rule_idx) {
        inc_rule(&mut counters.refused);
        services
            .instruments
            .outcome(EXECUTE_RULE_EVALUATE, OUTCOME_REFUSED);
        findings.rules.push(RuleOutcome {
            binding: enabled.binding,
            answer: RuleAnswer::Refused(refusal.clone()),
        });
        services.instruments.leave(frame_start, &[]);
        return;
    }
    let Some(spec) = core
        .shared
        .state()
        .bindings
        .get(usize::from(enabled.binding.0))
    else {
        services.instruments.leave(frame_start, &[]);
        return;
    };
    let key = GroupKey {
        load: spec.load,
        language: loop_ctx.file.language,
    };
    let (Some(group), Some(worker_group)) = (
        core.shared.state().groups.get(&key),
        core.groups.get_mut(&key),
    ) else {
        services.instruments.leave(frame_start, &[]);
        return;
    };
    let Some(&binding_num) = group.place_to_binding.get(&enabled.binding) else {
        services.instruments.leave(frame_start, &[]);
        return;
    };

    let cov_start = services.instruments.enter(EXECUTE_RULE_COVERAGE);
    let partials = collect_rule_partials(key, spec.layout, worker_group, loop_ctx);
    services.instruments.leave(cov_start, &[]);

    let is_cut = if matches!(
        ryo_programs::bind::service::cut(&group.bound, binding_num),
        RuleCut::Split(_)
    ) {
        Presence::Present
    } else {
        Presence::Absent
    };
    let verdict = match loop_ctx.verdicts.get(usize::from(rule_idx)) {
        Some(&verdict_val) => verdict_val,
        None => Verdict::Run,
    };
    let tree_ref = match lent {
        Some(lent_file) => lent_file.file.tree,
        None => &core.empty_tree,
    };
    let answer = match try_fast_path(
        services.instruments,
        enabled,
        verdict,
        spec.layout,
        is_cut,
        partials,
        group,
        binding_num,
        loop_ctx,
        tree_ref,
        core.shared.state().paths,
        worker_group,
        &mut core.locator,
        queued_frontiers,
        counters,
    ) {
        Ok(fast_answer) => fast_answer,
        Err(remaining) => run_rule_body::<Pass, Runner, Cat, Inst, F, S, L, P>(
            services,
            key,
            spec.layout,
            group,
            binding_num,
            enabled,
            remaining,
            loop_ctx,
            tree_ref,
            worker_group,
            &core.reader_store,
            &core.host_by_number,
            core.shared.state().paths,
            &mut core.locator,
            lent,
            group_batches,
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
