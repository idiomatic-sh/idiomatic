//! Concrete [`ScreeningPassService`] driving the two-pass contents -> fill -> checks workflow.

use super::interface::ScreeningPass;
use super::schema::{
    FieldVocabulary, GroupViewInputs, group_entries_for_file, lend_completeness, lend_tree,
    make_screen_view, project_position_words, refresh_file_fields, with_checks_view,
};
use super::types::{FileLend, ScreenedFile, ScreenedRule};
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::file_inputs::types::{FileFactCache, RunWordsView};
use crate::scan::concepts::file_visit::types::{GroupKey, GroupWorkerState, ScanScratch};
use crate::scan::concepts::upfront_fill::service::{GroupRuleEntry, fill_group_upfront};
use crate::scan::constants::{EXECUTE_SCAN_CHECKS, EXECUTE_SCAN_CONTENTS, EXECUTE_SCAN_FILL};
use crate::scan::types::{FileBytes, FileLanguage, FileRead, ScanFile};
use crate::screen::interface::Screen;
use crate::screen::types::{ParseRecovery, Verdict};
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_language::FactSource;
use ryo_plan::{BindingNumber, RuleCut};
use ryo_relations::{Catalog as _, CatalogService, LanguageName, Relation};
use ryo_table::{Count, Tables};
use ryo_tree::{FileTree, Locate};

/// Collaborator environment injected into [`ScreeningPassService`].
pub trait ScreeningPassEnv: Send + Sync {
    /// Two-pass file screener (`contents` and `checks`).
    type Screen: Screen;
    /// Measuring adapter for `execute.scan.{contents,fill,checks}`.
    type Instruments: Instruments;
}

/// Concrete [`ScreeningPass`] driving contents screening, up-front filling, and witness checks.
#[derive(Debug)]
pub struct ScreeningPassService<E>
where
    E: ScreeningPassEnv,
{
    /// Foreign screen service.
    screen: E::Screen,
    /// Measuring kit.
    instruments: E::Instruments,
}

impl<E> ScreeningPassService<E>
where
    E: ScreeningPassEnv,
{
    /// Builds the screening pass over `screen` and `instruments`.
    #[must_use = "Pass ScreeningPassService into ScanService::new."]
    pub fn new(screen: E::Screen, instruments: E::Instruments) -> Self {
        Self {
            screen,
            instruments,
        }
    }
}

/// Runs the pre-fill contents pass for one group, bypassing contents exclusion on cut bindings.
#[expect(
    clippy::too_many_arguments,
    reason = "Contents screening bridges service, file, group, bindings, view inputs, tree, cache, dictionary, scratch, and verdicts."
)]
fn run_group_contents<S, P, F, E>(
    service: &ScreeningPassService<E>,
    file: &ScanFile<'_, P>,
    group: &crate::scan::concepts::file_visit::types::PreparedGroup,
    binding_nums: &[BindingNumber],
    view_inputs: &GroupViewInputs<'_, S>,
    tree: &FileTree,
    cache: &FileFactCache<S>,
    dictionary: &ryo_symbols::Dictionary,
    screen_scratch: &mut crate::screen::types::ScreenScratch,
    verdicts: &mut [Verdict],
) where
    S: Tables,
    F: FactSource + ?Sized,
    E: ScreeningPassEnv,
{
    let contents_start = service.instruments.enter(EXECUTE_SCAN_CONTENTS);
    if matches!(file.read, FileRead::Available { .. }) {
        let empty_named = FxHashMap::default();
        let empty_err = FxHashMap::default();
        let view = make_screen_view::<S, F>(
            view_inputs,
            tree,
            cache,
            RunWordsView::Borrowed(dictionary),
            None,
            &empty_named,
            &empty_err,
            &[],
        );
        service.screen.contents(
            &group.screens,
            binding_nums,
            &view,
            screen_scratch,
            verdicts,
        );
        for (verdict, &binding_num) in verdicts.iter_mut().zip(binding_nums.iter()) {
            if matches!(
                ryo_programs::bound_cut(&group.bound, binding_num),
                RuleCut::Split(_)
            ) {
                *verdict = Verdict::Run;
            }
        }
    }
    service.instruments.leave(contents_start, &[]);
}

