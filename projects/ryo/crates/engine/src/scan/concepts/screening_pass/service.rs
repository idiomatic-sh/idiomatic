//! Concrete [`ScreeningPassService`] driving the two-pass contents -> fill -> checks workflow
//! and [`ScreenedFile`] operations.
use super::interface::{ScreenedFileServicePort, ScreeningPassServicePort};
use super::types::{
    FieldVocabulary, FileLend, GroupProjectionState, GroupScreenContext, GroupViewInputs, LentWalk,
    ScreenedFile, ScreenedRule, WordProjectionMode, WordProjectionRequest, WordProjectionState,
};
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::scan::concepts::file_inputs::types::{
    FileFactCache, FileInputs, LentProvider, RunWordsView,
};
use crate::scan::concepts::file_relations::types::{CatalogSnapshot, ExtentBounds};
use crate::scan::concepts::file_visit::types::{GroupKey, PreparedGroup, ScanScratch};

use crate::scan::concepts::word_projection::service as word_projection;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{FileBytes, FileLanguage, FileRead, HostSource, ScanFile, ScanPoint};
use crate::screen::interface::ScreenServicePort as Screen;
use crate::screen::types::{NonAsciiBareWord, ParseRecovery, Verdict};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;

use instrumentation::Instruments;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::types::ByteSlice;

use ryo_plan::lower::types::BindingNumber;
use ryo_plan::partition::types::RuleCut;
use ryo_relations::description::types::LanguageName;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::table::types::{CellWord, Count};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;
use ryo_tree::tree_read::types::{FileColumns, FileSummary, Presence};
use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::scan::concepts::upfront_fill::interface::UpfrontFillServicePort;
use crate::scan::concepts::word_projection::interface::{
    FieldWordsServicePort, FileEntryGrouperServicePort,
};

use crate::scan::concepts::file_inputs::interface::{
    CacheResetServicePort as _, FileInputsServicePort,
};
use crate::scan::concepts::file_relations::interface::FileRelationsServicePort as _;
use crate::scan::concepts::upfront_fill::interface::{
    GroupFillServicePort as _, GroupSyncServicePort as _,
};
use crate::scan::concepts::upfront_fill::types::FillStage;
use crate::screen::interface::ScreenSessionServicePort as _;
use crate::screen::types::ScreenResults;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::TraversalFieldWords as FieldWords;
use ryo_programs::bind::types::BoundCutView;
use ryo_symbols::lookup::interface::LookupServicePort as _;
mod context;
/// Selected policies for file screening.
pub(super) struct ScreeningPassService<Sc, Sym, Fields, U, G, Kit> {
    screen: Sc,
    symbols: Sym,
    fields: Fields,
    upfront: U,
    grouper: G,
    instruments: Kit,
}
impl<Sc, Sym, Fields, U, G, Kit> ScreeningPassService<Sc, Sym, Fields, U, G, Kit>
where
    Sc: Screen,
    Sym: SymbolTable + Send + Sync,
    Fields: FieldWordsServicePort + Send + Sync,
    U: UpfrontFillServicePort<Instruments = Kit> + Send + Sync,
    G: FileEntryGrouperServicePort + Send + Sync,
    Kit: Instruments,
{
    pub(super) fn new(
        screen: Sc,
        symbols: Sym,
        fields: Fields,
        upfront: U,
        grouper: G,
        instruments: Kit,
    ) -> Self {
        Self {
            screen,
            symbols,
            fields,
            upfront,
            grouper,
            instruments,
        }
    }
}
impl<Sc, Sym, Fields, U, G, Kit> ScreeningPassServicePort<Kit>
    for ScreeningPassService<Sc, Sym, Fields, U, G, Kit>
