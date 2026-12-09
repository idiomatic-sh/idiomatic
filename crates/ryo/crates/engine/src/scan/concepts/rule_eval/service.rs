//! Per-rule operator evaluation and restricted-frame execution helpers.

use crate::scan::concepts::completeness::service::restrict_uncertain;
use crate::scan::concepts::completeness::types::IncompleteRead;
use crate::scan::concepts::file_inputs::types::{FileInputs, FileResources, LentProvider};
use crate::scan::concepts::file_relations::types::ExtentBounds;
use crate::scan::concepts::file_visit::types::{GroupWorkerState, PreparedGroup};
use crate::scan::errors::FileRefusal;
use crate::scan::types::FileBytes;
use crate::screen::types::{Completeness, ParseRecovery, ProjectionCoverage};
use rustc_hash::FxHashMap;
use ryo_language::{FactSource, NumberedFile, SourcePath, Symbols, WalkEngine};
use ryo_operators::{FieldWords, FileBuffers, OperatorFault, PlanNodeId, PreparedProgram, Run};
use ryo_relations::{Catalog, FileId, LanguageName, RelationName};
use ryo_table::Tables;
use ryo_tree::FileTree;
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

/// Borrowed per-rule evaluation context for [`run_node_with_optional_restriction`].
pub(crate) struct NodeEvalContext<'a, S>
where
    S: Tables,
{
    /// Visited file identifier.
    pub file: FileId,
    /// Repository-relative path.
    pub path: SourcePath<'a>,
    /// Raw file source bytes.
    pub source_bytes: FileBytes<'a>,
    /// Lent or empty syntax tree.
    pub tree: &'a FileTree,
    /// File extent bounds.
    pub bounds: ExtentBounds,
    /// Producing language name.
    pub language_name: &'a LanguageName,
    /// Active walk engine for expansion lookups.
    pub walk: Option<&'a dyn WalkEngine>,
    /// Prepared immutable group.
    pub group: &'a PreparedGroup,
    /// Lightweight store handle.
    pub reader_store: &'a S,
    /// Host tables by number.
    pub hosted: &'a FxHashMap<ryo_operators::HostedNumber, Result<S::Table, FileRefusal>>,
    /// Language-declared named tables.
    pub named_tables: &'a FxHashMap<RelationName, S::Table>,
    /// Language-declared named table refusals.
    pub named_errors: &'a FxHashMap<RelationName, FileRefusal>,
    /// Selected project layout tables.
    pub project_tables: &'a FxHashMap<RelationName, S::Table>,
    /// Run-wide paths.
    pub paths: &'a [SourcePath<'a>],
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
    view_dict: &'a ryo_symbols::Dictionary,
    provider: Option<LentProvider<'a, 'f, F>>,
) -> FileInputs<'a, 'f, S, F, Cat>
where
    S: Tables,
    F: FactSource + ?Sized,
    Cat: Catalog,
{
    FileInputs {
        file: ctx.file,
        path: ctx.path,
        source: ctx.source_bytes,
        tree: ctx.tree,
        parse: ParseRecovery::Whole,
        completeness: Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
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
        run_words_view: view_dict,
        lazy_buffers: None,
        lazy_run_words: None,
        walk: ctx.walk,
    }
}

/// Evaluates `target.node` directly when `incomplete` is empty, or inside `with_restricted_frame` +
/// `restrict_uncertain` otherwise.
///
/// # Errors
///
/// Propagates any [`OperatorFault`] raised during evaluation.
pub(crate) fn run_node_with_optional_restriction<Runner, Cat, F, S>(
    target: NodeRunTarget<'_, Runner, Cat>,
    incomplete: &[IncompleteRead],
    ctx: &NodeEvalContext<'_, S>,
    worker_group: &mut GroupWorkerState<S>,
    lent: &mut Option<LentFile<'_, F>>,
) -> Result<(), OperatorFault>
where
    S: Tables,
    Runner: Run<S>,
    Cat: Catalog,
    F: FactSource + ?Sized,
{
    let absent_id = match ctx.group.absent {
        crate::scan::concepts::answers::types::AbsentWord::Known(id) => id,
        crate::scan::concepts::answers::types::AbsentWord::Missing => {
            ryo_symbols::TextId::from(0_u32)
        }
    };
    let word_cache_cell = RefCell::new(std::mem::take(&mut worker_group.file_word_cache));
    let view_dict = ryo_symbols::intern::service::seeded(&ctx.group.dictionary);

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
        );
        let mut resources = FileResources {
            symbols: &mut worker_group.dictionary,
            paths: ctx.paths,
            absent: absent_id,
            source: ctx.source_bytes,
            facts: Some(&facts_cell),
            file_words: Some(&file_words_cell),
        };
        eval_in_frame(
            target.runner,
            target.plan,
            target.node,
            incomplete,
            &mut worker_group.buffers,
            &mut inputs,
            &mut resources,
        )
    } else {
        let mut inputs = build_eval_inputs::<S, F, Cat>(
            target.catalog,
            ctx,
            &worker_group.fact_cache,
            &view_dict,
            None,
        );
        let mut resources = FileResources::<F> {
            symbols: &mut worker_group.dictionary,
            paths: ctx.paths,
            absent: absent_id,
            source: ctx.source_bytes,
            facts: None,
            file_words: None,
        };
        eval_in_frame(
            target.runner,
            target.plan,
            target.node,
            incomplete,
            &mut worker_group.buffers,
            &mut inputs,
            &mut resources,
        )
    };
    worker_group.file_word_cache = word_cache_cell.into_inner();
    result
}

/// Evaluates `node` directly or inside `with_restricted_frame` when `incomplete` is non-empty.
fn eval_in_frame<S, R>(
    runner: &R,
    plan: &PreparedProgram,
    node: PlanNodeId,
    incomplete: &[IncompleteRead],
    buffers: &mut FileBuffers<S>,
    inputs: &mut impl ryo_operators::PlanInputs<S>,
    resources: &mut impl ryo_operators::Resources,
) -> Result<(), OperatorFault>
where
    S: Tables,
    R: Run<S>,
{
    if incomplete.is_empty() {
        runner.run(plan, node, buffers, inputs, resources)
    } else {
        ryo_operators::run::service::with_restricted_frame(buffers, |bufs| {
            restrict_uncertain(runner, plan, node, incomplete, bufs, inputs, resources)?;
            let res = runner.run(plan, node, bufs, inputs, resources);
            ryo_operators::run::service::request_ended(bufs);
            res
        })
    }
}
