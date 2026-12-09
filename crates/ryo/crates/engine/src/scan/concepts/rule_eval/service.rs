//! Per-rule operator evaluation and restricted-frame execution helpers.

use super::schema::{NodeEvalContext, build_incomplete_reads};
use crate::scan::concepts::completeness::service::restrict_uncertain;
use crate::scan::concepts::completeness::types::IncompleteRead;
use crate::scan::concepts::file_inputs::types::{
    FileInputs, FileResources, LentProvider, RunWordsView,
};
use crate::scan::concepts::file_visit::types::GroupWorkerState;
use crate::scan::concepts::outcomes::types::PartialRead;
use crate::scan::errors::FileRefusal;
use crate::screen::types::{Completeness, ParseRecovery, ProjectionCoverage};
use ryo_language::{FactSource, NumberedFile, Symbols};
use ryo_operators::{FieldWords, FileBuffers, OperatorFault, PlanNodeId, PreparedProgram, Run};
use ryo_relations::Catalog;
use ryo_symbols::Dictionary;
use ryo_table::{Count, Tables};
use ryo_tree::Presence;
use std::cell::RefCell;

/// Borrowed scan collaborators handed downward into evaluation without coupling to `ScanService`.
pub(crate) struct EvalServices<'a, Pass, Runner, Cat, Inst> {
    /// Two-pass file screening driver.
    pub pass: &'a Pass,
    /// Operator graph evaluator.
    pub runner: &'a Runner,
    /// Relation catalog metadata.
    pub catalog: &'a Cat,
    /// Measuring adapter.
    pub instruments: &'a Inst,
}

impl<Pass, Runner, Cat, Inst> Clone for EvalServices<'_, Pass, Runner, Cat, Inst> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<Pass, Runner, Cat, Inst> Copy for EvalServices<'_, Pass, Runner, Cat, Inst> {}

/// Lent numbered file and symbol arena passed into rule evaluation.
pub(crate) struct LentFile<'a, F>
where
    F: FactSource + ?Sized,
{
    /// Lent numbered file from `TypedReader::visit`.
    pub file: NumberedFile<'a, F>,
    /// Lent per-file symbol arena.
    pub symbols: &'a mut Symbols,
}

/// Target runner, catalog, plan, and node bundled for [`run_node_with_optional_restriction`].
pub(crate) struct NodeRunTarget<'a, Runner, Cat> {
    /// Operator graph runner.
    pub runner: &'a Runner,
    /// Relation catalog metadata.
    pub catalog: &'a Cat,
    /// Prepared merged operator graph.
    pub plan: &'a PreparedProgram,
    /// Target plan node ordinal.
    pub node: PlanNodeId,
}

impl<Runner, Cat> Clone for NodeRunTarget<'_, Runner, Cat> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<Runner, Cat> Copy for NodeRunTarget<'_, Runner, Cat> {}

/// Builds a [`FileInputs`] view for operator evaluation with an optional lent provider.
fn build_eval_inputs<'a, 'f, S, F, Cat>(
    catalog: &'a Cat,
    ctx: &'a NodeEvalContext<'a, S>,
    cache: &'a crate::scan::concepts::file_inputs::types::FileFactCache<S>,
    view_dict: &'a Dictionary,
    provider: Option<LentProvider<'a, 'f, F>>,
    refusal_out: &'a RefCell<Option<FileRefusal>>,
) -> FileInputs<'a, 'f, S, F, Cat>
where
    S: Tables,
    F: FactSource + ?Sized,
    Cat: Catalog,
{
    let parse = if ctx.syntax_rejected == Presence::Present {
        ParseRecovery::Recovered
    } else {
        ParseRecovery::Whole
    };
    let cov = if ctx.syntax_rejected == Presence::Present {
        ProjectionCoverage::Partial
    } else {
        ProjectionCoverage::Complete
    };
    FileInputs {
        file: ctx.file,
        path: ctx.path,
        source: ctx.source_bytes,
        tree: ctx.tree,
        parse,
        completeness: Completeness {
            kinds: cov,
            fields: cov,
            words: cov,
        },
        position_words: None,
        kind_words: ctx.group.kind_words.as_slice(),
        field_words: FieldWords::Fixed(ctx.group.fixed_field_words.as_slice()),
        text_kinds: &ctx.group.text_kinds,
        bound: &ctx.group.bound,
        catalog,
        reader_store: ctx.reader_store,
        cache,
        provider,
        hosted: ctx.hosted,
        named_tables: ctx.named_tables,
        named_errors: ctx.named_errors,
        project_tables: ctx.project_tables,
        partial_snapshot: &[],
        run_words_view: RunWordsView::Borrowed(view_dict),
        lazy_buffers: None,
        refusal_out: Some(refusal_out),
        walk: ctx.walk,
    }
}