where
    Sc: Screen,
    Sym: SymbolTable + Send + Sync,
    Fields: FieldWordsServicePort + Send + Sync,
    U: UpfrontFillServicePort<Instruments = Kit> + Send + Sync,
    G: FileEntryGrouperServicePort + Send + Sync,
    Kit: Instruments,
{
    type Screen = Sc;
    fn screen(&self) -> &Self::Screen {
        &self.screen
    }
    type File<'a, 's, 'f, 'l, 't, S, L, H, P, F, R>
        = ScreeningWriter<'a, 's, 'f, 'l, 't, Self, S, L, H, P, F, R, Kit>
    where
        Self: 'a,
        's: 'a,
        'f: 'a,
        't: 'l,
        'l: 'a,
        S: Tables + 'a,
        L: Locate + 'a,
        H: 's,
        P: ProjectTablesServicePort<Kit> + 'a,
        F: FactAccess + 'l,
        R: RunServicePort<S> + 'a;
    fn project_position_words(
        &self,
        tokens: &[Symbol],
        symbols: &Symbols,
        source: FileBytes<'_>,
        dict: &mut Dictionary,
        mode: WordProjectionMode,
        cache: &mut Vec<TextId>,
        out: &mut Vec<TextId>,
    ) -> NonAsciiBareWord {
        /// Maximum dense `Symbol` index cached in `cache` before falling back to direct lookup.
        const MAX_CACHED_SYMBOL: usize = 65_536;

        out.clear();

        if tokens.is_empty() {
            return NonAsciiBareWord::Absent;
        }
        cache.clear();
        let unmapped = TextId::from(u32::MAX);
        let slice = ByteSlice::from(<&[u8]>::from(source));
        let zero = TextId::from(0_u32);
        let mut has_non_ascii_bare = NonAsciiBareWord::Absent;
        out.reserve(tokens.len());
        for &sym in tokens {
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
            let id = match self.symbols.text_of(symbols, slice, sym) {
                SymbolText::Text(name) => {
                    if word_projection::is_normalizable_bare_word(name) == NonAsciiBareWord::Present
                    {
                        has_non_ascii_bare = NonAsciiBareWord::Present;
                    }
                    let bytes = TextBytes::from(<&str>::from(name).as_bytes());
                    match mode {
                        WordProjectionMode::FindOnly => match self
                            .upfront
                            .words()
                            .relations()
                            .dictionaries()
                            .find(&*dict, bytes)
                        {
                            TextLookup::Found(found) => found,
                            TextLookup::Missing => zero,
                        },
                        WordProjectionMode::Intern => self
                            .upfront
                            .words()
                            .relations()
                            .dictionaries()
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
}

/// Bound file, scratch and language loan.
pub(super) struct ScreeningWriter<'a, 's, 'f, 'l, 't, Policy, S, L, H, P, F, R, Kit>
where
    S: Tables,
    R: RunServicePort<S>,
{
    policy: &'a Policy,
    file: &'a ScanFile<'f>,
    projects: &'a [P],
    lend: FileLend<'l, 't, F>,
    scratch: &'a mut ScanScratch<'s, S, L, H, (), Kit, R>,
}
impl<'a, 's, 'f, 'l, 't, Policy, S, L, H, P, F, R, Kit>
    ScreeningWriter<'a, 's, 'f, 'l, 't, Policy, S, L, H, P, F, R, Kit>
where
    S: Tables,
    R: RunServicePort<S>,
{
    pub(super) fn with(
        policy: &'a Policy,
        file: &'a ScanFile<'f>,
        projects: &'a [P],
        lend: FileLend<'l, 't, F>,
        scratch: &'a mut ScanScratch<'s, S, L, H, (), Kit, R>,
    ) -> Self {
        Self {
            policy,
            file,
            projects,
            lend,
            scratch,
        }
    }
}
impl<'a, 's, 'f, 'l, 't, Policy, S, L, H, P, F, R, Kit>
    From<(
        &'a Policy,
        &'a ScanFile<'f>,
        &'a [P],
        FileLend<'l, 't, F>,
        &'a mut ScanScratch<'s, S, L, H, (), Kit, R>,
    )> for ScreeningWriter<'a, 's, 'f, 'l, 't, Policy, S, L, H, P, F, R, Kit>
where
    S: Tables,
    R: RunServicePort<S>,
{
    fn from(
        (policy, file, projects, lend, scratch): (
            &'a Policy,
            &'a ScanFile<'f>,
            &'a [P],
            FileLend<'l, 't, F>,
            &'a mut ScanScratch<'s, S, L, H, (), Kit, R>,
        ),
    ) -> Self {
        Self::with(policy, file, projects, lend, scratch)
    }
}
impl<'l, 't: 'l, Sc, Sym, Fields, U, G, Kit, S, L, H, P, F, R> ScreenedFileServicePort
    for ScreeningWriter<
        '_,
        '_,
        '_,
        'l,
        't,
        ScreeningPassService<Sc, Sym, Fields, U, G, Kit>,
        S,
        L,
        H,
        P,
        F,
        R,
        Kit,
    >
where
    Sc: Screen,
    Sym: SymbolTable + Send + Sync,
    Fields: FieldWordsServicePort + Send + Sync,
    U: UpfrontFillServicePort<Instruments = Kit> + Send + Sync,
    G: FileEntryGrouperServicePort + Send + Sync,
    Kit: Instruments,
    S: Tables,
    L: Locate,
    P: ProjectTablesServicePort<Kit>,
    F: FactAccess,
    R: RunServicePort<S>,
{
    fn pass(self) -> ScreenedFile {
        let Self {
            policy,
            file,
            projects,
            mut lend,
            scratch,
        } = self;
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
            return ScreenedFile::from(results);
        };
        core.last_distinct_pairs = Count::from(0_usize);
        core.last_literal_positions = Count::from(0_usize);
        if results.is_empty() {
            return ScreenedFile::from(results);
        }

        let lend_state = word_projection::lend_completeness(&lend);
        let source_bytes = match file.read {
            FileRead::Available { bytes, .. } => bytes,
            FileRead::Missing(_) | FileRead::Unreadable(_) => FileBytes::from(&[][..]),
        };

        let shared = core.shared;
        let language_name = match file.language {
            FileLanguage::Claimed(lang_num) => {
                let idx = usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX);
                match shared.state().languages.get(idx) {
                    Some(lang) => lang.vocabulary.name.clone(),
                    None => LanguageName::from(String::new()),
                }
            }
            FileLanguage::Unclaimed => LanguageName::from(String::new()),
        };

        let by_group = policy.grouper.group(shared, file);
        let ctx = GroupScreenContext {
            file,
            source_bytes,
            lend_state,
            language_name: &language_name,
        };

        for (key, entries) in by_group {
            let entries = entries.as_slice();
            let ctx = &ctx;
            let lend = &mut lend;
            let catalog = &core.shared.state().catalog;
            let Some(group) = core.shared.state().groups.get(&key) else {
                continue;
            };
            let mut verdicts = vec![Verdict::Run; entries.len()];
            let binding_nums: Vec<BindingNumber> =
                entries.iter().map(|entry| entry.binding).collect();
            let contents_mode = if word_projection::can_find_only(group) == Presence::Present {
                WordProjectionMode::FindOnly
            } else {
                WordProjectionMode::Intern
            };
            let contents_words = (word_projection::contents_needs_position_words(group, entries)
                == Presence::Present)
                .then_some(WordProjectionRequest {
                    source_bytes: ctx.source_bytes,
                    mode: contents_mode,
                });

            let projection = {
                let Some(worker_group) = core.groups.get_mut(&key) else {
                    continue;
                };
                <U::Words as FileInputsServicePort>::Reset::from((
                    policy.upfront.words(),
                    &mut worker_group.buffers.writes(),
                ))
                .reset(&mut worker_group.fact_cache, Count::from(catalog.all.len()));
                let vocab = if group.fixed_field_words.as_ref().is_empty() {
                    FieldVocabulary::PerFile
                } else {
                    FieldVocabulary::Fixed
                };
                policy.fields.refresh_file_fields(
                    lend,
                    vocab,
                    &mut worker_group.dictionary,
                    &mut core.file_field_words,
                );
                let word_state = if let Some(request) = contents_words {
                    worker_group.screen_scratch.non_ascii_bare_word = match lend {
                        FileLend::Lent(walk) => policy.project_position_words(
                            walk.words,
                            walk.symbols,
                            request.source_bytes,
                            &mut worker_group.dictionary,
                            request.mode,
                            &mut worker_group.screen_scratch.symbol_word_cache,
                            &mut core.position_words,
                        ),
                        FileLend::NotLent => {
                            core.position_words.clear();
                            NonAsciiBareWord::Absent
                        }
                    };
                    match request.mode {
                        WordProjectionMode::FindOnly => WordProjectionState::FindOnly,
                        WordProjectionMode::Intern => WordProjectionState::Interned,
                    }
                } else {
                    worker_group.screen_scratch.non_ascii_bare_word = NonAsciiBareWord::Absent;
                    core.position_words.clear();
                    WordProjectionState::NotProjected
                };
                GroupProjectionState { vocab, word_state }
            };
            let hosted = core
                .group_host_tables
                .get(&key)
                .unwrap_or(&core.empty_hosts);
            let contents_view = GroupViewInputs::from((
                key,
                ctx,
                group,
                catalog,
                projection.vocab,
                hosted,
                ViewStorage {
                    file_field_words: core.file_field_words.as_ref(),
                    position_words: core.position_words.as_slice(),
                    reader_store: &core.reader_store,
                },
            ));
            if let Some(worker_group) = core.groups.get_mut(&key) {
                let view_inputs = &contents_view;
                let tree = match lend {
                    FileLend::Lent(f) => f.tree,
                    FileLend::NotLent => &core.empty_tree,
                };
                let contents_start = policy.instruments.enter(ScanPoint::ScanContents.into());
                if matches!(file.read, FileRead::Available { .. }) {
                    let buffers_cell = RefCell::new(worker_group.buffers.writes());
                    let view =
                        <U::Words as FileInputsServicePort>::Screen::<'_, '_, S, F, _>::from((
                            policy.upfront.words(),
                            FileInputs::from((
                                view_inputs,
                                tree,
                                &worker_group.fact_cache,
                                RunWordsView::Borrowed(&worker_group.dictionary),
                                None,
                                &buffers_cell,
                            )),
                        ));
                    Sc::Session::from((&policy.screen, &view, &mut worker_group.screen_scratch))
                        .contents(&view_inputs.group.screens, &binding_nums, &mut verdicts);
                    drop(view);
                    for (verdict, &binding_num) in verdicts.iter_mut().zip(binding_nums.iter()) {
                        if matches!(
                            BoundCutView::from((&view_inputs.group.bound, binding_num)).0,
                            Ok(RuleCut::Split(_))
                        ) {
                            *verdict = Verdict::Run;
                        }
                    }
                }
                policy.instruments.leave(contents_start, &[]);
            }
            let vocab = projection.vocab;
            let word_state = projection.word_state;
            U::Sync::from((
                &policy.upfront,
                core.shared,
                &core.reader_store,
                &mut core.groups,
            ))
            .sync_group_fact_cache(key);
            let Some(worker_group) = core.groups.get_mut(&key) else {
                continue;
            };
            let fill_start = policy.instruments.enter(ScanPoint::ScanFill.into());
            let fill_ctx = context::fill(catalog, group, entries, &binding_nums, &verdicts, ctx);
            U::Fill::from((
                &policy.upfront,
                &fill_ctx,
                projects,
                &mut *worker_group,
                &mut *lend,
            ))
            .fill(FillStage::Upfront);
            policy.instruments.leave(fill_start, &[]);

            if ctx.lend_state.parse == ParseRecovery::Whole
                && let Some(needed_mode) =
                    word_projection::surviving_word_demand(group, entries, &verdicts)
                && matches!(
                    (word_state, needed_mode),
                    (WordProjectionState::NotProjected, _)
                        | (WordProjectionState::FindOnly, WordProjectionMode::Intern)
                )
            {
                let _non_ascii = match lend {
                    FileLend::Lent(walk) => policy.project_position_words(
                        walk.words,
                        walk.symbols,
                        ctx.source_bytes,
                        &mut worker_group.dictionary,
                        needed_mode,
                        &mut worker_group.screen_scratch.symbol_word_cache,
                        &mut core.position_words,
                    ),
                    FileLend::NotLent => {
                        core.position_words.clear();
                        NonAsciiBareWord::Absent
                    }
                };
            }
            let checks_view = GroupViewInputs::from((
                key,
                ctx,
                group,
                catalog,
                vocab,
                hosted,
                ViewStorage {
                    file_field_words: core.file_field_words.as_ref(),
                    position_words: core.position_words.as_slice(),
                    reader_store: &core.reader_store,
                },
            ));

            let view_inputs = &checks_view;
            let empty_tree = &core.empty_tree;
            let checks_start = policy.instruments.enter(ScanPoint::ScanChecks.into());
            let mut counts = ScreenResults {
                distinct_pairs: Count::from(0_usize),
                literal_positions: Count::from(0_usize),
            };
            if view_inputs.lend_state.parse == ParseRecovery::Whole {
                match lend {
                    FileLend::Lent(num_file) => {
                        let bounds = ExtentBounds {
                            home: view_inputs.file_id,
                            elements: Count::from(usize::from(
                                FileSummary::from(num_file.tree).elements,
                            )),
                            bytes: Count::from(<&[u8]>::from(view_inputs.source).len()),
                        };
                        let facts_cell = RefCell::new(&mut *num_file.facts);
                        let file_words_cell = RefCell::new(&mut *num_file.fact_words);
                        let word_cache_cell =
                            RefCell::new(std::mem::take(&mut worker_group.file_word_cache));
                        let buffers_cell = RefCell::new(worker_group.buffers.writes());
                        let run_words_cell = RefCell::new(&mut worker_group.dictionary);
                        let provider = LentProvider {
                            facts: &facts_cell,
                            file_words: &file_words_cell,
                            language: view_inputs.language_name,
                            bounds,
                            reserved: &worker_group.reserved,
                            word_cache: &word_cache_cell,
                        };
                        let view =
                            <U::Words as FileInputsServicePort>::Screen::<'_, '_, S, F, _>::from((
                                policy.upfront.words(),
                                FileInputs::from((
                                    view_inputs,
                                    num_file.tree,
                                    &worker_group.fact_cache,
                                    RunWordsView::Lazy(&run_words_cell),
                                    Some(provider),
                                    &buffers_cell,
                                )),
                            ));
                        Sc::Session::from((
                            &policy.screen,
                            &view,
                            &mut worker_group.screen_scratch,
                        ))
                        .checks(
                            &view_inputs.group.screens,
                            &binding_nums,
                            &mut verdicts,
                        );
                        drop(view);
                        worker_group.file_word_cache = word_cache_cell.into_inner();
                    }
                    FileLend::NotLent => {
                        let buffers_cell = RefCell::new(worker_group.buffers.writes());
                        let view =
                            <U::Words as FileInputsServicePort>::Screen::<'_, '_, S, F, _>::from((
                                policy.upfront.words(),
                                FileInputs::from((
                                    view_inputs,
                                    empty_tree,
                                    &worker_group.fact_cache,
                                    RunWordsView::Borrowed(&worker_group.dictionary),
                                    None,
                                    &buffers_cell,
                                )),
                            ));
                        Sc::Session::from((
                            &policy.screen,
                            &view,
                            &mut worker_group.screen_scratch,
                        ))
                        .checks(
                            &view_inputs.group.screens,
                            &binding_nums,
                            &mut verdicts,
                        );
                        drop(view);
                    }
                }
                counts = ScreenResults::from(&worker_group.screen_scratch);
            }
            policy.instruments.leave(checks_start, &[]);

            let post = context::fill(catalog, group, entries, &binding_nums, &verdicts, ctx);
            U::Fill::from((
                &policy.upfront,
                &post,
                projects,
                &mut *worker_group,
                &mut *lend,
            ))
            .fill(FillStage::Tail);
            for (entry, &verdict) in entries.iter().zip(verdicts.iter()) {
                if let Some(slot) = results.get_mut(usize::from(entry.rule_index)) {
                    slot.verdict = verdict;
                }
            }
            core.last_distinct_pairs = Count::from(
                usize::from(core.last_distinct_pairs)
                    .saturating_add(usize::from(counts.distinct_pairs)),
            );
            core.last_literal_positions = Count::from(
                usize::from(core.last_literal_positions)
                    .saturating_add(usize::from(counts.literal_positions)),
            );
        }
        ScreenedFile::from(results)
    }
}
/// Borrowed per-file slices and reader store needed to assemble [`GroupViewInputs`].
struct ViewStorage<'a, S> {
    /// Per-file field words buffer.
    file_field_words: &'a [CellWord],
    /// Per-file projected position words buffer.
    position_words: &'a [TextId],
    /// Lightweight store handle.
    reader_store: &'a S,
}

/// Builds a [`GroupViewInputs`] view over the current file's projected field and word buffers.
impl<'a, S: Tables>
    From<(
        GroupKey,
        &'a GroupScreenContext<'a>,
        &'a PreparedGroup,
        &'a CatalogSnapshot,
        FieldVocabulary,
        &'a BTreeMap<HostSource, Result<S::Table, FileRefusal>>,
        ViewStorage<'a, S>,
    )> for GroupViewInputs<'a, S>
{
    fn from(
        (key, ctx, group, catalog, vocab, hosted, storage): (
            GroupKey,
            &'a GroupScreenContext<'a>,
            &'a PreparedGroup,
            &'a CatalogSnapshot,
            FieldVocabulary,
            &'a BTreeMap<HostSource, Result<S::Table, FileRefusal>>,
            ViewStorage<'a, S>,
        ),
    ) -> Self {
        let field_words = match vocab {
            FieldVocabulary::Fixed => group.fixed_field_words.as_ref(),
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
}
/// Assemble the data for a single pass over the selected worker's file.
impl<'a, 'f, S: Tables, F, W>
    From<(
        &'a GroupViewInputs<'a, S>,
        &'a FileColumns,
        &'a FileFactCache<S>,
        RunWordsView<'a>,
        Option<LentProvider<'a, 'f, F>>,
        &'a RefCell<W>,
    )> for FileInputs<'a, 'f, S, F, W>
{
    fn from(
        (inputs, tree, cache, run_words, provider, buffers): (
            &'a GroupViewInputs<'a, S>,
            &'a FileColumns,
            &'a FileFactCache<S>,
            RunWordsView<'a>,
            Option<LentProvider<'a, 'f, F>>,
            &'a RefCell<W>,
        ),
    ) -> Self {
        FileInputs {
            file: inputs.file_id,
            path: inputs.path,
            source: inputs.source,
            tree,
            parse: inputs.lend_state.parse,
            completeness: inputs.lend_state.completeness,
            position_words: inputs.position_words,
            kind_words: inputs.group.kind_words.as_ref(),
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
            lazy_buffers: Some(buffers),
            refusal_out: None,
            walk: &inputs.group.walk,
            file_language: inputs.file_language,
            demanded_catalog: RefCell::new(Vec::new()),
        }
    }
}
impl<F> Debug for LentWalk<'_, '_, F> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(LentWalk))
            .field(stringify!(fields), &self.fields)
            .field(stringify!(completeness), &self.completeness)
            .finish_non_exhaustive()
    }
}
impl<F> Debug for FileLend<'_, '_, F> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Lent(walk) => f.debug_tuple(stringify!(Lent)).field(walk).finish(),
            Self::NotLent => f.write_str(stringify!(NotLent)),
        }
    }
}
impl<'l, 'a, F> From<(&'l mut NumberedFile<'a>, &'l mut F, &'l mut Symbols)>
    for LentWalk<'l, 'a, F>
{
    fn from(
        (file, facts, symbols): (&'l mut NumberedFile<'a>, &'l mut F, &'l mut Symbols),
    ) -> Self {
        Self {
            tree: file.tree,
            words: file.words,
            fact_words: file.fact_words,
            named_words: file.named_words,
            fields: file.fields,
            completeness: file.completeness,
            notes: file.notes,
            facts,
            symbols,
        }
    }
}
