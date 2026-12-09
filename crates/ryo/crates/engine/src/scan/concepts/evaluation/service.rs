//! Per-file evaluation driver executed inside a language lend or on the no-lend host path.

use super::schema::{flush_carried_frontiers, populate_project_layouts};
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::service::CarryBatch;
use crate::scan::concepts::crossing_origins::types::SinkEvent;
use crate::scan::concepts::file_inputs::types::LazyFillState;
use crate::scan::concepts::file_relations::service::{NamedReadContext, read_named_tables};
use crate::scan::concepts::file_relations::types::{ExtentBounds, NamedReadResult};
use crate::scan::concepts::file_visit::types::{
    FileDemand, GroupKey, ScanScratch, ScanScratchCore,
};
use crate::scan::concepts::outcomes::types::{FileAnswers, RuleAnswer, ScanCounters, ScanResult};
use crate::scan::concepts::rule_dispatch::service::evaluate_enabled_rule;
use crate::scan::concepts::rule_dispatch::types::{QueuedFrontier, RuleLoopContext};
use crate::scan::concepts::rule_eval::service::{EvalServices, LentFile};
use crate::scan::concepts::screening_pass::interface::ScreeningPass;
use crate::scan::concepts::screening_pass::types::FileLend;
use crate::scan::constants::{
    EXECUTE_SCAN_EVALUATION, EXECUTE_SCAN_NAMED, EXECUTE_SCAN_NEXT_FILE,
    EXECUTE_SCAN_PROJECT_TABLES,
};
use crate::scan::errors::{FileRefusal, ScanError};
use crate::scan::types::{FileBytes, FileLanguage, FileRead, ManifestRole, ProjectNotes, ScanFile};
use crate::screen::types::Verdict;
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_language::{
    ByteSlice, Bytes, FactSource, FieldRequest, ManifestText, NoteRequest, SyntaxCompleteness,
    WalkRequest,
};
use ryo_operators::{Run, StepCount};
use ryo_relations::{Catalog, LanguageName, RelationName};
use ryo_table::{Count, TableError, Tables};
use ryo_tree::{Locate, Presence, TreeRead as _};
use std::collections::BTreeMap;

/// Forwards requested per-file project notes and manifest text through `sink`.
fn emit_requested_notes<S, P, F>(
    file: &ScanFile<'_, P>,
    source_bytes: FileBytes<'_>,
    lent: Option<&LentFile<'_, F>>,
    sink: &mut dyn FnMut(SinkEvent<'_, '_, S>) -> Result<(), TableError>,
) where
    S: Tables,
    F: FactSource + ?Sized,
{
    let ProjectNotes::Wanted { manifest } = file.project else {
        return;
    };
    if let FileLanguage::Claimed(lang_num) = file.language {
        let notes = match lent {
            Some(lent_file) => lent_file.file.notes.clone(),
            None => Bytes::default(),
        };
        let _res = sink(SinkEvent::Notes {
            file: file.file,
            language: lang_num,
            notes,
        });
    }
    let raw_bytes: &[u8] = source_bytes.into();
    if manifest == ManifestRole::Manifest
        && matches!(file.read, FileRead::Available { .. })
        && let Ok(text) = core::str::from_utf8(raw_bytes)
    {
        let _res = sink(SinkEvent::Manifest {
            file: file.file,
            text: ManifestText::from(text.to_owned()),
        });
    }
}

/// Reads all surviving language-declared named tables for every active group matching `file.language`.
fn read_group_named_tables<S, L, H, P, F>(
    file: &ScanFile<'_, P>,
    demand: &FileDemand,
    source_bytes: FileBytes<'_>,
    language_name: &LanguageName,
    lent: &mut Option<LentFile<'_, F>>,
    core: &mut ScanScratchCore<'_, S, L, H>,
) -> FxHashMap<GroupKey, NamedReadResult<S::Table>>
where
    S: Tables,
    L: Locate,
    F: FactSource + ?Sized,
{
    let mut group_named: FxHashMap<GroupKey, NamedReadResult<S::Table>> = FxHashMap::default();
    let Some(lent_file) = lent else {
        return group_named;
    };
    if demand.named.is_empty() {
        return group_named;
    }
    let raw_bytes: &[u8] = source_bytes.into();
    let bounds = ExtentBounds {
        home: file.file,
        elements: Count::from(usize::from(lent_file.file.tree.element_count())),
        bytes: Count::from(raw_bytes.len()),
    };
    let walk = WalkRequest {
        path: file.path,
        file: file.file,
        source: ByteSlice::from(raw_bytes),
        naming: file.naming,
        notes: NoteRequest::Unwanted,
        fields: if demand.needs_fields == Presence::Present {
            FieldRequest::Wanted
        } else {
            FieldRequest::Unwanted
        },
    };
    let named_ctx = NamedReadContext {
        language: language_name,
        schemas: &demand.named,
        tree: lent_file.file.tree,
        walk,
        observe: file.observe,
        bounds,
    };
    for (&key, worker_group) in &mut core.groups {
        if key.language == file.language {
            let res = read_named_tables(
                lent_file.file.facts,
                &named_ctx,
                lent_file.file.named_words,
                lent_file.symbols,
                &mut worker_group.dictionary,
                &worker_group.reserved,
                &mut worker_group.named_word_cache,
                &mut worker_group.buffers,
            );
            let _old = group_named.insert(key, res);
        }
    }
    group_named
}

