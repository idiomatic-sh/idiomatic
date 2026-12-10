//! Concrete [`ScreeningPassService`] driving the two-pass contents -> fill -> checks workflow
//! and [`ScreenedFile`] operations.

use super::interface::ScreeningPass;
use super::types::{
    FieldVocabulary, FileLend, GroupProjectionBuffers, GroupScreenContext, GroupViewInputs,
    LazyScreenHandles, LendState, LentWalk, ScreenFallbackMaps, ScreenedFile, ScreenedRule,
};
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_inputs::types::{
    FileFactCache, FileInputs, LentProvider, RunWordsView, WordSlice,
};
use crate::scan::concepts::file_relations::types::ExtentBounds;
use crate::scan::concepts::file_visit::types::{
    FrozenScan, GroupKey, GroupWorkerState, PreparedGroup, ScanScratch, ScanScratchCore,
};
use crate::scan::concepts::upfront_fill::service::{fill_group_upfront, sync_group_fact_cache};
use crate::scan::concepts::upfront_fill::types::{GroupRuleEntry, UpfrontFillContext};
use crate::scan::types::{FileBytes, FileLanguage, FileRead, ScanFile, ScanPoint};
use crate::screen::interface::Screen;
use crate::screen::types::{Completeness, ParseRecovery, ProjectionCoverage, Verdict};
use instrumentation::Instruments;
use ryo_language::{
    ByteSlice, FactSource, FileProject, FillCompleteness, NumberedFile, SymbolTable, SymbolText,
    Symbols, SyntaxCompleteness,
};
use ryo_operators::FieldWords;
use ryo_plan::{BindingNumber, RuleCut};
use ryo_relations::{LanguageName, NO_SYMBOL, Relation};
use ryo_symbols::{Dictionary, Intern as _, TextBytes, TextId};
use ryo_table::{Count, Tables};
use ryo_tree::{FileTree, Locate, TreeRead as _};
use std::cell::RefCell;
use std::collections::BTreeMap;

