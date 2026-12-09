//! Interleaved shard execution and per-request cross-file rule evaluation.

use super::schema::{execute_or_reuse_plan, lookup_population, publish_emit_answer};
use super::types::{MemoAdmissionGate, PartialPresence, PublishRequest, RepeatSeeded};
use crate::cross_file::concepts::budget::interface::RuleBudget;
use crate::cross_file::concepts::framing::service::frame_ready_entry;
use crate::cross_file::concepts::framing::types::{
    GroupMemos, ShardContext, ShardScratch, WorkEntry,
};
use crate::cross_file::concepts::last_reader::service::release_after_reader;
use crate::cross_file::concepts::last_reader::types::RepeatEligibility;
use crate::cross_file::concepts::population::types::CollectedPopulation;
use crate::cross_file::concepts::readiness::service::{CutPresence, prepare_request_readiness};
use crate::cross_file::concepts::readiness::types::{LocateCache, ReadinessVerdict};
use crate::cross_file::concepts::repeats::types::{EvaluatedMemo, NodeReuseMemo};
use crate::cross_file::concepts::spread::types::JobAnswers;
use crate::cross_file::constants::{
    CROSS_FILE_EVALUATE_PROGRAM, CROSS_FILE_JOINED_INPUTS, ROWS_OUT,
};
use crate::cross_file::errors::CrossFileError;
use crate::cross_file::types::{
    BudgetCheck, CrossFileAnswer, CrossFileRequest, ShardCount, ShardOrdinal,
};
use crate::scan::concepts::answers::types::{AbsentWord, AnswerWords};
use crate::scan::concepts::completeness::types::IncompleteRead;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::outcomes::types::RuleAnswer;
use crate::scan::constants::MSG_BINDING_OUT_OF_RANGE;
use crate::scan::errors::{FileRefusal, ProjectRefusal};
use crate::scan::types::ScanBinding;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_language::FilePath;
use ryo_operators::Run;
use ryo_plan::RuleCut;
use ryo_relations::Catalog;
use ryo_table::{Count, StoreFactory, StoredRead as _, Tables, WorkerShare};
use ryo_tree::Locate;

/// Constructs a refused [`CrossFileAnswer`] for `entry`.
fn refused_answer<S>(entry: &WorkEntry, refusal: FileRefusal) -> CrossFileAnswer<S>
where
    S: Tables,
{
    CrossFileAnswer {
        request: entry.request,
        rule: entry.rule,
        answer: RuleAnswer::Refused(refusal),
        skipped: Box::new([]),
        partial: Box::new([]),
    }
}

/// Evaluates one work entry inside a shard, always calling `request_ended` on every exit.
fn evaluate_work_entry<S, H, Cat, R, L, B, I>(
    ctx: &ShardContext<'_, S, H, Cat, R, L, B, I>,
    entry: &WorkEntry,
    scratch: &mut ShardScratch<S, L>,
    memos: &mut GroupMemos<S>,
) -> Result<CrossFileAnswer<S>, CrossFileError>
where
    S: Tables,
    H: HostTables,
    Cat: Catalog,
    R: Run<S>,
    L: Locate + Clone,
    B: RuleBudget,
    I: Instruments,
{
    match ctx.budget.check(entry.rule) {
        Ok(BudgetCheck::Fits) => {}
        Ok(BudgetCheck::Exceeds) => return Ok(refused_answer(entry, FileRefusal::OverBudget)),
        Err(msg) => return Err(CrossFileError::MemoryRead(msg)),
    }

    let (Some(req), Some(binding)) = (
        ctx.run.requests.get(entry.request_index.0),
        ctx.run.bindings.get(usize::from(entry.binding.0)),
    ) else {
        return Ok(refused_answer(
            entry,
            FileRefusal::Project(ProjectRefusal::from(MSG_BINDING_OUT_OF_RANGE.to_owned())),
        ));
    };

    let population = match lookup_population::<S>(ctx.retained, entry) {
        Ok(pop) => pop,
        Err(refusal) => return Ok(refused_answer(entry, refusal)),
    };

    let cut = ryo_programs::program_cut(req.programs, entry.rule);
    let coverage = ryo_programs::coverage(req.programs, entry.rule, binding.slice);
    let cut_presence = if matches!(cut, RuleCut::Split(_)) {
        CutPresence::Split
    } else {
        CutPresence::Uncut
    };

    let inputs_start = ctx.instruments.enter(CROSS_FILE_JOINED_INPUTS);
    let readiness = prepare_request_readiness(
        ctx.catalog,
        req.programs,
        entry.rule,
        coverage,
        entry.binding,
        entry.request,
        req.files,
        req.inputs.inventory,
        cut_presence,
        population,
        ctx.joined,
    );
    ctx.instruments.leave(inputs_start, &[]);
    let (partial, skipped, incomplete) = match readiness {
        Ok(ReadinessVerdict::Withheld { partial, skipped }) => {
            return Ok(CrossFileAnswer {
                request: entry.request,
                rule: entry.rule,
                answer: RuleAnswer::Empty {
                    partial: Vec::new(),
                },
                skipped: skipped.into_boxed_slice(),
                partial: partial.into_boxed_slice(),
            });
        }
        Ok(ReadinessVerdict::Ready {
            partial,
            skipped,
            incomplete,
        }) => (partial, skipped, incomplete),
        Err(refusal) => return Ok(refused_answer(entry, refusal)),
    };

    let partial_presence = if partial.is_empty() {
        PartialPresence::Clean
    } else {
        PartialPresence::HasPartials
    };
    let eval_result = evaluate_ready_entry(
        ctx,
        entry,
        req,
        binding,
        cut,
        population,
        &skipped,
        &incomplete,
        partial_presence,
        scratch,
        memos,
    );
    ryo_operators::run::service::request_ended(&mut scratch.buffers);
    ryo_operators::run::service::ended(&mut scratch.buffers);

    let answer = match eval_result {
        Ok(rule_answer) => rule_answer,
        Err(refusal) => RuleAnswer::Refused(refusal),
    };
    Ok(CrossFileAnswer {
        request: entry.request,
        rule: entry.rule,
        answer,
        skipped: skipped.into_boxed_slice(),
        partial: partial.into_boxed_slice(),
    })
}