/// Releases all per-file tables, aggregates step/node counters, and marks lazy fill failures.
fn finalize_group_buffers<S, L, H>(
    core: &mut ScanScratchCore<'_, S, L, H>,
    findings: &mut FileAnswers<S>,
    first_finding_idx: Count,
    counters: &mut ScanCounters,
) where
    S: Tables,
    L: Locate,
{
    let mut any_lazy_failed = false;
    let mut total_step_runs = 0_u64;
    let mut total_nodes_made = 0_u64;
    for worker_group in core.groups.values_mut() {
        if worker_group.fact_cache.lazy_state() == LazyFillState::Failed {
            any_lazy_failed = true;
        }
        let run_counts = ryo_operators::run::service::counts(&worker_group.buffers);
        total_step_runs = total_step_runs.saturating_add(u64::from(run_counts.step_runs));
        total_nodes_made = total_nodes_made.saturating_add(u64::from(run_counts.nodes_made));
        worker_group
            .fact_cache
            .release_all(&mut worker_group.buffers);
        worker_group.file_word_cache.clear_file();
        worker_group.named_word_cache.clear_file();
        ryo_operators::run::service::ended(&mut worker_group.buffers);
    }
    if any_lazy_failed {
        for outcome in findings
            .rules
            .iter_mut()
            .skip(usize::from(first_finding_idx))
        {
            outcome.answer = RuleAnswer::Refused(FileRefusal::IncompleteFill);
        }
    }
    counters.step_runs = StepCount::from(total_step_runs);
    counters.nodes_made = StepCount::from(total_nodes_made);
}

