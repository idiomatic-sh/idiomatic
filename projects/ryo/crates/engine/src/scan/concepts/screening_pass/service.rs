//! Concrete [`ScreeningPassService`] driving the two-pass contents -> fill -> checks workflow
//! and [`ScreenedFile`] operations.

use super::interface::ScreeningPass;
use super::types::{
    ContentsPhaseState, FieldVocabulary, FileLend, GroupProjectionBuffers, GroupProjectionState,
    GroupScreenContext, GroupViewInputs, LazyScreenHandles, LentWalk, ScreenedFile, ScreenedRule,
    WordProjectionMode, WordProjectionRequest, WordProjectionState,
};
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_inputs::service::FactCacheReset;
use crate::scan::concepts::file_inputs::types::{
    FileFactCache, FileInputs, LentProvider, RunWordsView,
};
use crate::scan::concepts::file_relations::types::ExtentBounds;
use crate::scan::concepts::file_visit::types::{
    GroupKey, GroupWorkerState, PreparedGroup, ScanScratch, ScanScratchCore,
};
use crate::scan::concepts::upfront_fill::service::UpfrontWords;
use crate::scan::concepts::upfront_fill::types::{GroupRuleEntry, UpfrontFillContext};
use crate::scan::concepts::word_projection::service::{
    FileEntryGrouper, can_find_only, contents_needs_position_words, is_normalizable_bare_word,
    lend_completeness, surviving_word_demand,
};
use crate::scan::types::{FileBytes, FileLanguage, FileRead, ScanFile, ScanPoint};
use crate::screen::concepts::screen_results::interface::ScreenResults as _;
use crate::screen::interface::ScreenServicePort as Screen;
use crate::screen::types::{NonAsciiBareWord, ParseRecovery, Verdict};
use instrumentation::Instruments;
use ryo_language::{
    ByteSlice, FactSource, FileProject, NumberedFile, SymbolTable, SymbolText, Symbols,
};
use ryo_operators::FieldWords;
use ryo_plan::{lower::types::BindingNumber, partition::types::RuleCut};
use ryo_relations::{description::types::LanguageName, terms::types::Symbol};
use ryo_symbols::{
    intern::{interface::InternServicePort as _, types::Dictionary},
    lookup::{
        interface::LookupServicePort as _,
        types::{TextBytes, TextId, TextLookup},
    },
};
use ryo_table::{table::types::Count, worker_tables::interface::WorkerTablesServicePort as Tables};
use ryo_tree::{
    locate::interface::LocateServicePort as Locate, tree_read::types::FileColumns,
    tree_read::types::Presence,
};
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

/// Builds an [`UpfrontFillContext`] for either pre-checks upfront fills or post-checks tail fills.
fn build_fill_ctx<'a, P, O>(
    catalog: &'a crate::scan::concepts::file_relations::types::CatalogSnapshot,
    group: &'a PreparedGroup,
    entries: &'a [GroupRuleEntry],
    binding_nums: &'a [BindingNumber],
    verdicts: &'a [Verdict],
    ctx: &'a GroupScreenContext<'a, P, O>,
) -> UpfrontFillContext<'a, P, O> {
    UpfrontFillContext {
        catalog,
        group,
        entries,
        binding_nums,
        verdicts,
        language_name: ctx.language_name,
        source_bytes: Count::from(<&[u8]>::from(ctx.source_bytes).len()),
        file: ctx.file,
    }
}

/// Returns the lent syntax tree when lent, or `empty_tree` on the no-lend path.
#[must_use = "Pass the selected tree into ScreenViewContext."]
fn lend_tree<'a, F>(lend: &'a FileLend<'a, '_, F>, empty_tree: &'a FileColumns) -> &'a FileColumns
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
    /// Table mappings selected for the worker.
    type Table: ryo_table::table::interface::TableServicePort;
    /// Worker-owned syntax services.
    type Trees: ryo_tree::trees::interface::TreesServicePort;
    /// Resolve screening vocabulary.
    type Dictionaries: ryo_symbols::intern::interface::InternServicePort<Instruments = Self::Instruments>;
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
pub struct ScreeningPassService<E>
where
    E: ScreeningPassEnv,
{
    /// Fill file inputs.
    upfront: UpfrontWords<
        E::Dictionaries,
        E::Table,
        <E::Trees as ryo_tree::trees::interface::TreesServicePort>::Lookup,
    >,
    /// Bind grammar fields.
    fields: crate::scan::concepts::word_projection::service::FieldWords<E::Dictionaries>,
    /// Clears fact state at each file boundary.
    cache_reset: FactCacheReset<E::Instruments>,
    /// Partition file work before applying screens.
    grouper: FileEntryGrouper<E::Instruments>,
    /// Foreign screen service.
    screen: E::Screen,
    /// Language symbol table collaborator.
    symbols: E::Symbols,
    /// Measuring kit.
    instruments: E::Instruments,
}