/// Core evaluation of a ready entry; `evaluate_work_entry` ensures `request_ended` runs on all exits.
#[expect(
    clippy::too_many_arguments,
    reason = "Ready evaluation connects shard context, request, binding, cut, population, readiness state, scratch, and memos."
)]
fn evaluate_ready_entry<S, H, Cat, R, L, B, I>(
    ctx: &ShardContext<'_, S, H, Cat, R, L, B, I>,
    entry: &WorkEntry,
    req: &CrossFileRequest<'_, H>,
    binding: &ScanBinding,
    cut: &RuleCut,
    population: Option<&CollectedPopulation<S::Packed>>,
    skipped: &[FilePath],
    incomplete: &[IncompleteRead],
    partial_presence: PartialPresence,
    scratch: &mut ShardScratch<S, L>,
    memos: &mut GroupMemos<S>,
) -> Result<RuleAnswer<S>, FileRefusal>
where
    S: Tables,
    H: HostTables,
    Cat: Catalog,
    R: Run<S>,
    L: Locate + Clone,
    B: RuleBudget,
    I: Instruments,
{
    let prog_start = ctx.instruments.enter(CROSS_FILE_EVALUATE_PROGRAM);
    let framed = frame_ready_entry(
        ctx, entry, req, binding, cut, population, skipped, incomplete, scratch,
    )?;
    let reusable = if entry.repeat == RepeatEligibility::Repeated
        && partial_presence == PartialPresence::Clean
        && incomplete.is_empty()
        && skipped.is_empty()
    {
        MemoAdmissionGate::Offer
    } else {
        MemoAdmissionGate::Skip
    };
    let seeded = execute_or_reuse_plan(
        ctx, entry, req, &framed, incomplete, reusable, scratch, memos,
    )?;
    let admit_memo = if reusable == MemoAdmissionGate::Offer && seeded == RepeatSeeded::Fresh {
        MemoAdmissionGate::Offer
    } else {
        MemoAdmissionGate::Skip
    };

    let publish_req = PublishRequest {
        plan: framed.plan,
        emit: &framed.emit,
        rows: entry.rows,
        admitted_files: &framed.admitted_files,
        absent_word: AbsentWord::Known(ryo_programs::absent_word(req.programs)),
        admit_memo,
        scope: entry.scope,
        carried_for_memo: &framed.carried_for_memo,
        project_for_memo: &framed.project_for_memo,
        hosted_for_memo: &framed.hosted_for_memo,
        paths: &scratch.paths,
        file_bytes: &framed.file_bytes,
    };
    let answer = publish_emit_answer(
        &mut scratch.buffers,
        &publish_req,
        &scratch.words,
        &scratch.answer_words,
        &mut scratch.locate_cache,
        &mut memos.evaluated,
        ctx.instruments,
    )?;

    let out_rows = match &answer {
        RuleAnswer::Rows { rows, .. } => {
            u64::try_from(usize::from(rows.rows())).unwrap_or(u64::MAX)
        }
        RuleAnswer::Empty { .. } | RuleAnswer::Refused(_) | RuleAnswer::SyntaxRejected => 0_u64,
    };
    ctx.instruments.leave(
        prog_start,
        &[MeasurementCount {
            name: ROWS_OUT,
            value: CountAmount::from(out_rows),
        }],
    );
    Ok(answer)
}

/// Executes all program groups assigned to interleaved shard `(ordinal, width)`.
///
/// # Errors
///
/// Propagates [`CrossFileError::MemoryRead`] if any rule's budget check returns a read error.
pub(crate) fn run_shard<F, H, Cat, R, L, B, I>(
    stores: &F,
    ctx: &ShardContext<'_, F::Store, H, Cat, R, L, B, I>,
    ordinal: ShardOrdinal,
    width: ShardCount,
) -> Result<JobAnswers<F::Store>, CrossFileError>
where
    F: StoreFactory,
    H: HostTables,
    Cat: Catalog,
    R: Run<F::Store>,
    L: Locate + Clone,
    B: RuleBudget,
    I: Instruments,
{
    let shard_idx = usize::try_from(u32::from(ordinal)).unwrap_or(0_usize);
    let step = usize::try_from(u32::from(width))
        .unwrap_or(1_usize)
        .max(1_usize);

    let mut answers = JobAnswers::new();
    let mut scratch = ShardScratch {
        buffers: ryo_operators::run::service::open(stores, WorkerShare(Count::from(step))),
        words: ryo_symbols::intern::service::seeded(ctx.shared_words),
        paths: ctx.joined.paths.clone(),
        path_ids: ctx.joined.path_ids.clone(),
        answer_words: AnswerWords::new(),
        locate_cache: LocateCache::new(ctx.locate.clone()),
    };

    for group in ctx.groups.iter().skip(shard_idx).step_by(step) {
        let mut memos = GroupMemos {
            evaluated: EvaluatedMemo::default(),
            reuse: NodeReuseMemo::new(Count::from(group.len())),
        };
        for entry in group {
            let result = evaluate_work_entry(ctx, entry, &mut scratch, &mut memos);
            release_after_reader(ctx.tracker, entry.order, ctx.joined, ctx.instruments);
            let answer = result?;
            answers.push_tagged(entry.order, answer);
        }
    }
    Ok(answers)
}