/// Runs the post-fill witness checks pass for one group when syntax parsing was whole,
/// wiring lazy first-use catalog fills when a language file is lent.
#[expect(
    clippy::too_many_arguments,
    reason = "Checks screening needs service, group, bindings, view inputs, lend, worker group, counters, and verdicts."
)]
fn run_group_checks<S, F, E>(
    service: &ScreeningPassService<E>,
    group: &crate::scan::concepts::file_visit::types::PreparedGroup,
    binding_nums: &[BindingNumber],
    view_inputs: &GroupViewInputs<'_, S>,
    language_name: &LanguageName,
    empty_tree: &FileTree,
    lend: &mut FileLend<'_, '_, F>,
    worker_group: &mut GroupWorkerState<S>,
    last_distinct_pairs: &mut Count,
    last_literal_positions: &mut Count,
    verdicts: &mut [Verdict],
) where
    S: Tables,
    F: FactSource + ?Sized,
    E: ScreeningPassEnv,
{
    let checks_start = service.instruments.enter(EXECUTE_SCAN_CHECKS);
    if view_inputs.lend_state.parse == ParseRecovery::Whole {
        let partial_rels: Vec<Relation> = worker_group
            .fact_cache
            .partials_snapshot()
            .into_iter()
            .filter_map(|partial| partial.catalog_relation())
            .collect();
        with_checks_view(
            view_inputs,
            language_name,
            empty_tree,
            lend,
            worker_group,
            &partial_rels,
            |view, scratch| {
                service
                    .screen
                    .checks(&group.screens, binding_nums, view, scratch, verdicts);
            },
        );
        *last_distinct_pairs = Count::from(
            usize::from(*last_distinct_pairs)
                .saturating_add(usize::from(worker_group.screen_scratch.distinct_pairs())),
        );
        *last_literal_positions = Count::from(
            usize::from(*last_literal_positions)
                .saturating_add(usize::from(worker_group.screen_scratch.literal_positions())),
        );
    }
    service.instruments.leave(checks_start, &[]);
}

/// Resets the per-group fact cache and refreshes per-file field and position word projections.
fn prepare_group_projections<S, F>(
    group: &crate::scan::concepts::file_visit::types::PreparedGroup,
    worker_group: &mut GroupWorkerState<S>,
    lend: &FileLend<'_, '_, F>,
    source_bytes: FileBytes<'_>,
    fills_complete: ryo_language::FillCompleteness,
    file_field_words: &mut crate::scan::concepts::file_inputs::types::WordSlice,
    position_words: &mut Vec<ryo_symbols::TextId>,
) -> FieldVocabulary
where
    S: Tables,
    F: FactSource + ?Sized,
{
    worker_group
        .fact_cache
        .release_all(&mut worker_group.buffers);
    worker_group.fact_cache =
        FileFactCache::new(Count::from(CatalogService.all().len()), fills_complete);
    let vocab = if group.fixed_field_words.as_slice().is_empty() {
        FieldVocabulary::PerFile
    } else {
        FieldVocabulary::Fixed
    };
    refresh_file_fields(lend, vocab, &mut worker_group.dictionary, file_field_words);
    project_position_words(
        lend,
        source_bytes,
        &mut worker_group.dictionary,
        position_words,
    );
    vocab
}

