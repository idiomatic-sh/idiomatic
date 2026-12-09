//! Concrete [`ScreeningPassService`] driving the two-pass contents -> fill -> checks workflow
//! and [`ScreenedFile`] operations.

use super::interface::ScreeningPass;
use super::types::{
    FieldVocabulary, FileLend, GroupViewInputs, LazyScreenHandles, LendState, ScreenedFile,
    ScreenedRule,
};
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::file_inputs::types::{
    FileFactCache, FileInputs, LentProvider, RunWordsView, WordSlice,
};
use crate::scan::concepts::file_relations::types::{CatalogSnapshot, ExtentBounds};
use crate::scan::concepts::file_visit::types::{
    FrozenScan, GroupKey, GroupWorkerState, PreparedGroup, ScanScratch, ScanScratchCore,
};
use crate::scan::concepts::upfront_fill::service::{
    GroupRuleEntry, UpfrontFillContext, fill_group_upfront,
};
use crate::scan::errors::FileRefusal;
use crate::scan::types::{FileBytes, FileLanguage, FileRead, ScanFile, ScanPoint};
use crate::screen::interface::Screen;
use crate::screen::types::{Completeness, ParseRecovery, ProjectionCoverage, Verdict};
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_language::{
    ByteSlice, FactSource, FillCompleteness, SymbolTable as _, SymbolTableService, SymbolText,
    SyntaxCompleteness,
};
use ryo_operators::FieldWords;
use ryo_plan::{BindingNumber, RuleCut};
use ryo_relations::{LanguageName, NO_SYMBOL, Relation, RelationName};
use ryo_symbols::{Dictionary, Intern as _, TextBytes, TextId};
use ryo_table::{Count, Tables};
use ryo_tree::{FileTree, Locate, TreeRead as _};
use std::cell::RefCell;
use std::collections::BTreeMap;

impl ScreenedFile {
    /// Wraps the ordered verdicts returned by a [`ScreeningPass`].
    #[must_use = "Return ScreenedFile from ScreeningPass::pass."]
    pub fn new(rules: Vec<ScreenedRule>) -> Self {
        Self::from(rules)
    }

    /// Borrows the ordered per-binding verdicts for the scan driver.
    #[must_use = "Inspect screened verdicts to skip, certify, or evaluate each binding."]
    pub(crate) fn rules(&self) -> &[ScreenedRule] {
        self.as_ref()
    }
}

/// Computes [`LendState`] from a borrowed [`FileLend`].
#[must_use = "Use LendState to control contents screening, up-front filling, and checks."]
pub(crate) fn lend_completeness<F>(lend: &mut FileLend<'_, '_, F>) -> LendState
where
    F: FactSource + ?Sized,
{
    match lend {
        FileLend::Lent { file, .. } => {
            let syntax_ok = file.completeness.syntax == SyntaxCompleteness::Complete;
            let lexical_ok = file.completeness.lexical == SyntaxCompleteness::Complete;
            let parse = if syntax_ok {
                ParseRecovery::Whole
            } else {
                ParseRecovery::Recovered
            };
            let cov = |ok| {
                if ok {
                    ProjectionCoverage::Complete
                } else {
                    ProjectionCoverage::Partial
                }
            };
            LendState {
                parse,
                completeness: Completeness {
                    kinds: cov(syntax_ok),
                    fields: cov(syntax_ok),
                    words: cov(lexical_ok),
                },
                fills_complete: file.facts.fills_are_complete(),
            }
        }
        FileLend::NotLent => LendState {
            parse: ParseRecovery::Whole,
            completeness: Completeness {
                kinds: ProjectionCoverage::Complete,
                fields: ProjectionCoverage::Complete,
                words: ProjectionCoverage::Complete,
            },
            fills_complete: FillCompleteness::Complete,
        },
    }
}

/// Projects per-element language `Symbol` words into run dictionary `TextId`s for contents screening.
pub(crate) fn project_position_words<F>(
    lend: &FileLend<'_, '_, F>,
    source: FileBytes<'_>,
    dict: &mut Dictionary,
    out: &mut Vec<TextId>,
) where
    F: FactSource + ?Sized,
{
    out.clear();
    let FileLend::Lent { file, symbols } = lend else {
        return;
    };
    if file.words.is_empty() {
        return;
    }
    let slice = ByteSlice::from(<&[u8]>::from(source));
    out.reserve(file.words.len());
    for &sym in file.words {
        if sym == NO_SYMBOL {
            out.push(TextId::from(0_u32));
            continue;
        }
        // ignore: idiomatic.arch/no-concrete-collaborator-in-core - ryo_language::Symbols has no inherent text reader and ScreeningPassEnv does not inject SymbolTable per engine/api.txt
        let id = match SymbolTableService.text_of(symbols, slice, sym) {
            SymbolText::Text(name) => dict.intern(TextBytes::from(<&str>::from(name).as_bytes())),
            SymbolText::NoBytes | SymbolText::NotUtf8 => TextId::from(0_u32),
        };
        out.push(id);
    }
}

