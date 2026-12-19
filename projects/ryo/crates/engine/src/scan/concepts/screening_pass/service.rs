//! Unified [`ScreeningPassService`] driving the two-pass contents -> fill -> checks workflow.
use super::interface::{ScreenedFileServicePort, ScreeningPassServicePort};
#[cfg(test)]
use super::types::LendState;
use super::types::{
    CheckFileLoan, FieldVocabulary, FileLend, GroupProjectionState, GroupScreenContext,
    GroupScreenRequest, GroupViewInputs, LentWalk, ScreenedFile, ScreenedFileInputs, ScreenedRule,
    WordProjectionMode, WordProjectionRequest, WordProjectionState,
};
use crate::file_visit::types::{GroupKey, ScanScratch};
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::scan::concepts::file_inputs::interface::{
    CacheResetServicePort as _, FileInputsServicePort,
};
use crate::scan::concepts::file_inputs::types::{
    FileInputs, LentProvider, ProviderLoan, RefusalSlot, RunWordsView,
};
use crate::scan::concepts::file_relations::interface::FileRelationsServicePort as _;
use crate::scan::concepts::upfront_fill::interface::{
    GroupFillServicePort, GroupSyncServicePort, UpfrontFillServicePort,
};
use crate::scan::concepts::upfront_fill::types::{FillStage, GroupRuleEntry};
use crate::scan::concepts::word_projection::interface::WordProjectionServicePort;
use crate::scan::types::{FileRead, ScanFile, ScanPoint};
use crate::screen::interface::{ScreenServicePort as Screen, ScreenSessionServicePort as _};
use crate::screen::types::{NonAsciiBareWord, ParseRecovery, ScreenResults, Verdict};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::Instruments;
use ryo_language::NameText;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;
use ryo_language::author::concepts::symbol_table::types::{SymbolText, Symbols};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
#[cfg(test)]
use ryo_language::connection::types::FileCompleteness;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::TraversalFieldWords as FieldWords;
use ryo_relations::description::types::LanguageName;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;
use ryo_tree::tree_read::types::{FileColumns, Presence};
use std::collections::BTreeMap;

mod context;