/// Runs contents -> up-front fill -> checks screening for one prepared group.
#[expect(
    clippy::too_many_arguments,
    reason = "Group screening coordinates screen service, instruments, file lend, group state, and verdicts."
)]
fn screen_one_group<S, L, H, P, F, E>(
    service: &ScreeningPassService<E>,
    key: GroupKey,
    entries: &[GroupRuleEntry],
    file: &ScanFile<'_, P>,
    source_bytes: FileBytes<'_>,
    lend_state: super::schema::LendState,
    walk_engine: Option<&dyn ryo_language::WalkEngine>,
    language_name: &LanguageName,
    lend: &mut FileLend<'_, '_, F>,
    core: &mut crate::scan::concepts::file_visit::types::ScanScratchCore<'_, S, L, H>,
    results: &mut [ScreenedRule],
) where
    S: Tables,
    L: Locate,
    P: ProjectTables,
    F: FactSource + ?Sized,
    E: ScreeningPassEnv,
{
    let (Some(group), Some(worker_group)) = (
        core.shared.state().groups.get(&key),
        core.groups.get_mut(&key),
    ) else {
        return;
    };
    let vocab = prepare_group_projections::<S, F>(
        group,
        worker_group,
        lend,
        source_bytes,
        lend_state.fills_complete,
        &mut core.file_field_words,
        &mut core.position_words,
    );
    let binding_nums: Vec<BindingNumber> = entries.iter().map(|entry| entry.binding).collect();
    let mut verdicts = vec![Verdict::Run; binding_nums.len()];
    let field_words = match vocab {
        FieldVocabulary::Fixed => group.fixed_field_words.as_slice(),
        FieldVocabulary::PerFile => core.file_field_words.as_slice(),
    };
    let pos_words = (!core.position_words.is_empty()).then_some(core.position_words.as_slice());

    let view_inputs = GroupViewInputs {
        file_id: file.file,
        path: file.path,
        source: source_bytes,
        lend_state,
        position_words: pos_words,
        group,
        field_words,
        vocab,
        reader_store: &core.reader_store,
        hosted: &core.host_by_number,
        walk: walk_engine,
    };
    run_group_contents::<S, P, F, E>(
        service,
        file,
        group,
        &binding_nums,
        &view_inputs,
        lend_tree(lend, &core.empty_tree),
        &worker_group.fact_cache,
        &worker_group.dictionary,
        &mut worker_group.screen_scratch,
        &mut verdicts,
    );

    let fill_start = service.instruments.enter(EXECUTE_SCAN_FILL);
    let lent_file = match lend {
        FileLend::Lent { file: num_file, .. } => Some(&mut **num_file),
        FileLend::NotLent => None,
    };
    fill_group_upfront(
        group,
        entries,
        &binding_nums,
        &verdicts,
        lend_state.fills_complete,
        walk_engine,
        language_name,
        Count::from(<&[u8]>::from(source_bytes).len()),
        file,
        lent_file,
        worker_group,
    );
    service.instruments.leave(fill_start, &[]);

    run_group_checks::<S, F, E>(
        service,
        group,
        &binding_nums,
        &view_inputs,
        language_name,
        &core.empty_tree,
        lend,
        worker_group,
        &mut core.last_distinct_pairs,
        &mut core.last_literal_positions,
        &mut verdicts,
    );
    for (entry, verdict) in entries.iter().zip(verdicts) {
        if let Some(slot) = results.get_mut(usize::from(entry.rule_index)) {
            slot.verdict = verdict;
        }
    }
}

impl<S, L, H, P, E> ScreeningPass<S, L, H, P> for ScreeningPassService<E>
where
    S: Tables,
    L: Locate,
    P: ProjectTables,
    E: ScreeningPassEnv,
{
    fn pass<F>(
        &self,
        file: &ScanFile<'_, P>,
        mut lend: FileLend<'_, '_, F>,
        scratch: &mut ScanScratch<'_, S, L, H>,
    ) -> ScreenedFile
    where
        F: FactSource + ?Sized,
    {
        let mut results: Vec<ScreenedRule> = file
            .rules
            .rules
            .iter()
            .map(|rule| ScreenedRule {
                binding: rule.binding,
                verdict: Verdict::Run,
            })
            .collect();
        if results.is_empty() {
            return ScreenedFile::new(results);
        }

        let lend_state = lend_completeness(&mut lend);
        let source_bytes = match file.read {
            FileRead::Available { bytes, .. } => bytes,
            FileRead::Missing(_) | FileRead::Unreadable(_) => FileBytes::from(&[][..]),
        };

        let Some(core) = scratch.core_mut() else {
            return ScreenedFile::new(results);
        };
        core.last_distinct_pairs = Count::from(0_usize);
        core.last_literal_positions = Count::from(0_usize);

        let shared = core.shared;
        let (walk_engine, language_name) = match file.language {
            FileLanguage::Claimed(lang_num) => {
                let idx = usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX);
                match shared.state().languages.get(idx) {
                    Some(lang) => (Some(lang.connection.walk()), lang.connection.name().clone()),
                    None => (None, LanguageName::from(String::new())),
                }
            }
            FileLanguage::Unclaimed => (None, LanguageName::from(String::new())),
        };

        let by_group = group_entries_for_file(shared, file);

        for (key, entries) in by_group {
            screen_one_group(
                self,
                key,
                &entries,
                file,
                source_bytes,
                lend_state,
                walk_engine,
                &language_name,
                &mut lend,
                core,
                &mut results,
            );
        }
        ScreenedFile::new(results)
    }
}