impl<'l, 'a, F> LentWalk<'l, 'a, F>
where
    F: FactSource,
{
    /// Borrows all fields from a `NumberedFile` and its `Symbols` arena.
    #[must_use = "Pass LentWalk into FileLend::Lent for screening."]
    pub fn from_numbered(file: &'l mut NumberedFile<'a, F>, symbols: &'l mut Symbols) -> Self {
        Self {
            tree: file.tree,
            words: file.words,
            fact_words: file.fact_words,
            named_words: file.named_words,
            fields: file.fields,
            completeness: file.completeness,
            notes: file.notes,
            facts: file.facts,
            symbols,
        }
    }
}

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
    F: FactAccess,
{
    match lend {
        FileLend::Lent(file) => {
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

/// Interns per-file grammar field words when the language does not have a fixed field vocabulary.
pub(crate) fn refresh_file_fields<F>(
    lend: &FileLend<'_, '_, F>,
    vocab: FieldVocabulary,
    dict: &mut Dictionary,
    buf: &mut WordSlice,
) where
    F: FactAccess,
{
    if vocab == FieldVocabulary::Fixed {
        return;
    }
    if let FileLend::Lent(num_file) = lend {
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

/// Builds a `FileInputs` view over `inputs` and `fallback` for `Screen::contents`/`checks`.
#[must_use = "Pass the built FileInputs view into Screen::contents or Screen::checks."]
fn make_screen_view<'a, 'f, S, F>(
    inputs: &'a GroupViewInputs<'a, S>,
    tree: &'a FileTree,
    cache: &'a FileFactCache<S>,
    run_words: RunWordsView<'a>,
    lazy: Option<LazyScreenHandles<'a, 'f, S, F>>,
    fallback: &ScreenFallbackMaps<'a>,
) -> FileInputs<'a, 'f, S, F>
where
    S: Tables,
    F: FactAccess,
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
        binding_hosted: &[],
        named_tables: &[],
        named_errors: &[],
        project_tables: &[],
        partial_snapshot: fallback.partial_snapshot,
        run_words_view: run_words,
        lazy_buffers,
        refusal_out: None,
        walk: &inputs.group.walk,
    }
}

/// Groups active non-refused enabled bindings of `file` by `(load, language)`.
#[must_use = "Iterate the grouped bindings to screen each target group."]
pub(crate) fn group_entries_for_file<H, P, O>(
    shared: &FrozenScan<'_, H>,
    file: &ScanFile<'_, P, O>,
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
    F: FactAccess,
{
    match lend {
        FileLend::Lent(num_file) => num_file.tree,
        FileLend::NotLent => empty_tree,
    }
}

/// Collaborator environment injected into [`ScreeningPassService`].
pub trait ScreeningPassEnv: Send + Sync {
    /// Two-pass file screener (`contents` and `checks`).
    type Screen: Screen;
    /// Language symbol table reader for position word projection.
    type Symbols: SymbolTable + Send + Sync;
    /// Measuring adapter for `execute.scan.{contents,fill,checks}`.
    type Instruments: Instruments;
}

/// Counts recorded during the witness checks pass for one group.
struct ChecksCounts {
    /// Distinct literal pairs evaluated.
    distinct_pairs: Count,
    /// Literal positions inspected.
    literal_positions: Count,
}

/// Concrete [`ScreeningPass`] driving contents screening, up-front filling, and witness checks.
#[derive(Debug)]
pub struct ScreeningPassService<E>
where
    E: ScreeningPassEnv,
{
    /// Foreign screen service.
    screen: E::Screen,
    /// Language symbol table collaborator.
    symbols: E::Symbols,
    /// Measuring kit.
    instruments: E::Instruments,
}

impl<E> ScreeningPassService<E>
where
    E: ScreeningPassEnv,
{
    /// Builds the screening pass over `screen`, `symbols`, and `instruments`.
    #[must_use = "Pass ScreeningPassService into ScanService::new."]
    pub fn new(screen: E::Screen, symbols: E::Symbols, instruments: E::Instruments) -> Self {
        Self {
            screen,
            symbols,
            instruments,
        }
    }

    /// Projects per-element language `Symbol` words into run dictionary `TextId`s for contents screening.
    pub(crate) fn project_position_words<F>(
        &self,
        lend: &FileLend<'_, '_, F>,
        source: FileBytes<'_>,
        dict: &mut Dictionary,
        out: &mut Vec<TextId>,
    ) where
        F: FactAccess,
    {
        out.clear();
        let FileLend::Lent(walk) = lend else {
            return;
        };
        if walk.words.is_empty() {
            return;
        }
        let slice = ByteSlice::from(<&[u8]>::from(source));
        out.reserve(walk.words.len());
        for &sym in walk.words {
            if sym == NO_SYMBOL {
                out.push(TextId::from(0_u32));
                continue;
            }
            let id = match self.symbols.text_of(walk.symbols, slice, sym) {
                SymbolText::Text(name) => {
                    dict.intern(TextBytes::from(<&str>::from(name).as_bytes()))
                }
                SymbolText::NoBytes | SymbolText::NotUtf8 => TextId::from(0_u32),
            };
            out.push(id);
        }
    }

    /// Resets the per-group fact cache and refreshes per-file field and position word projections.
    fn prepare_group_projections<S, P, O, F>(
        &self,
        catalog_len: Count,
        group: &PreparedGroup,
        ctx: &GroupScreenContext<'_, P, O>,
        worker_group: &mut GroupWorkerState<S>,
        lend: &FileLend<'_, '_, F>,
        proj_bufs: &mut GroupProjectionBuffers<'_>,
    ) -> FieldVocabulary
    where
        S: Tables,
        F: FactAccess,
    {
        worker_group
            .fact_cache
            .release_all(&mut worker_group.buffers);
        worker_group.fact_cache = FileFactCache::new(catalog_len, ctx.lend_state.fills_complete);
        let vocab = if group.fixed_field_words.as_slice().is_empty() {
            FieldVocabulary::PerFile
        } else {
            FieldVocabulary::Fixed
        };
        refresh_file_fields(
            lend,
            vocab,
            &mut worker_group.dictionary,
            proj_bufs.file_field_words,
        );
        self.project_position_words(
            lend,
            ctx.source_bytes,
            &mut worker_group.dictionary,
            proj_bufs.position_words,
        );
        vocab
    }

    /// Runs the pre-fill contents pass for one group, bypassing contents exclusion on cut bindings.
    fn run_group_contents<S, P, O, F>(
        &self,
        file: &ScanFile<'_, P, O>,
        binding_nums: &[BindingNumber],
        view_inputs: &GroupViewInputs<'_, S>,
        tree: &FileTree,
        worker_group: &mut GroupWorkerState<S>,
        verdicts: &mut [Verdict],
    ) where
        S: Tables,
        F: FactAccess,
    {
        let contents_start = self.instruments.enter(ScanPoint::ScanContents.into());
        if matches!(file.read, FileRead::Available { .. }) {
            let fallback = ScreenFallbackMaps {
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
    fn run_group_checks<S, P, O, F>(
        &self,
        binding_nums: &[BindingNumber],
        view_inputs: &GroupViewInputs<'_, S>,
        ctx: &GroupScreenContext<'_, P, O>,
        lend: &mut FileLend<'_, '_, F>,
        worker_group: &mut GroupWorkerState<S>,
        verdicts: &mut [Verdict],
    ) -> ChecksCounts
    where
        S: Tables,
        F: FactAccess,
    {
        let checks_start = self.instruments.enter(ScanPoint::ScanChecks.into());
        let mut counts = ChecksCounts {
            distinct_pairs: Count::from(0_usize),
            literal_positions: Count::from(0_usize),
        };
        if view_inputs.lend_state.parse == ParseRecovery::Whole {
            let partial_rels: Vec<Relation> = worker_group
                .fact_cache
                .partials_snapshot()
                .into_iter()
                .filter_map(|partial| partial.catalog_relation())
                .collect();
            let fallback = ScreenFallbackMaps {
                partial_snapshot: &partial_rels,
            };
            match lend {
                FileLend::Lent(num_file) => {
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
                            language: ctx.language_name,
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
                    let empty_tree = FileTree::default();
                    let view = make_screen_view::<S, F>(
                        view_inputs,
                        &empty_tree,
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
            counts = ChecksCounts {
                distinct_pairs: worker_group.screen_scratch.distinct_pairs(),
                literal_positions: worker_group.screen_scratch.literal_positions(),
            };
        }
        self.instruments.leave(checks_start, &[]);
        counts
    }

    /// Runs contents -> up-front fill -> checks screening for one prepared group.
    fn screen_one_group<S, L, H, P, O, F>(
        &self,
        key: GroupKey,
        entries: &[GroupRuleEntry],
        ctx: &GroupScreenContext<'_, P, O>,
        lend: &mut FileLend<'_, '_, F>,
        core: &mut ScanScratchCore<'_, S, L, H>,
        results: &mut [ScreenedRule],
    ) where
        S: Tables,
        P: ProjectTables,
        F: FactAccess,
    {
        let catalog = &core.shared.state().catalog;
        let Some(group) = core.shared.state().groups.get(&key) else {
            return;
        };
        let binding_nums: Vec<BindingNumber> = entries.iter().map(|entry| entry.binding).collect();
        let mut verdicts = vec![Verdict::Run; binding_nums.len()];
        let vocab = {
            let Some(worker_group) = core.groups.get_mut(&key) else {
                return;
            };
            self.prepare_group_projections::<S, P, O, F>(
                Count::from(catalog.all.len()),
                group,
                ctx,
                worker_group,
                lend,
                &mut GroupProjectionBuffers {
                    file_field_words: &mut core.file_field_words,
                    position_words: &mut core.position_words,
                },
            )
        };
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
            hosted: core
                .group_host_tables
                .get(&key)
                .unwrap_or(&core.empty_hosts),
        };
        if let Some(worker_group) = core.groups.get_mut(&key) {
            self.run_group_contents::<S, P, O, F>(
                ctx.file,
                &binding_nums,
                &view_inputs,
                lend_tree(lend, &core.empty_tree),
                worker_group,
                &mut verdicts,
            );
        }

        // Reuse any relations already filled by an earlier load group on this (file, language).
        sync_group_fact_cache(key, core.shared, &core.reader_store, &mut core.groups);

        let Some(worker_group) = core.groups.get_mut(&key) else {
            return;
        };
        let fill_start = self.instruments.enter(ScanPoint::ScanFill.into());
        let lent_file = match lend {
            FileLend::Lent(num_file) => Some(num_file),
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

        let counts = self.run_group_checks::<S, P, O, F>(
            &binding_nums,
            &view_inputs,
            ctx,
            lend,
            worker_group,
            &mut verdicts,
        );
        core.last_distinct_pairs = Count::from(
            usize::from(core.last_distinct_pairs)
                .saturating_add(usize::from(counts.distinct_pairs)),
        );
        core.last_literal_positions = Count::from(
            usize::from(core.last_literal_positions)
                .saturating_add(usize::from(counts.literal_positions)),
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
    F: FactAccess,
{
    let fallback = ScreenFallbackMaps {
        partial_snapshot: partial_rels,
    };
    match lend {
        FileLend::Lent(num_file) => {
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
    fn pass<O, F>(
        &self,
        file: &ScanFile<'_, P, O>,
        mut lend: FileLend<'_, '_, F>,
        scratch: &mut ScanScratch<'_, S, L, H>,
    ) -> ScreenedFile
    where
        O: FileProject,
        F: FactAccess,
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
