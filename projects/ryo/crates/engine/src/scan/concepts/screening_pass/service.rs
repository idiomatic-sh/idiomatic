// ignore: idiomatic.arch/file-length - Cohesive two-pass per-file screening service combining ScreeningPassService, word/field/fact projection, contents/checks pass transitions, and ScreenedFile accessors.
//! Unified [`ScreeningPassService`] driving the two-pass contents -> fill -> checks workflow
//! and [`ScreenedFile`] operations.

use super::interface::{ScreenedFileServicePort, ScreeningPassServicePort};
use super::types::{
    FieldVocabulary, FileLend, FileScreeningState, GroupProjectionState, GroupScreenContext,
    GroupScreenRequest, GroupViewInputs, LendState, LentWalk, ScreenedFile, ScreenedRule,
    WordProjectionMode, WordProjectionRequest, WordProjectionState,
};
use crate::answers::types::AbsentWord;
use crate::file_visit::types::{FrozenScan, GroupKey, PreparedGroup, ScanScratch};
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::scan::concepts::file_inputs::interface::{
    CacheResetServicePort as _, FileInputsServicePort,
};
use crate::scan::concepts::file_inputs::types::{
    FileFactCache, FileInputs, LentProvider, ProviderLoan, RefusalSlot, RunWordsView,
};
use crate::scan::concepts::file_relations::interface::FileRelationsServicePort as _;
use crate::scan::concepts::file_relations::types::{CatalogSnapshot, ExtentBounds};
use crate::scan::concepts::upfront_fill::interface::{
    GroupFillServicePort, GroupSyncServicePort, UpfrontFillServicePort,
};
use crate::scan::concepts::upfront_fill::types::{FillStage, GroupRuleEntry, UpfrontFillContext};
use crate::scan::concepts::word_projection::interface::WordProjectionServicePort;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{FileBytes, FileLanguage, FileRead, HostSource, ScanFile, ScanPoint};
use crate::screen::interface::{ScreenServicePort as Screen, ScreenSessionServicePort as _};
use crate::screen::types::{
    Completeness, NonAsciiBareWord, ParseRecovery, PositionWords, ProjectionCoverage, ScreenDemand,
    ScreenResults, Verdict,
};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::Instruments;
use ryo_language::NameText;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;
use ryo_language::author::concepts::symbol_table::types::{SymbolText, Symbols};
use ryo_language::author::types::{ByteSlice, SyntaxCompleteness};
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::types::FileCompleteness;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::TraversalFieldWords as FieldWords;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::partition::types::RuleCut;
use ryo_programs::bind::types::{BoundCutView, BoundGateReadsView, TreeNeed};
use ryo_relations::description::types::LanguageName;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::table::types::{CellWord, Count};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;
use ryo_tree::tree_read::types::{FileColumns, FileSummary, Presence};
use std::collections::BTreeMap;

/// Computes [`LendState`] from an optional file completeness summary (`None` when no file was lent).
#[must_use = "Use LendState to control contents screening, up-front filling, and checks."]
fn lend_completeness(completeness: Option<FileCompleteness>) -> LendState {
    match completeness {
        Some(file_comp) => {
            let syntax_ok = file_comp.syntax == SyntaxCompleteness::Complete;
            let lexical_ok = file_comp.lexical == SyntaxCompleteness::Complete;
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
            }
        }
        None => LendState {
            parse: ParseRecovery::Whole,
            completeness: Completeness {
                kinds: ProjectionCoverage::Complete,
                fields: ProjectionCoverage::Complete,
                words: ProjectionCoverage::Complete,
            },
        },
    }
}

