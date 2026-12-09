//! Cross-file plan execution, repeat/node memo seeding, and `AnswerTable::publish` driver.

use super::types::{MemoAdmissionGate, PublishRequest, RepeatSeeded};
use crate::cross_file::concepts::budget::interface::RuleBudget;
use crate::cross_file::concepts::framing::types::{
    FramedEval, GroupMemos, ShardContext, ShardScratch, WorkEntry,
};
use crate::cross_file::concepts::joined::types::{PhaseInputs, PhaseResources};
use crate::cross_file::concepts::population::types::{
    ClosedPopulations, CollectedPopulation, ProjectPopulationSlot,
};
use crate::cross_file::concepts::readiness::schema::locate_emit_candidates;
use crate::cross_file::concepts::readiness::types::LocateCache;
use crate::cross_file::concepts::repeats::service::{
    compute_reusable_nodes, find_evaluated, reuse_get, reuse_remember, try_remember,
};
use crate::cross_file::concepts::repeats::types::{EvaluatedMemo, ReuseToggle};
use crate::cross_file::constants::{
    CROSS_FILE_EVALUATE_FRAME, CROSS_FILE_EVALUATE_MEMO_HIT, CROSS_FILE_EVALUATE_MEMO_MISS,
    CROSS_FILE_EVALUATE_PUBLISH, CROSS_FILE_LOCATE, CROSS_FILE_REPEATS_PRIOR,
    MSG_MISSING_POPULATION_PREFIX, PROJECT_RELATION_LABEL, ROWS_IN, ROWS_OUT,
};
use crate::cross_file::types::CrossFileRequest;
use crate::scan::concepts::answers::types::{
    AdmittedFiles, AnswerEmit, AnswerPlace, AnswerTable, AnswerWords, NodeOrigin,
};
use crate::scan::concepts::completeness::service::restrict_uncertain;
use crate::scan::concepts::completeness::types::IncompleteRead;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::outcomes::types::RuleAnswer;
use crate::scan::errors::{FileRefusal, ProjectRefusal};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_language::SourcePath;
use ryo_operators::{FileBuffers, NodeTable, Run};
use ryo_relations::Catalog;
use ryo_symbols::Dictionary;
use ryo_table::{CellWord, Count, StoredRead as _, Tables};
use ryo_tree::{Line, LineColumn, Locate};

/// Looks up a rule's retained closed population (or call-local refusal) from `entry.project_slot`.
pub(crate) fn lookup_population<'r, S>(
    retained: &'r ClosedPopulations<S::Packed>,
    entry: &WorkEntry,
) -> Result<Option<&'r CollectedPopulation<S::Packed>>, FileRefusal>
where
    S: Tables,
{
    match &entry.project_slot {
        ProjectPopulationSlot::Cached(key) => match retained.find(key) {
            Some(pop) => Ok(Some(pop)),
            None => Err(FileRefusal::Project(ProjectRefusal::from(format!(
                "{MSG_MISSING_POPULATION_PREFIX}{PROJECT_RELATION_LABEL}"
            )))),
        },
        ProjectPopulationSlot::Refused(err) => Err(err.clone()),
        ProjectPopulationSlot::None => Ok(None),
    }
}

/// Runs the operator plan (or seeds from repeat/node memos) for a framed entry.
#[expect(
    clippy::too_many_arguments,
    reason = "Execution connects shard context, entry, request, framed tables, readiness state, scratch, and memos."
)]
pub(crate) fn execute_or_reuse_plan<S, H, Cat, R, L, B, I>(
    ctx: &ShardContext<'_, S, H, Cat, R, L, B, I>,
    entry: &WorkEntry,
    req: &CrossFileRequest<'_, H>,
    framed: &FramedEval<'_, S>,
    incomplete: &[IncompleteRead],
    reusable: MemoAdmissionGate,
    scratch: &mut ShardScratch<S, L>,
    memos: &mut GroupMemos<S>,
) -> Result<RepeatSeeded, FileRefusal>
where
    S: Tables,
    H: HostTables,
    Cat: Catalog,
    R: Run<S>,
    L: Locate + Clone,
    B: RuleBudget,
    I: Instruments,
{
    if reusable == MemoAdmissionGate::Offer {
        let prior_start = ctx.instruments.enter(CROSS_FILE_REPEATS_PRIOR);
        let hit = find_evaluated(
            &mut memos.evaluated,
            &scratch.buffers,
            entry.scope,
            &framed.carried_for_memo,
            &framed.project_for_memo,
            &framed.hosted_for_memo,
        );
        ctx.instruments.leave(
            prior_start,
            &[MeasurementCount {
                name: ROWS_OUT,
                value: CountAmount::from(u64::from(hit.is_some())),
            }],
        );
        if let Some(cached_table) = hit {
            ryo_operators::run::service::seed(&mut scratch.buffers, framed.emit.node, cached_table);
            return Ok(RepeatSeeded::Reused);
        }
    }

    let reuse_candidates =
        if memos.reuse.toggle == ReuseToggle::Enabled && reusable == MemoAdmissionGate::Offer {
            compute_reusable_nodes(
                req.programs,
                entry.rule,
                framed.plan,
                framed.emit.node,
                &framed.carried_nodes,
            )
        } else {
            Vec::new()
        };
    let mut missed_nodes = Vec::new();
    for &candidate in &reuse_candidates {
        if let Some(cached) = reuse_get(
            &memos.reuse,
            &scratch.buffers,
            candidate.node,
            candidate.deps,
            entry.scope,
            &framed.hosted_for_memo,
        ) {
            let hit_tok = ctx.instruments.enter(CROSS_FILE_EVALUATE_MEMO_HIT);
            ryo_operators::run::service::seed(&mut scratch.buffers, candidate.node, cached);
            ctx.instruments.leave(hit_tok, &[]);
        } else {
            let miss_tok = ctx.instruments.enter(CROSS_FILE_EVALUATE_MEMO_MISS);
            missed_nodes.push(candidate);
            ctx.instruments.leave(miss_tok, &[]);
        }
    }

    let frame_start = ctx.instruments.enter(CROSS_FILE_EVALUATE_FRAME);
    let empty_tree = ryo_tree::FileTree::default();
    let mut admitted_cells = Vec::with_capacity(framed.admitted_files.len());
    for &id in &framed.admitted_files {
        admitted_cells.push(CellWord::from(u64::from(u32::from(id))));
    }
    let mut phase_inputs = PhaseInputs {
        admitted: &admitted_cells,
        facts: &framed.facts,
        hosted: &framed.hosted,
        frontiers: &framed.frontiers,
        empty_tree: &empty_tree,
    };
    let mut phase_resources = PhaseResources {
        symbols: &mut scratch.words,
        paths: &scratch.paths,
        absent: ryo_programs::absent_word(req.programs),
    };
    restrict_uncertain(
        ctx.runner,
        framed.plan,
        framed.emit.node,
        incomplete,
        &mut scratch.buffers,
        &mut phase_inputs,
        &mut phase_resources,
    )
    .map_err(FileRefusal::Operator)?;
    ctx.instruments.leave(frame_start, &[]);
    ctx.runner
        .run(
            framed.plan,
            framed.emit.node,
            &mut scratch.buffers,
            &mut phase_inputs,
            &mut phase_resources,
        )
        .map_err(FileRefusal::Operator)?;

    reuse_remember(
        &mut memos.reuse,
        &mut scratch.buffers,
        &missed_nodes,
        entry.scope,
        &framed.hosted_for_memo,
    );
    Ok(RepeatSeeded::Fresh)
}