/// Evaluates `target.node` directly when `incomplete` is empty, or inside `with_restricted_frame` +
/// `restrict_uncertain` otherwise, executing `after` while the active frame's result is still live.
///
/// If a lazy fill records a new partial read during an initially unrestricted run, re-evaluates
/// inside `with_restricted_frame` + `restrict_uncertain` so uncertain rows are still withheld.
///
/// # Errors
///
/// Preserves typed [`FileRefusal`] from fill/provider failures, or wraps other [`OperatorFault`]s.
pub(crate) fn run_node_with_optional_restriction<Runner, Cat, F, S, T>(
    target: NodeRunTarget<'_, Runner, Cat>,
    partials: &mut Vec<PartialRead>,
    ctx: &NodeEvalContext<'_, S>,
    worker_group: &mut GroupWorkerState<S>,
    lent: &mut Option<LentFile<'_, F>>,
    after: impl FnOnce(&mut FileBuffers<S>, &Dictionary, &[PartialRead]) -> T,
) -> Result<T, FileRefusal>
where
    S: Tables,
    Runner: Run<S>,
    Cat: Catalog,
    F: FactSource + ?Sized,
{
    let incomplete = build_incomplete_reads(
        target.plan,
        target.node,
        target.catalog,
        ctx.file,
        ctx.syntax_rejected,
        partials,
    );
    let absent_id = match ctx.group.absent {
        crate::scan::concepts::answers::types::AbsentWord::Known(id) => id,
        crate::scan::concepts::answers::types::AbsentWord::Missing => {
            ryo_symbols::TextId::from(0_u32)
        }
    };
    let word_cache_cell = RefCell::new(std::mem::take(&mut worker_group.file_word_cache));
    let refusal_cell = RefCell::new(None);
    let view_dict = ryo_symbols::intern::service::seeded(&ctx.group.dictionary);
    let partials_before = Count::from(worker_group.fact_cache.partials_snapshot().len());

    let result = if let Some(lent_file) = lent {
        let facts_cell = RefCell::new(&mut *lent_file.file.facts);
        let file_words_cell = RefCell::new(&mut *lent_file.file.fact_words);
        let provider = LentProvider {
            facts: &facts_cell,
            file_words: &file_words_cell,
            language: ctx.language_name,
            bounds: ctx.bounds,
            reserved: &worker_group.reserved,
            word_cache: &word_cache_cell,
        };
        let mut inputs = build_eval_inputs(
            target.catalog,
            ctx,
            &worker_group.fact_cache,
            &view_dict,
            Some(provider),
            &refusal_cell,
        );
        let mut resources = FileResources {
            symbols: &mut worker_group.dictionary,
            paths: ctx.paths,
            absent: absent_id,
            source: ctx.source_bytes,
            facts: Some(&facts_cell),
            file_words: Some(&file_words_cell),
        };
        eval_and_consume(
            target,
            &incomplete,
            partials,
            partials_before,
            ctx,
            &worker_group.fact_cache,
            &mut worker_group.buffers,
            &mut inputs,
            &mut resources,
            after,
        )
    } else {
        let mut inputs = build_eval_inputs::<S, F, Cat>(
            target.catalog,
            ctx,
            &worker_group.fact_cache,
            &view_dict,
            None,
            &refusal_cell,
        );
        let mut resources = FileResources::<F> {
            symbols: &mut worker_group.dictionary,
            paths: ctx.paths,
            absent: absent_id,
            source: ctx.source_bytes,
            facts: None,
            file_words: None,
        };
        eval_and_consume(
            target,
            &incomplete,
            partials,
            partials_before,
            ctx,
            &worker_group.fact_cache,
            &mut worker_group.buffers,
            &mut inputs,
            &mut resources,
            after,
        )
    };
    worker_group.file_word_cache = word_cache_cell.into_inner();
    result.map_err(|fault| match refusal_cell.into_inner() {
        Some(typed) if matches!(fault, OperatorFault::Fill(_)) => typed,
        _ => FileRefusal::Operator(fault),
    })
}