/// Interns per-file grammar field words when the language does not have a fixed field vocabulary.
pub(crate) fn refresh_file_fields<F>(
    lend: &FileLend<'_, '_, F>,
    vocab: FieldVocabulary,
    dict: &mut Dictionary,
    buf: &mut WordSlice,
) where
    F: FactSource + ?Sized,
{
    if vocab == FieldVocabulary::Fixed {
        return;
    }
    if let FileLend::Lent { file: num_file, .. } = lend {
        let ids: Vec<_> = num_file
            .fields
            .0
            .iter()
            .map(|name| dict.intern(TextBytes::from(<&str>::from(*name).as_bytes())))
            .collect();
        *buf = WordSlice::from_ids(ids);
    } else {
        *buf = WordSlice::default();
    }
}

/// Empty fallback maps shared by screen views during contents and checks passes.
struct ScreenFallbackMaps<'a, S>
where
    S: Tables,
{
    /// Empty named and project table map.
    empty_tables: &'a BTreeMap<String, S::Table>,
    /// Empty named error map.
    empty_errors: &'a FxHashMap<RelationName, FileRefusal>,
    /// Partial catalog relations snapshot.
    partial_snapshot: &'a [Relation],
}

/// Builds a `FileInputs` view over `inputs` and `fallback` for `Screen::contents`/`checks`.
#[must_use = "Pass the built FileInputs view into Screen::contents or Screen::checks."]
fn make_screen_view<'a, 'f, S, F>(
    inputs: &'a GroupViewInputs<'a, S>,
    tree: &'a FileTree,
    cache: &'a FileFactCache<S>,
    run_words: RunWordsView<'a>,
    lazy: Option<LazyScreenHandles<'a, 'f, S, F>>,
    fallback: &ScreenFallbackMaps<'a, S>,
) -> FileInputs<'a, 'f, S, F>
where
    S: Tables,
    F: FactSource + ?Sized,
{
    let (provider, lazy_buffers) = match lazy {
        Some(handles) => (Some(handles.provider), Some(handles.buffers)),
        None => (None, None),
    };
    FileInputs {
        file: inputs.file_id,
        path: inputs.path,
        source: inputs.source,
        tree,
        parse: inputs.lend_state.parse,
        completeness: inputs.lend_state.completeness,
        position_words: inputs.position_words,
        kind_words: inputs.group.kind_words.as_slice(),
        field_words: match inputs.vocab {
            FieldVocabulary::Fixed => FieldWords::Fixed(inputs.field_words),
            FieldVocabulary::PerFile => FieldWords::File(inputs.field_words),
        },
        text_kinds: &inputs.group.text_kinds,
        bound: &inputs.group.bound,
        catalog: inputs.catalog,
        reader_store: inputs.reader_store,
        cache,
        provider,
        hosted: inputs.hosted,
        named_tables: fallback.empty_tables,
        named_errors: fallback.empty_errors,
        project_tables: fallback.empty_tables,
        partial_snapshot: fallback.partial_snapshot,
        run_words_view: run_words,
        lazy_buffers,
        refusal_out: None,
        walk: &inputs.group.walk,
    }
}

/// Groups active non-refused enabled bindings of `file` by `(load, language)`.
#[must_use = "Iterate the grouped bindings to screen each target group."]
pub(crate) fn group_entries_for_file<H, P>(
    shared: &FrozenScan<'_, H>,
    file: &ScanFile<'_, P>,
) -> BTreeMap<GroupKey, Vec<GroupRuleEntry>> {
    let mut by_group: BTreeMap<GroupKey, Vec<GroupRuleEntry>> = BTreeMap::new();
    for (rule_idx, enabled) in file.rules.rules.iter().enumerate() {
        let Some(spec) = shared.state().bindings.get(usize::from(enabled.binding.0)) else {
            continue;
        };
        let key = GroupKey {
            load: spec.load,
            language: file.language,
        };
        let Some(group) = shared.state().groups.get(&key) else {
            continue;
        };
        if !group.refusals.contains_key(&enabled.binding)
            && let Some(&binding) = group.place_to_binding.get(&enabled.binding)
        {
            by_group.entry(key).or_default().push(GroupRuleEntry {
                rule_index: Count::from(rule_idx),
                binding,
                layout: spec.layout,
            });
        }
    }
    by_group
}