/// Locates candidate emit rows, admits repeat memo entries when eligible, and publishes the
/// deduplicated [`AnswerTable`] through [`AnswerTable::publish`].
///
/// # Errors
///
/// Returns [`FileRefusal`] if span validation or answer typing/publication fails.
pub(crate) fn publish_emit_answer<S, L, I>(
    buffers: &mut FileBuffers<S>,
    req: &PublishRequest<'_, S>,
    words: &Dictionary,
    answer_words: &AnswerWords,
    locate_cache: &mut LocateCache<L>,
    evaluated_memo: &mut EvaluatedMemo<S>,
    instruments: &I,
) -> Result<RuleAnswer<S>, FileRefusal>
where
    S: Tables,
    L: Locate + Clone,
    I: Instruments,
{
    let publish_start = instruments.enter(CROSS_FILE_EVALUATE_PUBLISH);
    let shape = ryo_operators::prepare::service::shape(req.plan, req.emit.node);
    let materialized = ryo_operators::run::service::table(buffers, req.emit.node);
    let (places, raw_rows, table_for_memo) = match materialized {
        NodeTable::Absent | NodeTable::Empty => (Vec::new(), 0_usize, None),
        NodeTable::Materialized(tbl) => {
            let loc_start = instruments.enter(CROSS_FILE_LOCATE);
            let located = locate_emit_candidates(
                buffers,
                &tbl,
                shape,
                req.emit,
                req.file_bytes,
                locate_cache,
                instruments,
            );
            let rows_len = located.as_ref().map_or(0_usize, Vec::len);
            instruments.leave(
                loc_start,
                &[MeasurementCount {
                    name: ROWS_IN,
                    value: CountAmount::from(u64::try_from(rows_len).unwrap_or(u64::MAX)),
                }],
            );
            let places = located?;
            let count = places.len();
            (places, count, Some(tbl))
        }
    };

    if req.admit_memo == MemoAdmissionGate::Offer
        && let Some(tbl) = table_for_memo.as_ref()
    {
        let _admitted = try_remember(
            evaluated_memo,
            buffers,
            req.scope,
            req.carried_for_memo,
            req.project_for_memo,
            req.hosted_for_memo,
            tbl,
            Count::from(raw_rows),
        );
    }

    let source_paths: Vec<SourcePath<'_>> = req
        .paths
        .iter()
        .map(|path| SourcePath::from(path.as_ref()))
        .collect();
    let published = AnswerTable::<S>::publish(
        answer_words,
        buffers,
        req.plan,
        AnswerEmit {
            bound: req.emit,
            rows: req.rows,
            admitted: AdmittedFiles::Listed(req.admitted_files),
            origin: NodeOrigin::InCell,
        },
        req.absent_word,
        words,
        &source_paths,
        |rn| {
            let idx = usize::try_from(u32::from(rn)).unwrap_or(usize::MAX);
            Ok(places.get(idx).copied().unwrap_or(AnswerPlace {
                line: Line::from(0_u32),
                column: LineColumn::from(0_u32),
            }))
        },
    )?;

    let out_rows = usize::from(published.rows());
    instruments.leave(
        publish_start,
        &[MeasurementCount {
            name: ROWS_OUT,
            value: CountAmount::from(u64::try_from(out_rows).unwrap_or(u64::MAX)),
        }],
    );

    if out_rows == 0_usize {
        Ok(RuleAnswer::Empty {
            partial: Vec::new(),
        })
    } else {
        Ok(RuleAnswer::Rows {
            rows: published,
            words: answer_words.clone(),
            partial: Vec::new(),
        })
    }
}