impl<E: ScreeningPassEnv> core::fmt::Debug for ScreeningPassService<E> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ScreeningPassService")
            .finish_non_exhaustive()
    }
}

impl<E> ScreeningPassService<E>
where
    E: ScreeningPassEnv,
{
    /// Builds a `FileInputs` view over `inputs` for `Screen::contents`/`checks`.
    #[must_use = "Pass the built FileInputs view into Screen::contents or Screen::checks."]
    pub(super) fn make_screen_view<'a, 'f, S, F>(
        &'a self,
        inputs: &'a GroupViewInputs<'a, S>,
        tree: &'a FileColumns,
        cache: &'a FileFactCache<S>,
        run_words: RunWordsView<'a>,
        lazy: Option<LazyScreenHandles<'a, 'f, S, F>>,
    ) -> FileInputs<
        'a,
        'f,
        S,
        F,
        E::Dictionaries,
        E::Table,
        <E::Trees as ryo_tree::trees::interface::TreesServicePort>::Lookup,
    >
    where
        S: Tables,
        F: FactAccess,
    {
        let (provider, lazy_buffers) = match lazy {
            Some(handles) => (Some(handles.provider), Some(handles.buffers)),
            None => (None, None),
        };
        FileInputs {
            catalog_words: &self.upfront.catalog,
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
            run_words_view: run_words,
            lazy_buffers,
            refusal_out: None,
            walk: &inputs.group.walk,
            file_language: inputs.file_language,
            demanded_catalog: RefCell::new(Vec::new()),
        }
    }
    /// Completes post-checks tail fills and writes group screening verdicts.
    fn finish_group_screen<S, P, O, I>(
        &self,
        post_fill_ctx: &UpfrontFillContext<'_, P, O>,
        worker_group: &mut GroupWorkerState<S>,
        entries: &[GroupRuleEntry],
        verdicts: &[Verdict],
        results: &mut [ScreenedRule],
    ) where
        I: Instruments,
        S: Tables,
        P: ProjectTables<I>,
    {
        self.upfront
            .fill_surviving_tail_engine_and_project(post_fill_ctx, worker_group);
        for (entry, &verdict) in entries.iter().zip(verdicts.iter()) {
            if let Some(slot) = results.get_mut(usize::from(entry.rule_index)) {
                slot.verdict = verdict;
            }
        }
    }
    /// Builds the screening pass over `screen`, `symbols`, and `instruments`.
    #[must_use = "Pass ScreeningPassService into ScanService::new."]
    pub fn new(
        screen: E::Screen,
        symbols: E::Symbols,
        dictionaries: E::Dictionaries,
        table: E::Table,
        trees: &E::Trees,
        instruments: E::Instruments,
    ) -> Self {
        Self {
            fields: crate::scan::concepts::word_projection::service::FieldWords::new(
                dictionaries.clone(),
            ),
            upfront: UpfrontWords::new(
                dictionaries,
                table,
                ryo_tree::trees::interface::TreesServicePort::lookup(trees).clone(),
            ),
            cache_reset: FactCacheReset::new(instruments.clone()),
            grouper: FileEntryGrouper::new(instruments.clone()),
            screen,
            symbols,
            instruments,
        }
    }

    /// Projects per-element language `Symbol` words into run dictionary `TextId`s using a dense
    /// per-file `Symbol -> TextId` cache (`cache`) and either read-only lookup (`FindOnly`) or
    /// full interning (`Intern`). Returns `NonAsciiBareWord::Present` if any distinct token is a
    /// bare non-ASCII identifier-like word whose Unicode normalization could differ from raw bytes.
    pub(crate) fn project_position_words<F>(
        &self,
        lend: &FileLend<'_, '_, F>,
        source: FileBytes<'_>,
        dict: &mut Dictionary,
        mode: WordProjectionMode,
        cache: &mut Vec<TextId>,
        out: &mut Vec<TextId>,
    ) -> NonAsciiBareWord
    where
        F: FactAccess,
    {
        /// Maximum dense `Symbol` index cached in `cache` before falling back to direct lookup.
        const MAX_CACHED_SYMBOL: usize = 65_536;

        out.clear();
        let FileLend::Lent(walk) = lend else {
            return NonAsciiBareWord::Absent;
        };
        if walk.words.is_empty() {
            return NonAsciiBareWord::Absent;
        }
        cache.clear();
        let unmapped = TextId::from(u32::MAX);
        let slice = ByteSlice::from(<&[u8]>::from(source));
        let zero = TextId::from(0_u32);
        let mut has_non_ascii_bare = NonAsciiBareWord::Absent;
        out.reserve(walk.words.len());
        for &sym in walk.words {
            if sym == Symbol::NO_SYMBOL {
                out.push(zero);
                continue;
            }
            let sym_idx = usize::try_from(u32::from(sym)).unwrap_or(usize::MAX);
            if sym_idx < MAX_CACHED_SYMBOL
                && let Some(&cached) = cache.get(sym_idx)
                && cached != unmapped
            {
                out.push(cached);
                continue;
            }
            let id = match self.symbols.text_of(walk.symbols, slice, sym) {
                SymbolText::Text(name) => {
                    if is_normalizable_bare_word(name) == NonAsciiBareWord::Present {
                        has_non_ascii_bare = NonAsciiBareWord::Present;
                    }
                    let bytes = TextBytes::from(<&str>::from(name).as_bytes());
                    match mode {
                        WordProjectionMode::FindOnly => match self
                            .upfront
                            .catalog
                            .relations
                            .dictionaries
                            .find(&*dict, bytes)
                        {
                            TextLookup::Found(found) => found,
                            TextLookup::Missing => zero,
                        },
                        WordProjectionMode::Intern => self
                            .upfront
                            .catalog
                            .relations
                            .dictionaries
                            .intern(dict, bytes),
                    }
                }
                SymbolText::NoBytes | SymbolText::NotUtf8 => zero,
            };
            if sym_idx < MAX_CACHED_SYMBOL && id != unmapped {
                if sym_idx >= cache.len() {
                    cache.resize(sym_idx.saturating_add(1_usize), unmapped);
                }
                if let Some(slot) = cache.get_mut(sym_idx) {
                    *slot = id;
                }
            }
            out.push(id);
        }
        has_non_ascii_bare
    }

    /// Resets the per-group fact cache and refreshes per-file field and optional pre-fill word projections.
    fn prepare_group_projections<S, F>(
        &self,
        catalog_len: Count,
        group: &PreparedGroup,
        contents_words: Option<WordProjectionRequest<'_>>,
        worker_group: &mut GroupWorkerState<S>,
        lend: &FileLend<'_, '_, F>,
        proj_bufs: &mut GroupProjectionBuffers<'_>,
    ) -> GroupProjectionState
    where
        S: Tables,
        F: FactAccess,
    {
        self.cache_reset.reset(
            &mut worker_group.fact_cache,
            &mut worker_group.buffers,
            catalog_len,
        );
        let vocab = if group.fixed_field_words.as_slice().is_empty() {
            FieldVocabulary::PerFile
        } else {
            FieldVocabulary::Fixed
        };
        self.fields.refresh_file_fields(
            lend,
            vocab,
            &mut worker_group.dictionary,
            proj_bufs.file_field_words,
        );
        let word_state = if let Some(request) = contents_words {
            worker_group.screen_scratch.non_ascii_bare_word = self.project_position_words(
                lend,
                request.source_bytes,
                &mut worker_group.dictionary,
                request.mode,
                &mut worker_group.screen_scratch.symbol_word_cache,
                proj_bufs.position_words,
            );
            match request.mode {
                WordProjectionMode::FindOnly => WordProjectionState::FindOnly,
                WordProjectionMode::Intern => WordProjectionState::Interned,
            }
        } else {
            worker_group.screen_scratch.non_ascii_bare_word = NonAsciiBareWord::Absent;
            proj_bufs.position_words.clear();
            WordProjectionState::NotProjected
        };
        GroupProjectionState { vocab, word_state }
    }

    /// Runs the pre-fill contents pass for one group, bypassing contents exclusion on cut bindings.
    fn run_group_contents<S, P, O, F>(
        &self,
        file: &ScanFile<'_, P, O>,
        binding_nums: &[BindingNumber],
        view_inputs: &GroupViewInputs<'_, S>,
        tree: &FileColumns,
        worker_group: &mut GroupWorkerState<S>,
        verdicts: &mut [Verdict],
    ) where
        S: Tables,
        F: FactAccess,
    {
        let contents_start = self.instruments.enter(ScanPoint::ScanContents.into());
        if matches!(file.read, FileRead::Available { .. }) {
            let view = self.make_screen_view::<S, F>(
                view_inputs,
                tree,
                &worker_group.fact_cache,
                RunWordsView::Borrowed(&worker_group.dictionary),
                None,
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
        empty_tree: &FileColumns,
        binding_nums: &[BindingNumber],
        view_inputs: &GroupViewInputs<'_, S>,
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
            match lend {
                FileLend::Lent(num_file) => {
                    let bounds = ExtentBounds {
                        home: view_inputs.file_id,
                        elements: Count::from(usize::from(
                            ryo_tree::tree_read::types::FileSummary::from(num_file.tree).elements,
                        )),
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
                            language: view_inputs.language_name,
                            bounds,
                            reserved: &worker_group.reserved,
                            word_cache: &word_cache_cell,
                        },
                        buffers: &buffers_cell,
                    };
                    let view = self.make_screen_view::<S, F>(
                        view_inputs,
                        num_file.tree,
                        &worker_group.fact_cache,
                        RunWordsView::Lazy(&run_words_cell),
                        Some(lazy),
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
                    let view = self.make_screen_view::<S, F>(
                        view_inputs,
                        empty_tree,
                        &worker_group.fact_cache,
                        RunWordsView::Borrowed(&worker_group.dictionary),
                        None,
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
        P: ProjectTables<E::Instruments>,
        F: FactAccess,
    {
        let catalog = &core.shared.state().catalog;
        let Some(group) = core.shared.state().groups.get(&key) else {
            return;
        };
        let mut verdicts = vec![Verdict::Run; entries.len()];
        let Some(phase) = self.run_contents_phase(key, entries, ctx, lend, core, &mut verdicts)
        else {
            return;
        };
        let binding_nums = phase.binding_nums;
        let vocab = phase.projection.vocab;
        let word_state = phase.projection.word_state;

        // Reuse any relations already filled by an earlier load group on this (file, language).
        self.upfront
            .sync_group_fact_cache(key, core.shared, &core.reader_store, &mut core.groups);

        let hosted = core
            .group_host_tables
            .get(&key)
            .unwrap_or(&core.empty_hosts);
        let Some(worker_group) = core.groups.get_mut(&key) else {
            return;
        };
        let fill_start = self.instruments.enter(ScanPoint::ScanFill.into());
        let lent_file = match lend {
            FileLend::Lent(num_file) => Some(num_file),
            FileLend::NotLent => None,
        };
        let fill_ctx = build_fill_ctx(catalog, group, entries, &binding_nums, &verdicts, ctx);
        self.upfront
            .fill_group_upfront(&fill_ctx, lent_file, worker_group);
        self.instruments.leave(fill_start, &[]);

        if ctx.lend_state.parse == ParseRecovery::Whole
            && let Some(needed_mode) = surviving_word_demand(group, entries, &verdicts)
            && matches!(
                (word_state, needed_mode),
                (WordProjectionState::NotProjected, _)
                    | (WordProjectionState::FindOnly, WordProjectionMode::Intern)
            )
        {
            let _non_ascii = self.project_position_words(
                lend,
                ctx.source_bytes,
                &mut worker_group.dictionary,
                needed_mode,
                &mut worker_group.screen_scratch.symbol_word_cache,
                &mut core.position_words,
            );
        }
        let checks_view = build_group_view_inputs(
            key,
            ctx,
            group,
            catalog,
            vocab,
            hosted,
            &ViewStorage {
                file_field_words: core.file_field_words.as_slice(),
                position_words: core.position_words.as_slice(),
                reader_store: &core.reader_store,
            },
        );
        let counts = self.run_group_checks::<S, F>(
            &core.empty_tree,
            &binding_nums,
            &checks_view,
            lend,
            worker_group,
            &mut verdicts,
        );
        self.finish_group_screen(
            &build_fill_ctx(catalog, group, entries, &binding_nums, &verdicts, ctx),
            worker_group,
            entries,
            &verdicts,
            results,
        );
        core.last_distinct_pairs = Count::from(
            usize::from(core.last_distinct_pairs)
                .saturating_add(usize::from(counts.distinct_pairs)),
        );
        core.last_literal_positions = Count::from(
            usize::from(core.last_literal_positions)
                .saturating_add(usize::from(counts.literal_positions)),
        );
    }

    /// Prepares per-group projections and executes the pre-fill `contents` screening pass.
    fn run_contents_phase<S, L, H, P, O, F>(
        &self,
        key: GroupKey,
        entries: &[GroupRuleEntry],
        ctx: &GroupScreenContext<'_, P, O>,
        lend: &FileLend<'_, '_, F>,
        core: &mut ScanScratchCore<'_, S, L, H>,
        verdicts: &mut [Verdict],
    ) -> Option<ContentsPhaseState>
    where
        S: Tables,
        P: ProjectTables<E::Instruments>,
        F: FactAccess,
    {
        let binding_nums: Vec<BindingNumber> = entries.iter().map(|entry| entry.binding).collect();
        let catalog = &core.shared.state().catalog;
        let group = core.shared.state().groups.get(&key)?;
        let contents_mode = if can_find_only(group) == Presence::Present {
            WordProjectionMode::FindOnly
        } else {
            WordProjectionMode::Intern
        };
        let contents_words = (contents_needs_position_words(group, entries) == Presence::Present)
            .then_some(WordProjectionRequest {
                source_bytes: ctx.source_bytes,
                mode: contents_mode,
            });
        let projection = {
            let worker_group = core.groups.get_mut(&key)?;
            self.prepare_group_projections::<S, F>(
                Count::from(catalog.all.len()),
                group,
                contents_words,
                worker_group,
                lend,
                &mut GroupProjectionBuffers {
                    file_field_words: &mut core.file_field_words,
                    position_words: &mut core.position_words,
                },
            )
        };
        let hosted = core
            .group_host_tables
            .get(&key)
            .unwrap_or(&core.empty_hosts);
        let contents_view = build_group_view_inputs(
            key,
            ctx,
            group,
            catalog,
            projection.vocab,
            hosted,
            &ViewStorage {
                file_field_words: core.file_field_words.as_slice(),
                position_words: core.position_words.as_slice(),
                reader_store: &core.reader_store,
            },
        );
        if let Some(worker_group) = core.groups.get_mut(&key) {
            self.run_group_contents::<S, P, O, F>(
                ctx.file,
                &binding_nums,
                &contents_view,
                lend_tree(lend, &core.empty_tree),
                worker_group,
                verdicts,
            );
        }
        Some(ContentsPhaseState {
            binding_nums,
            projection,
        })
    }
}

/// Borrowed per-file slices and reader store needed to assemble [`GroupViewInputs`].
struct ViewStorage<'a, S> {
    /// Per-file field words buffer.
    file_field_words: &'a [ryo_table::table::types::CellWord],
    /// Per-file projected position words buffer.
    position_words: &'a [TextId],
    /// Lightweight store handle.
    reader_store: &'a S,
}

/// Builds a [`GroupViewInputs`] view over the current file's projected field and word buffers.
fn build_group_view_inputs<'a, S, P, O>(
    key: GroupKey,
    ctx: &'a GroupScreenContext<'a, P, O>,
    group: &'a PreparedGroup,
    catalog: &'a crate::scan::concepts::file_relations::types::CatalogSnapshot,
    vocab: FieldVocabulary,
    hosted: &'a BTreeMap<
        crate::scan::types::HostSource,
        Result<S::Table, crate::scan::errors::FileRefusal>,
    >,
    storage: &ViewStorage<'a, S>,
) -> GroupViewInputs<'a, S>
where
    S: Tables,
{
    let field_words = match vocab {
        FieldVocabulary::Fixed => group.fixed_field_words.as_slice(),
        FieldVocabulary::PerFile => storage.file_field_words,
    };
    let pos_words = (!storage.position_words.is_empty()).then_some(storage.position_words);
    GroupViewInputs {
        language_name: ctx.language_name,
        file_id: ctx.file.file,
        path: ctx.file.path,
        source: ctx.source_bytes,
        lend_state: ctx.lend_state,
        position_words: pos_words,
        group,
        catalog,
        field_words,
        vocab,
        reader_store: storage.reader_store,
        hosted,
        file_language: key.language,
    }
}

impl<S, L, H, P, E> ScreeningPass<S, L, H, P, E::Instruments> for ScreeningPassService<E>
where
    S: Tables,
    L: Locate,
    P: ProjectTables<E::Instruments>,
    E: ScreeningPassEnv,
{
    fn pass<O, F>(
        &self,
        file: &ScanFile<'_, P, O>,
        mut lend: FileLend<'_, '_, F>,
        scratch: &mut ScanScratch<'_, S, L, H, (), E::Instruments>,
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
        let Some(core) = scratch.core_mut() else {
            return ScreenedFile::new(results);
        };
        core.last_distinct_pairs = Count::from(0_usize);
        core.last_literal_positions = Count::from(0_usize);
        if results.is_empty() {
            return ScreenedFile::new(results);
        }

        let lend_state = lend_completeness(&lend);
        let source_bytes = match file.read {
            FileRead::Available { bytes, .. } => bytes,
            FileRead::Missing(_) | FileRead::Unreadable(_) => FileBytes::from(&[][..]),
        };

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

        let by_group = self.grouper.group(shared, file);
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