/// Returns the lent syntax tree when lent, or `empty_tree` on the no-lend path.
#[must_use = "Pass the selected tree into ScreenViewContext."]
fn lend_tree<'a, F>(lend: &'a FileLend<'a, '_, F>, empty_tree: &'a FileTree) -> &'a FileTree
where
    F: FactSource + ?Sized,
{
    match lend {
        FileLend::Lent { file: num_file, .. } => num_file.tree,
        FileLend::NotLent => empty_tree,
    }
}

/// Resets the per-group fact cache and refreshes per-file field and position word projections.
fn prepare_group_projections<S, F>(
    catalog: &CatalogSnapshot,
    group: &PreparedGroup,
    worker_group: &mut GroupWorkerState<S>,
    lend: &FileLend<'_, '_, F>,
    source_bytes: FileBytes<'_>,
    fills_complete: FillCompleteness,
    proj_bufs: (&mut WordSlice, &mut Vec<TextId>),
) -> FieldVocabulary
where
    S: Tables,
    F: FactSource + ?Sized,
{
    let (file_field_words, position_words) = proj_bufs;
    worker_group
        .fact_cache
        .release_all(&mut worker_group.buffers);
    worker_group.fact_cache = FileFactCache::new(Count::from(catalog.all.len()), fills_complete);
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

/// Read-only per-file parameters shared across groups screened by [`ScreeningPassService`].
struct GroupScreenContext<'a, P> {
    /// File request being scanned.
    file: &'a ScanFile<'a, P>,
    /// File raw bytes.
    source_bytes: FileBytes<'a>,
    /// Extracted lend completeness state.
    lend_state: LendState,
    /// Producing language name.
    language_name: &'a LanguageName,
}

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

    /// Runs the pre-fill contents pass for one group, bypassing contents exclusion on cut bindings.
    fn run_group_contents<S, P, F>(
        &self,
        file: &ScanFile<'_, P>,
        binding_nums: &[BindingNumber],
        view_inputs: &GroupViewInputs<'_, S>,
        tree: &FileTree,
        worker_group: &mut GroupWorkerState<S>,
        verdicts: &mut [Verdict],
    ) where
        S: Tables,
        F: FactSource + ?Sized,
    {
        let contents_start = self.instruments.enter(ScanPoint::ScanContents.into());
        if matches!(file.read, FileRead::Available { .. }) {
            let empty_tables = BTreeMap::new();
            let empty_errors = FxHashMap::default();
            let fallback = ScreenFallbackMaps {
                empty_tables: &empty_tables,
                empty_errors: &empty_errors,
                partial_snapshot: &[],
            };
            let view = make_screen_view::<S, F>(
                view_inputs,
                tree,
                &worker_group.fact_cache,
                RunWordsView::Borrowed(&worker_group.dictionary),
                None,
                &fallback,
            );
            self.screen.contents(
                &view_inputs.group.screens,
                binding_nums,
                &view,
                &mut worker_group.screen_scratch,
                verdicts,
            );
            for (verdict, &binding_num) in verdicts.iter_mut().zip(binding_nums.iter()) {
                if matches!(
                    ryo_programs::bound_cut(&view_inputs.group.bound, binding_num),
                    RuleCut::Split(_)
                ) {
                    *verdict = Verdict::Run;
                }
            }
        }
        self.instruments.leave(contents_start, &[]);
    }

    /// Runs the post-fill witness checks pass for one group when syntax parsing was whole,
    /// wiring lazy first-use catalog fills when a language file is lent.
    fn run_group_checks<S, F>(
        &self,
        binding_nums: &[BindingNumber],
        view_inputs: &GroupViewInputs<'_, S>,
        language_name: &LanguageName,
        empty_tree: &FileTree,
        lend: &mut FileLend<'_, '_, F>,
        (worker_group, verdicts): (&mut GroupWorkerState<S>, &mut [Verdict]),
    ) -> (Count, Count)
    where
        S: Tables,
        F: FactSource + ?Sized,
    {
        let checks_start = self.instruments.enter(ScanPoint::ScanChecks.into());
        let mut counts = (Count::from(0_usize), Count::from(0_usize));
        if view_inputs.lend_state.parse == ParseRecovery::Whole {
            let partial_rels: Vec<Relation> = worker_group
                .fact_cache
                .partials_snapshot()
                .into_iter()
                .filter_map(|partial| partial.catalog_relation())
                .collect();
            let empty_tables = BTreeMap::new();
            let empty_errors = FxHashMap::default();
            let fallback = ScreenFallbackMaps {
                empty_tables: &empty_tables,
                empty_errors: &empty_errors,
                partial_snapshot: &partial_rels,
            };
            match lend {
                FileLend::Lent { file: num_file, .. } => {
                    let bounds = ExtentBounds {
                        home: view_inputs.file_id,
                        elements: Count::from(usize::from(num_file.tree.element_count())),
                        bytes: Count::from(<&[u8]>::from(view_inputs.source).len()),
                    };
                    let facts_cell = RefCell::new(&mut *num_file.facts);
                    let file_words_cell = RefCell::new(&mut *num_file.fact_words);
                    let word_cache_cell =
                        RefCell::new(std::mem::take(&mut worker_group.file_word_cache));
                    let buffers_cell = RefCell::new(&mut worker_group.buffers);
                    let run_words_cell = RefCell::new(&mut worker_group.dictionary);
                    let lazy = LazyScreenHandles {
                        provider: LentProvider {
                            facts: &facts_cell,
                            file_words: &file_words_cell,
                            language: language_name,
                            bounds,
                            reserved: &worker_group.reserved,
                            word_cache: &word_cache_cell,
                        },
                        buffers: &buffers_cell,
                    };
                    let view = make_screen_view::<S, F>(
                        view_inputs,
                        num_file.tree,
                        &worker_group.fact_cache,
                        RunWordsView::Lazy(&run_words_cell),
                        Some(lazy),
                        &fallback,
                    );
                    self.screen.checks(
                        &view_inputs.group.screens,
                        binding_nums,
                        &view,
                        &mut worker_group.screen_scratch,
                        verdicts,
                    );
                    worker_group.file_word_cache = word_cache_cell.into_inner();
                }
                FileLend::NotLent => {
                    let view = make_screen_view::<S, F>(
                        view_inputs,
                        empty_tree,
                        &worker_group.fact_cache,
                        RunWordsView::Borrowed(&worker_group.dictionary),
                        None,
                        &fallback,
                    );
                    self.screen.checks(
                        &view_inputs.group.screens,
                        binding_nums,
                        &view,
                        &mut worker_group.screen_scratch,
                        verdicts,
                    );
                }
            }
            counts = (
                worker_group.screen_scratch.distinct_pairs(),
                worker_group.screen_scratch.literal_positions(),
            );
        }
        self.instruments.leave(checks_start, &[]);
        counts
    }

    /// Runs contents -> up-front fill -> checks screening for one prepared group.
    fn screen_one_group<S, L, H, P, F>(
        &self,
        key: GroupKey,
        entries: &[GroupRuleEntry],
        ctx: &GroupScreenContext<'_, P>,
        lend: &mut FileLend<'_, '_, F>,
        core: &mut ScanScratchCore<'_, S, L, H>,
        results: &mut [ScreenedRule],
    ) where
        S: Tables,
        P: ProjectTables,
        F: FactSource + ?Sized,
    {
        let catalog = &core.shared.state().catalog;
        let (Some(group), Some(worker_group)) = (
            core.shared.state().groups.get(&key),
            core.groups.get_mut(&key),
        ) else {
            return;
        };
        let vocab = prepare_group_projections::<S, F>(
            catalog,
            group,
            worker_group,
            lend,
            ctx.source_bytes,
            ctx.lend_state.fills_complete,
            (&mut core.file_field_words, &mut core.position_words),
        );
        let binding_nums: Vec<BindingNumber> = entries.iter().map(|entry| entry.binding).collect();
        let mut verdicts = vec![Verdict::Run; binding_nums.len()];
        let field_words = match vocab {
            FieldVocabulary::Fixed => group.fixed_field_words.as_slice(),
            FieldVocabulary::PerFile => core.file_field_words.as_slice(),
        };
        let pos_words = (!core.position_words.is_empty()).then_some(core.position_words.as_slice());

        let view_inputs = GroupViewInputs {
            file_id: ctx.file.file,
            path: ctx.file.path,
            source: ctx.source_bytes,
            lend_state: ctx.lend_state,
            position_words: pos_words,
            group,
            catalog,
            field_words,
            vocab,
            reader_store: &core.reader_store,
            hosted: &core.host_by_number,
        };
        self.run_group_contents::<S, P, F>(
            ctx.file,
            &binding_nums,
            &view_inputs,
            lend_tree(lend, &core.empty_tree),
            worker_group,
            &mut verdicts,
        );

        let fill_start = self.instruments.enter(ScanPoint::ScanFill.into());
        let lent_file = match lend {
            FileLend::Lent { file: num_file, .. } => Some(&mut **num_file),
            FileLend::NotLent => None,
        };
        let fill_ctx = UpfrontFillContext {
            catalog,
            group,
            entries,
            binding_nums: &binding_nums,
            verdicts: &verdicts,
            fills_complete: ctx.lend_state.fills_complete,
            language_name: ctx.language_name,
            source_bytes: Count::from(<&[u8]>::from(ctx.source_bytes).len()),
            file: ctx.file,
        };
        fill_group_upfront(&fill_ctx, lent_file, worker_group);
        self.instruments.leave(fill_start, &[]);

        let (pairs, positions) = self.run_group_checks::<S, F>(
            &binding_nums,
            &view_inputs,
            ctx.language_name,
            &core.empty_tree,
            lend,
            (worker_group, &mut verdicts),
        );
        core.last_distinct_pairs =
            Count::from(usize::from(core.last_distinct_pairs).saturating_add(usize::from(pairs)));
        core.last_literal_positions = Count::from(
            usize::from(core.last_literal_positions).saturating_add(usize::from(positions)),
        );
        for (entry, verdict) in entries.iter().zip(verdicts) {
            if let Some(slot) = results.get_mut(usize::from(entry.rule_index)) {
                slot.verdict = verdict;
            }
        }
    }
}