#[cfg(test)]
pub(super) fn lend_completeness(completeness: Option<FileCompleteness>) -> LendState {
    context::lend_completeness(completeness)
}
#[cfg(test)]
pub(super) fn is_normalizable_bare_word(spelling: NameText<'_>) -> NonAsciiBareWord {
    context::is_normalizable_bare_word(spelling)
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
impl<'a, S: Tables> From<(&'a GroupViewInputs<'a, S::Table>, &'a FileColumns)>
    for ScreenedFileInputs<'a, S>
{
    fn from((inputs, tree): (&'a GroupViewInputs<'a, S::Table>, &'a FileColumns)) -> Self {
        Self(FileInputs {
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
            hosted: inputs.hosted,
            binding_hosted: &[],
            named_tables: &[],
            named_errors: &[],
            project_tables: &[],
            refusal_out: RefusalSlot::Ignored,
            walk: &inputs.group.walk,
            file_language: inputs.file_language,
        })
    }
}

/// Constructed service driving two-pass file screening over injected screening and fill policies.
pub(super) struct ScreeningPassService<Sc, Sym, Proj, U, Kit> {
    /// Contents and witness screening policy.
    screen: Sc,
    /// Resolves token spellings in the active file.
    symbols: Sym,
    /// Partitions enabled entries by group and projects per-file field names.
    projection: Proj,
    /// Indexes and fills relations needed before checks.
    upfront: U,
    /// Recorder for this worker and its borrowed operations.
    instruments: Kit,
}

impl<Sc, Sym, Proj, U, Kit> ScreeningPassService<Sc, Sym, Proj, U, Kit>
where
    Kit: Instruments,
{
    /// Keep the selected collaborators for this worker's lifetime.
    pub(super) fn new(
        screen: Sc,
        symbols: Sym,
        projection: Proj,
        upfront: U,
        instruments: Kit,
    ) -> Self {
        Self {
            screen,
            symbols,
            projection,
            upfront,
            instruments,
        }
    }
}

/// Step transition returning the updated writer alongside its intermediate result.
struct PassStep<Writer, Out> {
    /// Updated writer state carried to the next step.
    next: Writer,
    /// Step output produced alongside `next`.
    value: Out,
}

/// Initialized pass outputs, active language name, and group rule entries.
struct PreparedPassGroups {
    /// Per-rule verdict slots initialized to `Verdict::Run`.
    results: Vec<ScreenedRule>,
    /// Active producing language name for the visited file.
    language_name: LanguageName,
    /// Enabled rules partitioned by `(load, language)` group.
    by_group: BTreeMap<GroupKey, Vec<GroupRuleEntry>>,
}

/// Scoped per-file screening writer binding a [`ScreeningPassService`] owner and file loan.
pub(super) struct ScreenedFileWriter<'a, 's, 'f, 'l, 't, Owner, S, L, Prof, F, R, Kit>
where
    S: Tables,
    R: RunServicePort<S>,
{
    /// Owning screening-pass policy service.
    owner: &'a Owner,
    /// File whose enabled rules are being screened.
    file: &'a ScanFile<'f>,
    /// Suppliers in project layout order.
    projects: &'a [Prof],
    /// Optional file model borrowed for screening.
    lend: FileLend<'l, 't, F>,
    /// Contents and checks scratch owned by the active worker.
    scratch: &'a mut ScanScratch<'s, S, L, (), Kit, R>,
}

impl<Sc, Sym, Proj, U, Kit> ScreeningPassServicePort<Kit>
    for ScreeningPassService<Sc, Sym, Proj, U, Kit>
where
    Sc: Screen,
    Sym: SymbolTable + Send + Sync,
    Proj: WordProjectionServicePort + Send + Sync,
    U: UpfrontFillServicePort<Instruments = Kit> + Send + Sync,
    Kit: Instruments,
{
    type Screen = Sc;
    type Projection = Proj;
    type Upfront = U;

    fn screen(&self) -> &Self::Screen {
        &self.screen
    }

    fn projection(&self) -> &Self::Projection {
        &self.projection
    }

    fn upfront(&self) -> &Self::Upfront {
        &self.upfront
    }

    fn instruments(&self) -> &Kit {
        &self.instruments
    }

    type File<'a, 's, 'f, 'l, 't, S, L, P, F, R>
        = ScreenedFileWriter<'a, 's, 'f, 'l, 't, Self, S, L, P, F, R, Kit>
    where
        Self: 'a,
        's: 'a,
        'f: 'a,
        't: 'l,
        'l: 'a,
        S: Tables + 'a,
        L: Locate + 'a,
        P: ProjectTablesServicePort<Kit> + 'a,
        F: FactAccess + 'l,
        R: RunServicePort<S> + 'a;

    fn project_position_words(
        &self,
        tokens: &[Symbol],
        symbols: &Symbols,
        request: WordProjectionRequest<'_>,
        dict: &mut Dictionary,
        cache: &mut Vec<TextId>,
        out: &mut Vec<TextId>,
    ) -> NonAsciiBareWord {
        /// Maximum dense `Symbol` index cached in `cache` before falling back to direct lookup.
        const MAX_CACHED_SYMBOL: usize = 65_536;

        let WordProjectionRequest {
            source_bytes: source,
            mode,
        } = request;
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
        let dictionaries = self.upfront.words().relations().dictionaries();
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
                    if context::is_normalizable_bare_word(name) == NonAsciiBareWord::Present {
                        has_non_ascii_bare = NonAsciiBareWord::Present;
                    }
                    let bytes = TextBytes::from(<&str>::from(name).as_bytes());
                    match mode {
                        WordProjectionMode::FindOnly => match dictionaries.find(&*dict, bytes) {
                            TextLookup::Found(found) => found,
                            TextLookup::Missing => zero,
                        },
                        WordProjectionMode::Intern => dictionaries.intern(dict, bytes),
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

impl<'a, 's, 'f, 'l, 't, Owner, S, L, Prof, F, R, Kit>
    ScreenedFileWriter<'a, 's, 'f, 'l, 't, Owner, S, L, Prof, F, R, Kit>
where
    S: Tables,
    R: RunServicePort<S>,
{
    /// Binds owning screening-pass policy, file inputs, project tables, file loan, and worker scratch.
    pub(super) const fn with(
        owner: &'a Owner,
        file: &'a ScanFile<'f>,
        projects: &'a [Prof],
        lend: FileLend<'l, 't, F>,
        scratch: &'a mut ScanScratch<'s, S, L, (), Kit, R>,
    ) -> Self {
        Self {
            owner,
            file,
            projects,
            lend,
            scratch,
        }
    }
}

impl<'a, 's, 'f, 'l, 't, Owner, S, L, Prof, F, R, Kit>
    From<(
        &'a Owner,
        &'a ScanFile<'f>,
        &'a [Prof],
        FileLend<'l, 't, F>,
        &'a mut ScanScratch<'s, S, L, (), Kit, R>,
    )> for ScreenedFileWriter<'a, 's, 'f, 'l, 't, Owner, S, L, Prof, F, R, Kit>
where
    S: Tables,
    R: RunServicePort<S>,
{
    fn from(
        (owner, file, projects, lend, scratch): (
            &'a Owner,
            &'a ScanFile<'f>,
            &'a [Prof],
            FileLend<'l, 't, F>,
            &'a mut ScanScratch<'s, S, L, (), Kit, R>,
        ),
    ) -> Self {
        Self::with(owner, file, projects, lend, scratch)
    }
}

impl<'l, 't: 'l, Owner, Kit, S, L, Prof, F, R>
    ScreenedFileWriter<'_, '_, '_, 'l, 't, Owner, S, L, Prof, F, R, Kit>
where
    Owner: ScreeningPassServicePort<Kit>,
    Kit: Instruments,
    S: Tables,
    L: Locate,
    Prof: ProjectTablesServicePort<Kit>,
    F: FactAccess,
    R: RunServicePort<S>,
{
    /// Initializes result slots and resets scratch counters, returning group partitions when needed.
    fn init_group_screen_pass(self) -> PassStep<Self, Option<PreparedPassGroups>> {
        let this = self;
        let owner = this.owner;
        let results = context::init_rule_verdicts(this.file);
        let Some(core) = this.scratch.core.as_mut() else {
            return PassStep {
                next: this,
                value: None,
            };
        };
        core.last_distinct_pairs = Count::from(0_usize);
        core.last_literal_positions = Count::from(0_usize);
        if results.is_empty() {
            return PassStep {
                next: this,
                value: None,
            };
        }
        let language_name = context::resolve_group_language_name(core.shared, this.file.language);
        let by_group =
            owner
                .projection()
                .group(core.shared.bindings, &core.shared.groups, this.file);
        PassStep {
            next: this,
            value: Some(PreparedPassGroups {
                results,
                language_name,
                by_group,
            }),
        }
    }

    /// Resets slots and builds field and word projections for one `(key, entries)` group.
    fn prepare_group_contents(
        self,
        key: GroupKey,
        ctx: &GroupScreenContext<'_>,
        entries: &[GroupRuleEntry],
    ) -> PassStep<Self, Option<GroupProjectionState>> {
        let this = self;
        let owner = this.owner;
        let Some(core) = this.scratch.core.as_mut() else {
            return PassStep {
                next: this,
                value: None,
            };
        };
        let catalog = &core.shared.catalog;
        let Some(group) = core.shared.groups.get(&key) else {
            return PassStep {
                next: this,
                value: None,
            };
        };
        let contents_words = (context::contents_needs_position_words(group, entries)
            == Presence::Present)
            .then_some(WordProjectionRequest {
                source_bytes: ctx.source_bytes,
                mode: context::contents_word_mode(group),
            });
        let Some(worker_group) = core.groups.get_mut(&key) else {
            return PassStep {
                next: this,
                value: None,
            };
        };
        <<Owner::Upfront as UpfrontFillServicePort>::Words as FileInputsServicePort>::Reset::from(
            (owner.upfront().words(), &mut worker_group.buffers.writes()),
        )
        .reset(&mut worker_group.fact_cache, Count::from(catalog.all.len()));
        let vocab = if group.fixed_field_words.as_ref().is_empty() {
            FieldVocabulary::PerFile
        } else {
            FieldVocabulary::Fixed
        };
        let dynamic_fields: &[NameText<'_>] = match &this.lend {
            FileLend::Lent(walk) => walk.fields.0.as_slice(),
            FileLend::NotLent => &[],
        };
        owner.projection().refresh_file_fields(
            dynamic_fields,
            vocab,
            &mut worker_group.dictionary,
            &mut core.file_field_words,
        );
        let word_state = match contents_words {
            None => {
                worker_group.screen_scratch.non_ascii_bare_word = NonAsciiBareWord::Absent;
                core.position_words.clear();
                WordProjectionState::NotProjected
            }
            Some(req) => {
                worker_group.screen_scratch.non_ascii_bare_word = match &this.lend {
                    FileLend::Lent(walk) => owner.project_position_words(
                        walk.words,
                        walk.symbols,
                        req,
                        &mut worker_group.dictionary,
                        &mut worker_group.screen_scratch.symbol_word_cache,
                        &mut core.position_words,
                    ),
                    FileLend::NotLent => {
                        core.position_words.clear();
                        NonAsciiBareWord::Absent
                    }
                };
                match req.mode {
                    WordProjectionMode::FindOnly => WordProjectionState::FindOnly,
                    WordProjectionMode::Intern => WordProjectionState::Interned,
                }
            }
        };
        PassStep {
            next: this,
            value: Some(GroupProjectionState { vocab, word_state }),
        }
    }

    /// Screens available contents and executes sync + upfront fills before checks.
    fn run_group_contents_and_upfront(self, request: &mut GroupScreenRequest<'_>) -> Self {
        let mut this = self;
        let owner = this.owner;
        let key = request.key;
        let ctx = request.ctx;
        let Some(core) = this.scratch.core.as_mut() else {
            return this;
        };
        let catalog = &core.shared.catalog;
        let Some(group) = core.shared.groups.get(&key) else {
            return this;
        };
        let hosted = core
            .group_host_tables
            .get(&key)
            .unwrap_or(&core.empty_hosts);
        let view_inputs = context::build_group_view_inputs(
            request,
            group,
            catalog,
            hosted,
            core.file_field_words.as_ref(),
            core.position_words.as_slice(),
        );
        if let Some(worker_group) = core.groups.get_mut(&key) {
            let tree = match &this.lend {
                FileLend::Lent(walk) => walk.tree,
                FileLend::NotLent => &core.empty_tree,
            };
            let contents_start = owner.instruments().enter(ScanPoint::ScanContents.into());
            if matches!(ctx.file.read, FileRead::Available { .. }) {
                let view =
                    <<Owner::Upfront as UpfrontFillServicePort>::Words as FileInputsServicePort>::Screen::<'_, '_, S, F, _>::from(
                        (
                            owner.upfront().words(),
                            &core.reader_store,
                            worker_group.buffers.writes(),
                            ScreenedFileInputs::from((&view_inputs, tree)).0,
                            &mut worker_group.fact_cache,
                            RunWordsView::Borrowed(&worker_group.dictionary),
                            ProviderLoan::Absent,
                        ),
                    );
                <Owner::Screen as Screen>::Session::from((
                    owner.screen(),
                    &view,
                    &mut worker_group.screen_scratch,
                ))
                .contents(
                    &view_inputs.group.screens,
                    request.binding_nums,
                    request.verdicts,
                );
                drop(view);
                context::force_split_verdicts(
                    &view_inputs.group.bound,
                    request.binding_nums,
                    request.verdicts,
                );
            }
            owner.instruments().leave(contents_start, &[]);
        }
        GroupSyncServicePort::sync_group_fact_cache(
            <Owner::Upfront as UpfrontFillServicePort>::Sync::from((
                owner.upfront(),
                core.shared,
                &core.reader_store,
                &mut core.groups,
            )),
            key,
        );
        if let Some(worker_group) = core.groups.get_mut(&key) {
            let fill_start = owner.instruments().enter(ScanPoint::ScanFill.into());
            let fill_ctx = context::fill_context(&core.shared.catalog, group, request);
            GroupFillServicePort::fill(
                <Owner::Upfront as UpfrontFillServicePort>::Fill::from((
                    owner.upfront(),
                    &fill_ctx,
                    this.projects,
                    worker_group,
                    &mut this.lend,
                )),
                FillStage::Upfront,
            );
            owner.instruments().leave(fill_start, &[]);
        }
        this
    }

    /// Projects position words needed after upfront fills for surviving bindings on whole-parse files.
    fn project_group_post_words(self, request: &mut GroupScreenRequest<'_>) -> Self {
        let this = self;
        let (owner, key, ctx) = (this.owner, request.key, request.ctx);
        let Some(core) = this.scratch.core.as_mut() else {
            return this;
        };
        let (Some(group), Some(worker_group)) =
            (core.shared.groups.get(&key), core.groups.get_mut(&key))
        else {
            return this;
        };
        let has_partials = if worker_group.fact_cache.log.partials.is_empty() {
            Presence::Absent
        } else {
            Presence::Present
        };
        if ctx.lend_state.parse == ParseRecovery::Whole
            && let Some(needed_mode) = context::surviving_word_demand(
                group,
                request.entries,
                request.verdicts,
                &worker_group.screen_scratch,
                has_partials,
            )
            && context::needs_post_word_projection(request.projection.word_state, needed_mode)
                == Presence::Present
        {
            worker_group.screen_scratch.non_ascii_bare_word = match &this.lend {
                FileLend::Lent(walk) => owner.project_position_words(
                    walk.words,
                    walk.symbols,
                    WordProjectionRequest {
                        source_bytes: ctx.source_bytes,
                        mode: needed_mode,
                    },
                    &mut worker_group.dictionary,
                    &mut worker_group.screen_scratch.symbol_word_cache,
                    &mut core.position_words,
                ),
                FileLend::NotLent => {
                    core.position_words.clear();
                    NonAsciiBareWord::Absent
                }
            };
        }
        this
    }

    /// Screens checks with on-demand facts and executes post-checks tail fills.
    fn run_group_checks_and_tail(
        self,
        request: &mut GroupScreenRequest<'_>,
    ) -> PassStep<Self, ScreenResults> {
        let mut this = self.project_group_post_words(request);
        let mut counts = context::empty_screen_results();
        let (owner, key, ctx) = (this.owner, request.key, request.ctx);
        if let Some(core) = this.scratch.core.as_mut()
            && let Some(group) = core.shared.groups.get(&key)
        {
            let hosted = core
                .group_host_tables
                .get(&key)
                .unwrap_or(&core.empty_hosts);
            let checks_view = context::build_group_view_inputs(
                request,
                group,
                &core.shared.catalog,
                hosted,
                core.file_field_words.as_ref(),
                core.position_words.as_slice(),
            );
            if let Some(worker_group) = core.groups.get_mut(&key) {
                let checks_start = owner.instruments().enter(ScanPoint::ScanChecks.into());
                if ctx.lend_state.parse == ParseRecovery::Whole {
                    let CheckFileLoan {
                        tree,
                        words,
                        provider,
                    } = match &mut this.lend {
                        FileLend::Lent(num_file) => CheckFileLoan {
                            tree: num_file.tree,
                            words: RunWordsView::Mutable(&mut worker_group.dictionary),
                            provider: ProviderLoan::Lent(LentProvider {
                                facts: num_file.facts,
                                file_words: num_file.fact_words,
                                language: checks_view.language_name,
                                bounds: context::check_extent_bounds(
                                    checks_view.file_id,
                                    num_file.tree,
                                    checks_view.source,
                                ),
                                reserved: &worker_group.reserved,
                                word_cache: &mut worker_group.file_word_cache,
                            }),
                        },
                        FileLend::NotLent => CheckFileLoan {
                            tree: &core.empty_tree,
                            words: RunWordsView::Borrowed(&worker_group.dictionary),
                            provider: ProviderLoan::Absent,
                        },
                    };
                    let view = <<Owner::Upfront as UpfrontFillServicePort>::Words as FileInputsServicePort>::Screen::<'_, '_, S, F, _>::from((
                        owner.upfront().words(),
                        &core.reader_store,
                        worker_group.buffers.writes(),
                        ScreenedFileInputs::from((&checks_view, tree)).0,
                        &mut worker_group.fact_cache,
                        words,
                        provider,
                    ));
                    <Owner::Screen as Screen>::Session::from((
                        owner.screen(),
                        &view,
                        &mut worker_group.screen_scratch,
                    ))
                    .checks(
                        &checks_view.group.screens,
                        request.binding_nums,
                        request.verdicts,
                    );
                    drop(view);
                    counts = ScreenResults::from(&worker_group.screen_scratch);
                }
                owner.instruments().leave(checks_start, &[]);
            }
            this = this.run_group_tail_fill(request);
        }
        PassStep {
            next: this,
            value: counts,
        }
    }

    /// Executes post-checks tail fills for `request.key`.
    fn run_group_tail_fill(self, request: &GroupScreenRequest<'_>) -> Self {
        let mut this = self;
        if let Some(core) = this.scratch.core.as_mut()
            && let Some(group) = core.shared.groups.get(&request.key)
            && let Some(worker_group) = core.groups.get_mut(&request.key)
        {
            let fill_ctx = context::fill_context(&core.shared.catalog, group, request);
            GroupFillServicePort::fill(
                <Owner::Upfront as UpfrontFillServicePort>::Fill::from((
                    this.owner.upfront(),
                    &fill_ctx,
                    this.projects,
                    worker_group,
                    &mut this.lend,
                )),
                FillStage::Tail,
            );
        }
        this
    }
}

impl<'l, 't: 'l, Sc, Sym, Proj, U, Kit, S, L, Prof, F, R> ScreenedFileServicePort
    for ScreenedFileWriter<
        '_,
        '_,
        '_,
        'l,
        't,
        ScreeningPassService<Sc, Sym, Proj, U, Kit>,
        S,
        L,
        Prof,
        F,
        R,
        Kit,
    >
where
    Sc: Screen,
    Sym: SymbolTable + Send + Sync,
    Proj: WordProjectionServicePort + Send + Sync,
    U: UpfrontFillServicePort<Instruments = Kit> + Send + Sync,
    Kit: Instruments,
    S: Tables,
    L: Locate,
    Prof: ProjectTablesServicePort<Kit>,
    F: FactAccess,
    R: RunServicePort<S>,
{
    fn pass(mut self) -> ScreenedFile {
        let init = self.init_group_screen_pass();
        self = init.next;
        let Some(PreparedPassGroups {
            mut results,
            language_name,
            by_group,
        }) = init.value
        else {
            return context::default_screened_file(self.file);
        };
        let file = self.file;
        let lend_state = context::lend_completeness(match &self.lend {
            FileLend::Lent(walk) => Some(walk.completeness),
            FileLend::NotLent => None,
        });
        let source_bytes = context::available_source_bytes(file.read);
        let ctx = GroupScreenContext {
            file,
            source_bytes,
            lend_state,
            language_name: &language_name,
        };
        for (key, entries) in by_group {
            let prep = self.prepare_group_contents(key, &ctx, &entries);
            self = prep.next;
            let Some(projection) = prep.value else {
                continue;
            };
            let mut verdicts = vec![Verdict::Run; entries.len()];
            let binding_nums = context::binding_numbers_of(&entries);
            let mut request = GroupScreenRequest {
                key,
                ctx: &ctx,
                entries: &entries,
                binding_nums: &binding_nums,
                verdicts: &mut verdicts,
                projection,
            };
            self = self.run_group_contents_and_upfront(&mut request);
            let tail = self.run_group_checks_and_tail(&mut request);
            self = tail.next;
            if let Some(tail_core) = self.scratch.core.as_mut()
                && tail_core.groups.contains_key(&key)
            {
                context::add_screen_counts(
                    &mut tail_core.last_distinct_pairs,
                    &mut tail_core.last_literal_positions,
                    tail.value,
                );
            }
            context::apply_group_verdicts(&entries, &verdicts, &mut results);
        }
        ScreenedFile::from(results)
    }
}