/// Reports whether any active binding in `group` has pre-fill content word clauses.
#[must_use = "Inspect presence to decide whether contents pass needs projected position words."]
fn contents_needs_position_words(group: &PreparedGroup, entries: &[GroupRuleEntry]) -> Presence {
    if entries.iter().any(|entry| {
        ScreenDemand::from((&group.screens, entry.binding)).has_word_clauses == Presence::Present
    }) {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Reports whether `group`'s reserved absent word is `TextId(0)`, guaranteeing `dict.find`
/// never collides with the sentinel `TextId(0)`.
#[must_use = "Inspect presence to decide whether FindOnly projection is collision-free."]
fn can_find_only(group: &PreparedGroup) -> Presence {
    if group.absent == AbsentWord::Known(TextId::from(0_u32)) {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Reports whether surviving bindings require projected position words for checks and whether
/// any surviving binding requires interning unseen tokens (`TextMatching`/`SyntaxMatches`).
#[must_use = "Use returned WordProjectionMode to decide whether checks need word projection."]
fn surviving_word_demand(
    group: &PreparedGroup,
    entries: &[GroupRuleEntry],
    verdicts: &[Verdict],
) -> Option<WordProjectionMode> {
    let mut needs_words = false;
    let mut needs_intern = can_find_only(group) == Presence::Absent;
    for (entry, &verdict) in entries.iter().zip(verdicts.iter()) {
        if verdict == Verdict::Skip {
            continue;
        }
        let gate_needs_words = BoundGateReadsView::from((&group.bound, entry.binding))
            .0
            .is_ok_and(|gate| gate.gate_tree.contains(&TreeNeed::Words));
        if gate_needs_words
            || ScreenDemand::from((&group.screens, entry.binding))
                .tree_needs
                .contains(&TreeNeed::Words)
        {
            needs_words = true;
        }
        if ScreenDemand::from((&group.screens, entry.binding)).needs_word_interning
            == Presence::Present
        {
            needs_words = true;
            needs_intern = true;
        }
    }
    if !needs_words {
        None
    } else if needs_intern {
        Some(WordProjectionMode::Intern)
    } else {
        Some(WordProjectionMode::FindOnly)
    }
}

/// Reports whether `spelling` is a bare identifier-like token whose parser-normalized spelling
/// can differ from its raw source text: either a non-ASCII identifier or a backslash-escaped identifier.
#[must_use = "Inspect NonAsciiBareWord to decide whether FactColumn clauses must be bypassed."]
fn is_normalizable_bare_word(spelling: NameText<'_>) -> NonAsciiBareWord {
    let text = <&str>::from(spelling);
    let bytes = text.as_bytes();
    let Some(&first) = bytes.first() else {
        return NonAsciiBareWord::Absent;
    };
    if !text.is_ascii()
        && bytes.iter().all(|&byte| {
            !byte.is_ascii() || byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'
        })
    {
        return NonAsciiBareWord::Present;
    }
    if bytes.contains(&b'\\')
        && (!first.is_ascii() || matches!(first, b'\\' | b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'$'))
        && bytes
            .iter()
            .all(|&byte| !byte.is_ascii_whitespace() && !matches!(byte, b'\'' | b'"' | b'`'))
    {
        NonAsciiBareWord::Present
    } else {
        NonAsciiBareWord::Absent
    }
}

/// Chains a consumed `ScreeningPassService` handle alongside one stage output.
struct PassStep<Next, Value> {
    /// Service handle holding updated pass state.
    next: Next,
    /// Output produced by the completed stage.
    value: Value,
}

/// Extracted source bytes and lend completeness for constructing [`GroupScreenContext`].
struct ScreenSourceLend<'a> {
    /// Raw file source bytes (or empty when unreadable or missing).
    bytes: FileBytes<'a>,
    /// Combined syntax and lexical completeness of the lent file.
    lend_state: LendState,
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

/// Returns default `Verdict::Run` entries when group screening does not apply.
fn default_screened_file(file: &ScanFile<'_>) -> ScreenedFile {
    ScreenedFile::from(
        file.rules
            .rules
            .iter()
            .map(|rule| ScreenedRule {
                binding: rule.binding,
                verdict: Verdict::Run,
            })
            .collect::<Vec<_>>(),
    )
}

/// Extracts source bytes and lends completeness for constructing [`GroupScreenContext`].
fn screen_source_and_lend<'a, F>(
    file: &ScanFile<'a>,
    lend: &FileLend<'_, '_, F>,
) -> ScreenSourceLend<'a> {
    let lend_state = lend_completeness(match lend {
        FileLend::Lent(walk) => Some(walk.completeness),
        FileLend::NotLent => None,
    });
    let bytes = match file.read {
        FileRead::Available { bytes, .. } => bytes,
        FileRead::Missing(_) | FileRead::Unreadable(_) => FileBytes::from(&[][..]),
    };
    ScreenSourceLend { bytes, lend_state }
}

/// Builds an [`UpfrontFillContext`] for either pre-checks upfront fills or post-checks tail fills.
fn fill_context<'a>(
    catalog: &'a CatalogSnapshot,
    group: &'a PreparedGroup,
    request: &'a GroupScreenRequest<'a>,
) -> UpfrontFillContext<'a> {
    UpfrontFillContext {
        catalog,
        group,
        entries: request.entries,
        binding_nums: request.binding_nums,
        verdicts: request.verdicts,
        language_name: request.ctx.language_name,
        source_bytes: Count::from(<&[u8]>::from(request.ctx.source_bytes).len()),
        file: request.ctx.file,
    }
}

