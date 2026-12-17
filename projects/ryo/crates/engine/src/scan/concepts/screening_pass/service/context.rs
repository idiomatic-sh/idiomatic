//! Derive both up-front and surviving-tail fill requests from the same group data.
use super::super::interface::ScreeningPassServicePort as _;
use super::super::types::GroupScreenContext;
use super::super::types::{
    FieldVocabulary, FileLend, GroupProjectionState, GroupScreenRequest, GroupViewInputs,
    WordProjectionMode, WordProjectionRequest, WordProjectionState,
};
use super::{FileScreeningWriter, ScreeningPassService, ViewStorage};
use crate::file_visit::types::GroupKey;
use crate::file_visit::types::PreparedGroup;
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::scan::concepts::file_inputs::interface::{
    CacheResetServicePort as _, FileInputsServicePort,
};
use crate::scan::concepts::file_inputs::types::{FileInputs, LentProvider, RunWordsView};
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::scan::concepts::file_relations::types::ExtentBounds;
use crate::scan::concepts::upfront_fill::interface::UpfrontFillServicePort;
use crate::scan::concepts::upfront_fill::interface::{
    GroupFillServicePort as _, GroupSyncServicePort as _,
};
use crate::scan::concepts::upfront_fill::types::FillStage;
use crate::scan::concepts::upfront_fill::types::{GroupRuleEntry, UpfrontFillContext};
use crate::scan::concepts::word_projection::interface::{
    FieldWordsServicePort, FileEntryGrouperServicePort,
};
use crate::scan::concepts::word_projection::service as word_projection;
use crate::scan::types::{FileRead, ScanPoint};
use crate::screen::interface::ScreenServicePort as Screen;
use crate::screen::interface::ScreenSessionServicePort as _;
use crate::screen::types::Verdict;
use crate::screen::types::{NonAsciiBareWord, ParseRecovery, ScreenResults};
use instrumentation::Instruments;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_operators::run::interface::RunServicePort;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::partition::types::RuleCut;
use ryo_programs::bind::types::BoundCutView;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;
use ryo_tree::tree_read::types::{FileSummary, Presence};
use std::cell::RefCell;
/// Builds an [`UpfrontFillContext`] for either pre-checks upfront fills or post-checks tail fills.
pub(super) fn fill<'a>(
    catalog: &'a CatalogSnapshot,
    group: &'a PreparedGroup,
    entries: &'a [GroupRuleEntry],
    binding_nums: &'a [BindingNumber],
    verdicts: &'a [Verdict],
    ctx: &'a GroupScreenContext<'a>,
) -> UpfrontFillContext<'a> {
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
impl<Sc, Sym, Fields, U, G, Kit> ScreeningPassService<Sc, Sym, Fields, U, G, Kit>
where
    Sc: Screen,
    Sym: SymbolTable + Send + Sync,
    Fields: FieldWordsServicePort + Send + Sync,
    U: UpfrontFillServicePort<Instruments = Kit> + Send + Sync,
    G: FileEntryGrouperServicePort + Send + Sync,
    Kit: Instruments,
{
    /// Reset slots and establish the field and word projection.
    pub(super) fn prepare_contents<'l, 't, S, L, H, P, F, R>(
        &self,
        session: &mut FileScreeningWriter<'_, '_, '_, 'l, 't, Self, S, L, H, P, F, R, Kit>,
        key: GroupKey,
        ctx: &GroupScreenContext<'_>,
        entries: &[GroupRuleEntry],
    ) -> Option<GroupProjectionState>
    where
        't: 'l,
        S: Tables,
        L: Locate,
        P: ProjectTablesServicePort<Kit>,
        F: FactAccess,
        R: RunServicePort<S>,
    {
        let policy = self;
        let lend = &mut session.lend;
        let core = session.scratch.core_mut()?;
        let catalog = &core.shared.state().catalog;
        let group = core.shared.state().groups.get(&key)?;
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

        let worker_group = core.groups.get_mut(&key)?;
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
        Some(GroupProjectionState { vocab, word_state })
    }
    /// Screen the available contents before any provider fills.
    pub(super) fn run_contents<'l, 't, S, L, H, P, F, R>(
        &self,
        session: &mut FileScreeningWriter<'_, '_, '_, 'l, 't, Self, S, L, H, P, F, R, Kit>,
        request: &mut GroupScreenRequest<'_>,
    ) where
        't: 'l,
        S: Tables,
        L: Locate,
        P: ProjectTablesServicePort<Kit>,
        F: FactAccess,
        R: RunServicePort<S>,
    {
        let key = request.key;
        let ctx = request.ctx;
        let policy = self;
        let lend = &mut session.lend;
        let Some(core) = session.scratch.core_mut() else {
            return;
        };
        let catalog = &core.shared.state().catalog;
        let Some(group) = core.shared.state().groups.get(&key) else {
            return;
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
            let tree = match lend {
                FileLend::Lent(walk) => walk.tree,
                FileLend::NotLent => &core.empty_tree,
            };
            let contents_start = policy.instruments.enter(ScanPoint::ScanContents.into());
            if matches!(ctx.file.read, FileRead::Available { .. }) {
                let buffers_cell = RefCell::new(worker_group.buffers.writes());
                let view = <U::Words as FileInputsServicePort>::Screen::<'_, '_, S, F, _>::from((
                    policy.upfront.words(),
                    view_inputs.reader_store,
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
    }
    /// Fill the surviving bindings and prepare the final projection.
    pub(super) fn fill_upfront<'l, 't, S, L, H, P, F, R>(
        &self,
        session: &mut FileScreeningWriter<'_, '_, '_, 'l, 't, Self, S, L, H, P, F, R, Kit>,
        request: &mut GroupScreenRequest<'_>,
    ) where
        't: 'l,
        S: Tables,
        L: Locate,
        P: ProjectTablesServicePort<Kit>,
        F: FactAccess,
        R: RunServicePort<S>,
    {
        let key = request.key;
        let ctx = request.ctx;
        let policy = self;
        let lend = &mut session.lend;
        let Some(core) = session.scratch.core_mut() else {
            return;
        };
        let catalog = &core.shared.state().catalog;
        let Some(group) = core.shared.state().groups.get(&key) else {
            return;
        };
        let binding_nums = request.binding_nums;
        let verdicts = &mut *request.verdicts;
        let entries = request.entries;
        let projects = session.projects;

        let word_state = request.projection.word_state;
        U::Sync::from((
            &policy.upfront,
            core.shared,
            &core.reader_store,
            &mut core.groups,
        ))
        .sync_group_fact_cache(key);
        let Some(worker_group) = core.groups.get_mut(&key) else {
            return;
        };
        let fill_start = policy.instruments.enter(ScanPoint::ScanFill.into());
        let fill_ctx = fill(catalog, group, entries, binding_nums, verdicts, ctx);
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
                word_projection::surviving_word_demand(group, entries, verdicts)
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
    }
    /// Screen checks with on-demand facts.
    pub(super) fn run_checks<'l, 't, S, L, H, P, F, R>(
        &self,
        session: &mut FileScreeningWriter<'_, '_, '_, 'l, 't, Self, S, L, H, P, F, R, Kit>,
        request: &mut GroupScreenRequest<'_>,
    ) -> ScreenResults
    where
        't: 'l,
        S: Tables,
        L: Locate,
        P: ProjectTablesServicePort<Kit>,
        F: FactAccess,
        R: RunServicePort<S>,
    {
        let mut counts = ScreenResults {
            distinct_pairs: Count::from(0_usize),
            literal_positions: Count::from(0_usize),
        };
        let key = request.key;
        let ctx = request.ctx;
        let policy = self;
        let lend = &mut session.lend;
        let Some(core) = session.scratch.core_mut() else {
            return counts;
        };
        let catalog = &core.shared.state().catalog;
        let Some(group) = core.shared.state().groups.get(&key) else {
            return counts;
        };
        let binding_nums = request.binding_nums;
        let verdicts = &mut *request.verdicts;
        let hosted = core
            .group_host_tables
            .get(&key)
            .unwrap_or(&core.empty_hosts);
        let Some(worker_group) = core.groups.get_mut(&key) else {
            return counts;
        };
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

        let view_inputs = &checks_view;
        let empty_tree = &core.empty_tree;
        let checks_start = policy.instruments.enter(ScanPoint::ScanChecks.into());

        if view_inputs.lend_state.parse == ParseRecovery::Whole {
            let facts_cell;
            let file_words_cell;
            let word_cache_cell = RefCell::new(std::mem::take(&mut worker_group.file_word_cache));
            let run_words_cell;
            let buffers_cell = RefCell::new(worker_group.buffers.writes());
            let (tree, words, provider) = match lend {
                FileLend::Lent(num_file) => {
                    let bounds = ExtentBounds {
                        home: view_inputs.file_id,
                        elements: Count::from(usize::from(
                            FileSummary::from(num_file.tree).elements,
                        )),
                        bytes: Count::from(<&[u8]>::from(view_inputs.source).len()),
                    };
                    facts_cell = RefCell::new(&mut *num_file.facts);
                    file_words_cell = RefCell::new(&mut *num_file.fact_words);
                    run_words_cell = RefCell::new(&mut worker_group.dictionary);
                    (
                        num_file.tree,
                        RunWordsView::Lazy(&run_words_cell),
                        Some(LentProvider {
                            facts: &facts_cell,
                            file_words: &file_words_cell,
                            language: view_inputs.language_name,
                            bounds,
                            reserved: &worker_group.reserved,
                            word_cache: &word_cache_cell,
                        }),
                    )
                }
                FileLend::NotLent => (
                    empty_tree,
                    RunWordsView::Borrowed(&worker_group.dictionary),
                    None,
                ),
            };
            let view = <U::Words as FileInputsServicePort>::Screen::<'_, '_, S, F, _>::from((
                policy.upfront.words(),
                view_inputs.reader_store,
                FileInputs::from((
                    view_inputs,
                    tree,
                    &worker_group.fact_cache,
                    words,
                    provider,
                    &buffers_cell,
                )),
            ));
            Sc::Session::from((&policy.screen, &view, &mut worker_group.screen_scratch)).checks(
                &view_inputs.group.screens,
                binding_nums,
                verdicts,
            );
            drop(view);
            worker_group.file_word_cache = word_cache_cell.into_inner();
            counts = ScreenResults::from(&worker_group.screen_scratch);
        }
        policy.instruments.leave(checks_start, &[]);

        counts
    }
    /// Populate deferred engine and project relations and record counts.
    pub(super) fn fill_tail<'l, 't, S, L, H, P, F, R>(
        &self,
        session: &mut FileScreeningWriter<'_, '_, '_, 'l, 't, Self, S, L, H, P, F, R, Kit>,
        request: &mut GroupScreenRequest<'_>,
        counts: ScreenResults,
    ) where
        't: 'l,
        S: Tables,
        L: Locate,
        P: ProjectTablesServicePort<Kit>,
        F: FactAccess,
        R: RunServicePort<S>,
    {
        let key = request.key;
        let ctx = request.ctx;
        let policy = self;
        let lend = &mut session.lend;
        let Some(core) = session.scratch.core_mut() else {
            return;
        };
        let catalog = &core.shared.state().catalog;
        let Some(group) = core.shared.state().groups.get(&key) else {
            return;
        };
        let binding_nums = request.binding_nums;
        let verdicts = &mut *request.verdicts;
        let Some(worker_group) = core.groups.get_mut(&key) else {
            return;
        };
        let projects = session.projects;
        let entries = request.entries;
        let post = fill(catalog, group, entries, binding_nums, verdicts, ctx);
        U::Fill::from((
            &policy.upfront,
            &post,
            projects,
            &mut *worker_group,
            &mut *lend,
        ))
        .fill(FillStage::Tail);
        core.last_distinct_pairs = Count::from(
            usize::from(core.last_distinct_pairs)
                .saturating_add(usize::from(counts.distinct_pairs)),
        );
        core.last_literal_positions = Count::from(
            usize::from(core.last_literal_positions)
                .saturating_add(usize::from(counts.literal_positions)),
        );
    }
}