/// Runs the post-screening evaluation phase over all enabled bindings of the open file.
#[expect(
    clippy::too_many_arguments,
    reason = "Evaluation phase receives services, file, demand, verdicts, lend, core, findings, sink, and counters."
)]
fn run_evaluation_phase<Pass, Runner, Cat, Inst, F, S, L, H, P>(
    services: EvalServices<'_, Pass, Runner, Cat, Inst>,
    file: &ScanFile<'_, P>,
    demand: &FileDemand,
    source_bytes: FileBytes<'_>,
    verdicts: &[Verdict],
    lent: &mut Option<LentFile<'_, F>>,
    core: &mut ScanScratchCore<'_, S, L, H>,
    findings: &mut FileAnswers<S>,
    sink: &mut dyn FnMut(SinkEvent<'_, '_, S>) -> Result<(), TableError>,
    counters: &mut ScanCounters,
) -> Result<(), ScanError>
where
    S: Tables,
    L: Locate,
    P: ProjectTables,
    Runner: Run<S>,
    Cat: Catalog,
    Inst: Instruments,
    F: FactSource + ?Sized,
{
    let syntax_rejected = match lent {
        Some(lent_file) if lent_file.file.completeness.syntax == SyntaxCompleteness::Incomplete => {
            Presence::Present
        }
        Some(_) | None => Presence::Absent,
    };
    let (walk_engine, language_name) = match file.language {
        FileLanguage::Claimed(lang_num) => {
            let idx = usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX);
            match core.shared.state().languages.get(idx) {
                Some(lang) => (Some(lang.connection.walk()), lang.connection.name().clone()),
                None => (None, LanguageName::from(String::new())),
            }
        }
        FileLanguage::Unclaimed => (None, LanguageName::from(String::new())),
    };

    let mut initial_refusal_map: FxHashMap<Count, FileRefusal> = FxHashMap::default();
    for item in &demand.initial_refusals {
        let _old = initial_refusal_map.insert(item.rule_index, item.refusal.clone());
    }

    let proj_start = services.instruments.enter(EXECUTE_SCAN_PROJECT_TABLES);
    let default_notes = Bytes::default();
    let notes_ref = match lent {
        Some(lent_file) => lent_file.file.notes,
        None => &default_notes,
    };
    let populated = match populate_project_layouts(
        services.catalog,
        file,
        verdicts,
        &initial_refusal_map,
        notes_ref,
        core,
    ) {
        Ok(res) => res,
        Err(refusal) => {
            services.instruments.leave(proj_start, &[]);
            return Err(ScanError::ProjectTables(refusal));
        }
    };
    counters.visit_projects = populated.visit_projects;
    services.instruments.leave(proj_start, &[]);

    let next_start = services.instruments.enter(EXECUTE_SCAN_NEXT_FILE);
    core.locator.next_file();
    services.instruments.leave(next_start, &[]);

    let named_start = services.instruments.enter(EXECUTE_SCAN_NAMED);
    let group_named =
        read_group_named_tables(file, demand, source_bytes, &language_name, lent, core);
    services.instruments.leave(named_start, &[]);

    let empty_map: FxHashMap<RelationName, S::Table> = FxHashMap::default();
    let empty_err_map: FxHashMap<RelationName, FileRefusal> = FxHashMap::default();
    let mut group_batches: BTreeMap<GroupKey, CarryBatch<S>> = BTreeMap::new();
    let mut queued_frontiers: Vec<QueuedFrontier> = Vec::new();
    let first_finding_idx = Count::from(findings.rules.len());
    let loop_ctx = RuleLoopContext {
        file,
        source_bytes,
        syntax_rejected,
        walk_engine,
        language_name: &language_name,
        initial_refusals: &initial_refusal_map,
        verdicts,
        populated: &populated,
        group_named: &group_named,
        empty_map: &empty_map,
        empty_err_map: &empty_err_map,
    };

    for (rule_idx, enabled) in file.rules.rules.iter().enumerate() {
        evaluate_enabled_rule(
            services,
            Count::from(rule_idx),
            enabled,
            &loop_ctx,
            lent,
            core,
            &mut group_batches,
            &mut queued_frontiers,
            findings,
            counters,
        );
    }

    flush_carried_frontiers(
        file.file,
        file.language,
        &group_batches,
        &queued_frontiers,
        core,
        sink,
    );
    finalize_group_buffers(core, findings, first_finding_idx, counters);
    Ok(())
}

/// Evaluates one file body inside a language lend (`Some`) or on the no-lend host path (`None`).
pub(crate) fn evaluate_file_body<Pass, Runner, Cat, Inst, F, S, L, H, P>(
    services: EvalServices<'_, Pass, Runner, Cat, Inst>,
    file: &ScanFile<'_, P>,
    demand: &FileDemand,
    mut lent: Option<LentFile<'_, F>>,
    scratch: &mut ScanScratch<'_, S, L, H>,
    findings: &mut FileAnswers<S>,
    sink: &mut dyn FnMut(SinkEvent<'_, '_, S>) -> Result<(), TableError>,
) -> ScanResult
where
    S: Tables,
    L: Locate,
    P: ProjectTables,
    Pass: ScreeningPass<S, L, H, P>,
    Runner: Run<S>,
    Cat: Catalog,
    Inst: Instruments,
    F: FactSource + ?Sized,
{
    let mut counters = ScanCounters::default();
    if lent.is_some() {
        counters.files_lent = Count::from(1_usize);
    }
    let source_bytes = match file.read {
        FileRead::Available { bytes, .. } => bytes,
        FileRead::Missing(_) | FileRead::Unreadable(_) => FileBytes::from(&[][..]),
    };
    emit_requested_notes(file, source_bytes, lent.as_ref(), sink);

    let screened = {
        let file_lend = match &mut lent {
            Some(lent_file) => FileLend::Lent {
                file: &mut lent_file.file,
                symbols: lent_file.symbols,
            },
            None => FileLend::NotLent,
        };
        services.pass.pass(file, file_lend, scratch)
    };
    let Some(core) = scratch.core_mut() else {
        return ScanResult {
            counters,
            status: Ok(()),
        };
    };
    counters.distinct_pairs = core.last_distinct_pairs;
    counters.literal_positions = core.last_literal_positions;

    let eval_start = services.instruments.enter(EXECUTE_SCAN_EVALUATION);
    let verdicts: Vec<Verdict> = screened.rules().iter().map(|rule| rule.verdict).collect();
    let status = run_evaluation_phase(
        services,
        file,
        demand,
        source_bytes,
        &verdicts,
        &mut lent,
        core,
        findings,
        sink,
        &mut counters,
    );
    services.instruments.leave(eval_start, &[]);
    ScanResult { counters, status }
}