/// Resolves the language name for `file_language` from the frozen scan vocabularies.
fn resolve_group_language_name(shared: &FrozenScan<'_>, language: FileLanguage) -> LanguageName {
    match language {
        FileLanguage::Claimed(lang_num) => {
            let idx = usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX);
            match shared.vocabularies.get(idx) {
                Some(vocab) => vocab.name.clone(),
                None => LanguageName::from(String::new()),
            }
        }
        FileLanguage::Unclaimed => LanguageName::from(String::new()),
    }
}

/// Selected policies for file screening.
pub(super) struct ScreeningPassPolicies<Sc, Sym, Proj, U, Kit> {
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

/// Constructed sub-service driving two-pass file screening and scoped per-file passes.
pub(super) struct ScreeningPassService<P, State = ()> {
    /// Retained screening collaborators and instrumentation.
    policies: P,
    /// Idle `()` on root service, or active per-file screening state.
    state: State,
}

#[cfg(test)]
impl ScreeningPassService<()> {
    /// Expose lend completeness helper to unit tests without widening production API surface.
    pub(super) fn lend_completeness_for_test(completeness: Option<FileCompleteness>) -> LendState {
        lend_completeness(completeness)
    }

    /// Expose normalizable bare-word helper to unit tests without widening production API surface.
    pub(super) fn is_normalizable_bare_word_for_test(spelling: NameText<'_>) -> NonAsciiBareWord {
        is_normalizable_bare_word(spelling)
    }
}

impl<Sc, Sym, Proj, U, Kit> ScreeningPassService<ScreeningPassPolicies<Sc, Sym, Proj, U, Kit>>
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
            policies: ScreeningPassPolicies {
                screen,
                symbols,
                projection,
                upfront,
                instruments,
            },
            state: (),
        }
    }
}

impl<Sc, Sym, Proj, U, Kit> ScreeningPassServicePort<Kit>
    for ScreeningPassService<ScreeningPassPolicies<Sc, Sym, Proj, U, Kit>>