/// Test-only helper invoking `visit` with a checks-phase `FileInputs` view (wiring lazy fills when lent).
#[cfg(test)]
pub(super) fn with_checks_view_for_test<S, F, R>(
    view_inputs: &GroupViewInputs<'_, S>,
    language_name: &LanguageName,
    empty_tree: &FileTree,
    lend: &mut FileLend<'_, '_, F>,
    worker_group: &mut GroupWorkerState<S>,
    partial_rels: &[Relation],
    visit: impl FnOnce(&FileInputs<'_, '_, S, F>, &mut crate::screen::types::ScreenScratch) -> R,
) -> R
where
    S: Tables,
    F: FactSource + ?Sized,
{
    let empty_tables = BTreeMap::new();
    let empty_errors = FxHashMap::default();
    let fallback = ScreenFallbackMaps {
        empty_tables: &empty_tables,
        empty_errors: &empty_errors,
        partial_snapshot: partial_rels,
    };
    match lend {
        FileLend::Lent { file: num_file, .. } => {
            let bounds = ExtentBounds {
                home: view_inputs.file_id,
                elements: Count::from(usize::from(num_file.tree.element_count())),
                bytes: Count::from(<&[u8]>::from(view_inputs.source).len()),
            };
            let facts_cell = RefCell::new(&mut *num_file.facts);
            let file_words_cell = RefCell::new(&mut *num_file.fact_words);
            let word_cache_cell = RefCell::new(std::mem::take(&mut worker_group.file_word_cache));
            let buffers_cell = RefCell::new(&mut worker_group.buffers);
            let run_words_cell = RefCell::new(&mut worker_group.dictionary);
            let lazy = LazyScreenHandles {
                provider: LentProvider {
                    facts: &facts_cell,
                    file_words: &file_words_cell,
                    language: language_name,
                    bounds,
                    reserved: &worker_group.reserved,
                    word_cache: &word_cache_cell,
                },
                buffers: &buffers_cell,
            };
            let view = make_screen_view::<S, F>(
                view_inputs,
                num_file.tree,
                &worker_group.fact_cache,
                RunWordsView::Lazy(&run_words_cell),
                Some(lazy),
                &fallback,
            );
            let out = visit(&view, &mut worker_group.screen_scratch);
            worker_group.file_word_cache = word_cache_cell.into_inner();
            out
        }
        FileLend::NotLent => {
            let view = make_screen_view::<S, F>(
                view_inputs,
                empty_tree,
                &worker_group.fact_cache,
                RunWordsView::Borrowed(&worker_group.dictionary),
                None,
                &fallback,
            );
            visit(&view, &mut worker_group.screen_scratch)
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
        let language_name = match file.language {
            FileLanguage::Claimed(lang_num) => {
                let idx = usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX);
                match shared.state().languages.get(idx) {
                    Some(lang) => lang.connection.name().clone(),
                    None => LanguageName::from(String::new()),
                }
            }
            FileLanguage::Unclaimed => LanguageName::from(String::new()),
        };

        let by_group = group_entries_for_file(shared, file);
        let ctx = GroupScreenContext {
            file,
            source_bytes,
            lend_state,
            language_name: &language_name,
        };

        for (key, entries) in by_group {
            self.screen_one_group(key, &entries, &ctx, &mut lend, core, &mut results);
        }
        ScreenedFile::new(results)
    }
}