/// Evaluates `target.node` directly or inside `with_restricted_frame` + `restrict_uncertain`,
/// invoking `after` while the resulting table is live in `buffers`.
#[expect(
    clippy::too_many_arguments,
    reason = "Frame helper coordinates runner, plan, partials, cache, buffers, inputs, resources, and consumer closure."
)]
fn eval_and_consume<S, R, Cat, F, T>(
    target: NodeRunTarget<'_, R, Cat>,
    incomplete: &[IncompleteRead],
    partials: &mut Vec<PartialRead>,
    partials_before: Count,
    ctx: &NodeEvalContext<'_, S>,
    cache: &crate::scan::concepts::file_inputs::types::FileFactCache<S>,
    buffers: &mut FileBuffers<S>,
    inputs: &mut impl ryo_operators::PlanInputs<S>,
    resources: &mut FileResources<'_, '_, F>,
    after: impl FnOnce(&mut FileBuffers<S>, &Dictionary, &[PartialRead]) -> T,
) -> Result<T, OperatorFault>
where
    S: Tables,
    R: Run<S>,
    Cat: Catalog,
    F: FactSource + ?Sized,
{
    if incomplete.is_empty() {
        target
            .runner
            .run(target.plan, target.node, buffers, inputs, resources)?;
        let snapshot = cache.partials_snapshot();
        let before_len = usize::from(partials_before);
        if snapshot.len() > before_len {
            for item in snapshot.into_iter().skip(before_len) {
                if !partials.contains(&item) {
                    partials.push(item);
                }
            }
            let late_incomplete = build_incomplete_reads(
                target.plan,
                target.node,
                target.catalog,
                ctx.file,
                ctx.syntax_rejected,
                partials,
            );
            if !late_incomplete.is_empty() {
                return run_restricted(
                    target,
                    &late_incomplete,
                    partials,
                    buffers,
                    inputs,
                    resources,
                    after,
                );
            }
        }
        return Ok(after(buffers, resources.symbols, partials));
    }
    run_restricted(
        target, incomplete, partials, buffers, inputs, resources, after,
    )
}

/// Runs `restrict_uncertain`, `runner.run`, and `after` inside `with_restricted_frame`.
fn run_restricted<S, R, Cat, F, T>(
    target: NodeRunTarget<'_, R, Cat>,
    incomplete: &[IncompleteRead],
    partials: &[PartialRead],
    buffers: &mut FileBuffers<S>,
    inputs: &mut impl ryo_operators::PlanInputs<S>,
    resources: &mut FileResources<'_, '_, F>,
    after: impl FnOnce(&mut FileBuffers<S>, &Dictionary, &[PartialRead]) -> T,
) -> Result<T, OperatorFault>
where
    S: Tables,
    R: Run<S>,
    Cat: Catalog,
    F: FactSource + ?Sized,
{
    ryo_operators::run::service::with_restricted_frame(buffers, |bufs| {
        let res = restrict_uncertain(
            target.runner,
            target.plan,
            target.node,
            incomplete,
            bufs,
            inputs,
            resources,
        )
        .and_then(|()| {
            target
                .runner
                .run(target.plan, target.node, bufs, inputs, resources)
        })
        .map(|()| after(bufs, resources.symbols, partials));
        ryo_operators::run::service::request_ended(bufs);
        res
    })
}