where
    Sc: Screen,
    Sym: SymbolTable + Send + Sync,
    Proj: WordProjectionServicePort + Send + Sync,
    U: UpfrontFillServicePort<Instruments = Kit> + Send + Sync,
    Kit: Instruments,
{
    type Screen = Sc;
    fn screen(&self) -> &Self::Screen {
        &self.policies.screen
    }
    type File<'a, 's, 'f, 'l, 't, S, L, P, F, R>
        = ScreeningPassService<&'a Self, FileScreeningState<'a, 's, 'f, 'l, 't, S, L, P, F, R, Kit>>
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
            let id = match self.policies.symbols.text_of(symbols, slice, sym) {
                SymbolText::Text(name) => {
                    if is_normalizable_bare_word(name) == NonAsciiBareWord::Present {
                        has_non_ascii_bare = NonAsciiBareWord::Present;
                    }
                    let bytes = TextBytes::from(<&str>::from(name).as_bytes());
                    match mode {
                        WordProjectionMode::FindOnly => match self
                            .policies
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
                            .policies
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

impl<'a, 's, 'f, 'l, 't, Owner, S, L, P, F, R, Kit>
    From<(
        &'a Owner,
        &'a ScanFile<'f>,
        &'a [P],
        FileLend<'l, 't, F>,
        &'a mut ScanScratch<'s, S, L, (), Kit, R>,
    )>
    for ScreeningPassService<&'a Owner, FileScreeningState<'a, 's, 'f, 'l, 't, S, L, P, F, R, Kit>>
where
    S: Tables,
    R: RunServicePort<S>,
{
    fn from(
        (policy, file, projects, lend, scratch): (
            &'a Owner,
            &'a ScanFile<'f>,
            &'a [P],
            FileLend<'l, 't, F>,
            &'a mut ScanScratch<'s, S, L, (), Kit, R>,
        ),
    ) -> Self {
        Self {
            policies: policy,
            state: FileScreeningState {
                file,
                projects,
                lend,
                scratch,
            },
        }
    }
}

impl<'l, 't: 'l, Sc, Sym, Proj, U, Kit, S, L, P, F, R>
    ScreeningPassService<
        &'_ ScreeningPassService<ScreeningPassPolicies<Sc, Sym, Proj, U, Kit>>,
        FileScreeningState<'_, '_, '_, 'l, 't, S, L, P, F, R, Kit>,
    >
where
    Sc: Screen,
    Sym: SymbolTable + Send + Sync,
    Proj: WordProjectionServicePort + Send + Sync,
    U: UpfrontFillServicePort<Instruments = Kit> + Send + Sync,
    Kit: Instruments,
    S: Tables,
    L: Locate,
    P: ProjectTablesServicePort<Kit>,
    F: FactAccess,
    R: RunServicePort<S>,
{
    /// Initializes result slots and resets scratch counters, returning the language name and
    /// group partitions when screening should run.
    fn init_group_screen_pass(self) -> PassStep<Self, Option<PreparedPassGroups>> {
        let this = self;
        let policy = &this.policies.policies;
        let results: Vec<ScreenedRule> = this
            .state
            .file
            .rules
            .rules
            .iter()
            .map(|rule| ScreenedRule {
                binding: rule.binding,
                verdict: Verdict::Run,
            })
            .collect();
        let Some(core) = this.state.scratch.core.as_mut() else {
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
        let language_name = resolve_group_language_name(core.shared, this.state.file.language);
        let by_group =
            policy
                .projection
                .group(core.shared.bindings, &core.shared.groups, this.state.file);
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
        let owner = this.policies;
        let policy = &owner.policies;
        let Some(core) = this.state.scratch.core.as_mut() else {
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
        let Some(worker_group) = core.groups.get_mut(&key) else {
            return PassStep {
                next: this,
                value: None,
            };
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
        let dynamic_fields: &[NameText<'_>] = match &this.state.lend {
            FileLend::Lent(walk) => walk.fields.0.as_slice(),
            FileLend::NotLent => &[],
        };
        policy.projection.refresh_file_fields(
            dynamic_fields,
            vocab,
            &mut worker_group.dictionary,
            &mut core.file_field_words,
        );
        let word_state = if let Some(request) = contents_words {
            worker_group.screen_scratch.non_ascii_bare_word = match &this.state.lend {
                FileLend::Lent(walk) => owner.project_position_words(
                    walk.words,
                    walk.symbols,
                    request,
                    &mut worker_group.dictionary,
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
        PassStep {
            next: this,
            value: Some(GroupProjectionState { vocab, word_state }),
        }
    }

    /// Screens the available contents before any provider fills.
    fn run_group_contents(self, request: &mut GroupScreenRequest<'_>) -> Self {
        let this = self;
        let policy = &this.policies.policies;
        let key = request.key;
        let ctx = request.ctx;
        let Some(core) = this.state.scratch.core.as_mut() else {
            return this;
        };
        let catalog = &core.shared.catalog;
        let Some(group) = core.shared.groups.get(&key) else {
            return this;
        };
        let binding_nums = request.binding_nums;
        let verdicts = &mut *request.verdicts;
        let hosted = core
            .group_host_tables
            .get(&key)
            .unwrap_or(&core.empty_hosts);
        let contents_view = GroupViewInputs::from((
            key,
            ctx,
            group,
            catalog,
            request.projection.vocab,
            hosted,
            ViewStorage {
                file_field_words: core.file_field_words.as_ref(),
                position_words: core.position_words.as_slice(),
                reader_store: &core.reader_store,
            },
        ));
        if let Some(worker_group) = core.groups.get_mut(&key) {
            let view_inputs = &contents_view;
            let tree = match &this.state.lend {
                FileLend::Lent(walk) => walk.tree,
                FileLend::NotLent => &core.empty_tree,
            };
            let contents_start = policy.instruments.enter(ScanPoint::ScanContents.into());
            if matches!(ctx.file.read, FileRead::Available { .. }) {
                let view = <U::Words as FileInputsServicePort>::Screen::<'_, '_, S, F, _>::from((
                    policy.upfront.words(),
                    view_inputs.reader_store,
                    worker_group.buffers.writes(),
                    FileInputs::from((view_inputs, tree, &worker_group.fact_cache)),
                    RunWordsView::Borrowed(&worker_group.dictionary),
                    ProviderLoan::Absent,
                ));
                Sc::Session::from((&policy.screen, &view, &mut worker_group.screen_scratch))
                    .contents(&view_inputs.group.screens, binding_nums, verdicts);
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
        this
    }

    /// Projects position words needed after upfront fills for surviving bindings on whole-parse files.
    fn project_group_post_words(self, request: &mut GroupScreenRequest<'_>) -> Self {
        let this = self;
        let owner = this.policies;
        let key = request.key;
        let ctx = request.ctx;
        let Some(core) = this.state.scratch.core.as_mut() else {
            return this;
        };
        let Some(group) = core.shared.groups.get(&key) else {
            return this;
        };
        let Some(worker_group) = core.groups.get_mut(&key) else {
            return this;
        };
        if ctx.lend_state.parse == ParseRecovery::Whole
            && let Some(needed_mode) =
                surviving_word_demand(group, request.entries, request.verdicts)
            && matches!(
                (request.projection.word_state, needed_mode),
                (WordProjectionState::NotProjected, _)
                    | (WordProjectionState::FindOnly, WordProjectionMode::Intern)
            )
        {
            let _non_ascii = match &this.state.lend {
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

    /// Screens checks with on-demand facts after post-upfront word projection.
    fn run_group_checks(
        self,
        request: &mut GroupScreenRequest<'_>,
    ) -> PassStep<Self, ScreenResults> {
        let mut this = self.project_group_post_words(request);
        let mut counts = ScreenResults {
            distinct_pairs: Count::from(0_usize),
            literal_positions: Count::from(0_usize),
        };
        let policy = &this.policies.policies;
        let key = request.key;
        let ctx = request.ctx;
        let Some(core) = this.state.scratch.core.as_mut() else {
            return PassStep {
                next: this,
                value: counts,
            };
        };
        let Some(group) = core.shared.groups.get(&key) else {
            return PassStep {
                next: this,
                value: counts,
            };
        };
        let Some(worker_group) = core.groups.get_mut(&key) else {
            return PassStep {
                next: this,
                value: counts,
            };
        };
        let catalog = &core.shared.catalog;
        let binding_nums = request.binding_nums;
        let verdicts = &mut *request.verdicts;
        let hosted = core
            .group_host_tables
            .get(&key)
            .unwrap_or(&core.empty_hosts);
        let checks_view = GroupViewInputs::from((
            key,
            ctx,
            group,
            catalog,
            request.projection.vocab,
            hosted,
            ViewStorage {
                file_field_words: core.file_field_words.as_ref(),
                position_words: core.position_words.as_slice(),
                reader_store: &core.reader_store,
            },
        ));
        let checks_start = policy.instruments.enter(ScanPoint::ScanChecks.into());
        if ctx.lend_state.parse == ParseRecovery::Whole {
            let (tree, words, provider) = match &mut this.state.lend {
                FileLend::Lent(num_file) => {
                    let bounds = ExtentBounds {
                        home: checks_view.file_id,
                        elements: Count::from(usize::from(
                            FileSummary::from(num_file.tree).elements,
                        )),
                        bytes: Count::from(<&[u8]>::from(checks_view.source).len()),
                    };
                    (
                        num_file.tree,
                        RunWordsView::Mutable(&mut worker_group.dictionary),
                        ProviderLoan::Lent(LentProvider {
                            facts: num_file.facts,
                            file_words: num_file.fact_words,
                            language: checks_view.language_name,
                            bounds,
                            reserved: &worker_group.reserved,
                            word_cache: &mut worker_group.file_word_cache,
                        }),
                    )
                }
                FileLend::NotLent => (
                    &core.empty_tree,
                    RunWordsView::Borrowed(&worker_group.dictionary),
                    ProviderLoan::Absent,
                ),
            };
            let view = <U::Words as FileInputsServicePort>::Screen::<'_, '_, S, F, _>::from((
                policy.upfront.words(),
                checks_view.reader_store,
                worker_group.buffers.writes(),
                FileInputs::from((&checks_view, tree, &worker_group.fact_cache)),
                words,
                provider,
            ));
            Sc::Session::from((&policy.screen, &view, &mut worker_group.screen_scratch)).checks(
                &checks_view.group.screens,
                binding_nums,
                verdicts,
            );
            drop(view);
            counts = ScreenResults::from(&worker_group.screen_scratch);
        }
        policy.instruments.leave(checks_start, &[]);
        PassStep {
            next: this,
            value: counts,
        }
    }

    /// Records distinct-pair and literal-position counts and writes group verdicts back to `results`.
    fn finish_group_verdicts(
        self,
        key: GroupKey,
        counts: ScreenResults,
        entries: &[GroupRuleEntry],
        verdicts: &[Verdict],
        results: &mut [ScreenedRule],
    ) -> Self {
        let this = self;
        if let Some(tail_core) = this.state.scratch.core.as_mut()
            && tail_core.groups.contains_key(&key)
        {
            tail_core.last_distinct_pairs = Count::from(
                usize::from(tail_core.last_distinct_pairs)
                    .saturating_add(usize::from(counts.distinct_pairs)),
            );
            tail_core.last_literal_positions = Count::from(
                usize::from(tail_core.last_literal_positions)
                    .saturating_add(usize::from(counts.literal_positions)),
            );
        }
        for (entry, &verdict) in entries.iter().zip(verdicts.iter()) {
            if let Some(slot) = results.get_mut(usize::from(entry.rule_index)) {
                slot.verdict = verdict;
            }
        }
        this
    }
}

impl<'l, 't: 'l, Sc, Sym, Proj, U, Kit, S, L, P, F, R> ScreenedFileServicePort
    for ScreeningPassService<
        &'_ ScreeningPassService<ScreeningPassPolicies<Sc, Sym, Proj, U, Kit>>,
        FileScreeningState<'_, '_, '_, 'l, 't, S, L, P, F, R, Kit>,
    >
where
    Sc: Screen,
    Sym: SymbolTable + Send + Sync,
    Proj: WordProjectionServicePort + Send + Sync,
    U: UpfrontFillServicePort<Instruments = Kit> + Send + Sync,
    Kit: Instruments,
    S: Tables,
    L: Locate,
    P: ProjectTablesServicePort<Kit>,
    F: FactAccess,
    R: RunServicePort<S>,
{
    fn pass(self) -> ScreenedFile {
        let policy = &self.policies.policies;
        let PassStep {
            next: mut svc,
            value: prepared,
        } = self.init_group_screen_pass();
        let Some(PreparedPassGroups {
            mut results,
            language_name,
            by_group,
        }) = prepared
        else {
            return default_screened_file(svc.state.file);
        };
        let file = svc.state.file;
        let ScreenSourceLend {
            bytes: source_bytes,
            lend_state,
        } = screen_source_and_lend(file, &svc.state.lend);
        let ctx = GroupScreenContext {
            file,
            source_bytes,
            lend_state,
            language_name: &language_name,
        };
        for (key, entries) in by_group {
            let PassStep {
                next,
                value: maybe_projection,
            } = svc.prepare_group_contents(key, &ctx, &entries);
            svc = next;
            let Some(projection) = maybe_projection else {
                continue;
            };
            let mut verdicts = vec![Verdict::Run; entries.len()];
            let binding_nums: Vec<BindingNumber> =
                entries.iter().map(|entry| entry.binding).collect();
            let mut request = GroupScreenRequest {
                key,
                ctx: &ctx,
                entries: &entries,
                binding_nums: &binding_nums,
                verdicts: &mut verdicts,
                projection,
            };
            svc = svc.run_group_contents(&mut request);
            if let Some(core) = svc.state.scratch.core.as_mut()
                && let Some(group) = core.shared.groups.get(&key)
            {
                GroupSyncServicePort::sync_group_fact_cache(
                    U::Sync::from((
                        &policy.upfront,
                        core.shared,
                        &core.reader_store,
                        &mut core.groups,
                    )),
                    key,
                );
                if let Some(worker_group) = core.groups.get_mut(&key) {
                    let fill_start = policy.instruments.enter(ScanPoint::ScanFill.into());
                    let fill_ctx = fill_context(&core.shared.catalog, group, &request);
                    GroupFillServicePort::fill(
                        U::Fill::from((
                            &policy.upfront,
                            &fill_ctx,
                            svc.state.projects,
                            worker_group,
                            &mut svc.state.lend,
                        )),
                        FillStage::Upfront,
                    );
                    policy.instruments.leave(fill_start, &[]);
                }
            }
            let PassStep {
                next: after_checks,
                value: counts,
            } = svc.run_group_checks(&mut request);
            svc = after_checks;
            if let Some(core) = svc.state.scratch.core.as_mut()
                && let Some(group) = core.shared.groups.get(&key)
                && let Some(worker_group) = core.groups.get_mut(&key)
            {
                let fill_ctx = fill_context(&core.shared.catalog, group, &request);
                GroupFillServicePort::fill(
                    U::Fill::from((
                        &policy.upfront,
                        &fill_ctx,
                        svc.state.projects,
                        worker_group,
                        &mut svc.state.lend,
                    )),
                    FillStage::Tail,
                );
            }
            svc = svc.finish_group_verdicts(key, counts, &entries, &verdicts, &mut results);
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
impl<'a, S>
    From<(
        GroupKey,
        &'a GroupScreenContext<'a>,
        &'a PreparedGroup,
        &'a CatalogSnapshot,
        FieldVocabulary,
        &'a BTreeMap<HostSource, Result<S::Table, FileRefusal>>,
        ViewStorage<'a, S>,
    )> for GroupViewInputs<'a, S>
where
    S: Tables,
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
        let pos_words = if storage.position_words.is_empty() {
            PositionWords::NotProjected
        } else {
            PositionWords::Projected(storage.position_words)
        };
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
impl<'a, S>
    From<(
        &'a GroupViewInputs<'a, S>,
        &'a FileColumns,
        &'a FileFactCache<S>,
    )> for FileInputs<'a, S>
where
    S: Tables,
{
    fn from(
        (inputs, tree, cache): (
            &'a GroupViewInputs<'a, S>,
            &'a FileColumns,
            &'a FileFactCache<S>,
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
            cache,
            hosted: inputs.hosted,
            binding_hosted: &[],
            named_tables: &[],
            named_errors: &[],
            project_tables: &[],
            refusal_out: RefusalSlot::Ignored,
            walk: &inputs.group.walk,
            file_language: inputs.file_language,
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
