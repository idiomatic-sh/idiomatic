//! Concrete [`ScreeningPassService`] driving the two-pass contents -> fill -> checks workflow
//! and [`ScreenedFile`] operations.

use super::interface::{ScreenedFileServicePort, ScreeningPassServicePort};
use super::types::GroupScreenRequest;
use super::types::{
    FieldVocabulary, FileLend, GroupProjectionState, GroupScreenContext, GroupViewInputs, LentWalk,
    ScreenedFile, ScreenedRule, WordProjectionMode, WordProjectionRequest,
};
use crate::file_visit::types::{GroupKey, PreparedGroup, ScanScratch};
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::scan::concepts::file_inputs::types::{
    FileFactCache, FileInputs, LentProvider, RunWordsView,
};
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::scan::concepts::upfront_fill::types::GroupRuleEntry;

use crate::scan::concepts::word_projection::service as word_projection;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{FileBytes, FileLanguage, FileRead, HostSource, ScanFile};
use crate::screen::interface::ScreenServicePort as Screen;
use crate::screen::types::{NonAsciiBareWord, Verdict};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;

use instrumentation::Instruments;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::types::ByteSlice;

use ryo_plan::lower::types::BindingNumber;
use ryo_relations::description::types::LanguageName;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::table::types::{CellWord, Count};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;
use ryo_tree::tree_read::types::FileColumns;
use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::scan::concepts::upfront_fill::interface::UpfrontFillServicePort;
use crate::scan::concepts::word_projection::interface::{
    FieldWordsServicePort, FileEntryGrouperServicePort,
};

use crate::scan::concepts::file_inputs::interface::FileInputsServicePort;
use crate::scan::concepts::file_relations::interface::FileRelationsServicePort as _;
use crate::screen::types::ScreenResults;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::TraversalFieldWords as FieldWords;
use ryo_symbols::lookup::interface::LookupServicePort as _;
mod context;
/// Selected policies for file screening.
pub(super) struct ScreeningPassService<Sc, Sym, Fields, U, G, Kit> {
    /// Contents and witness screening policy.
    screen: Sc,
    /// Resolves token spellings in the active file.
    symbols: Sym,
    /// Projects field names into group dictionaries.
    fields: Fields,
    /// Indexes and fills relations needed before checks.
    upfront: U,
    /// Partitions enabled entries by prepared group.
    grouper: G,
    /// Recorder for this worker and its borrowed operations.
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
    /// Keep the selected collaborators for this worker’s lifetime.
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
        = FileScreeningService<'a, 's, 'f, 'l, 't, Self, S, L, H, P, F, R, Kit>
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
pub(super) struct FileScreeningService<'a, 's, 'f, 'l, 't, Policy, S, L, H, P, F, R, Kit>
where
    S: Tables,
    R: RunServicePort<S>,
{
    /// Policy chosen when the worker opened.
    policy: &'a Policy,
    /// File whose enabled rules are being screened.
    file: &'a ScanFile<'f>,
    /// Suppliers in project layout order.
    projects: &'a [P],
    /// Optional file model borrowed for screening.
    lend: FileLend<'l, 't, F>,
    /// Contents and checks scratch owned by the active worker.
    scratch: &'a mut ScanScratch<'s, S, L, H, (), Kit, R>,
}
impl<'a, 's, 'f, 'l, 't, Policy, S, L, H, P, F, R, Kit>
    FileScreeningService<'a, 's, 'f, 'l, 't, Policy, S, L, H, P, F, R, Kit>
where
    S: Tables,
    R: RunServicePort<S>,
{
    /// Borrow the selected inputs for one operation.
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
    )> for FileScreeningService<'a, 's, 'f, 'l, 't, Policy, S, L, H, P, F, R, Kit>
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
    for FileScreeningService<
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
    fn pass(mut self) -> ScreenedFile {
        let file = self.file;
        let mut results: Vec<ScreenedRule> = file
            .rules
            .rules
            .iter()
            .map(|rule| ScreenedRule {
                binding: rule.binding,
                verdict: Verdict::Run,
            })
            .collect();
        let Some(core) = self.scratch.core_mut() else {
            return ScreenedFile::from(results);
        };
        core.last_distinct_pairs = Count::from(0_usize);
        core.last_literal_positions = Count::from(0_usize);
        if results.is_empty() {
            return ScreenedFile::from(results);
        }

        let lend_state = word_projection::lend_completeness(&self.lend);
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

        let by_group = self.policy.grouper.group(shared, file);
        let ctx = GroupScreenContext {
            file,
            source_bytes,
            lend_state,
            language_name: &language_name,
        };

        for (key, entries) in by_group {
            let Some(projection) = self.prepare_contents(key, &ctx, &entries) else {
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
            self.run_contents(&mut request);
            self.fill_upfront(&mut request);
            let counts = self.run_checks(&mut request);
            self.fill_tail(&mut request, counts);
            for (entry, &verdict) in entries.iter().zip(verdicts.iter()) {
                if let Some(slot) = results.get_mut(usize::from(entry.rule_index)) {
                    slot.verdict = verdict;
                }
            }
        }
        ScreenedFile::from(results)
    }
}
/// The ordered phases of one file group's screening session.
trait GroupScreeningServicePort {
    /// Reset slots and establish the field and word projection.
    fn prepare_contents(
        &mut self,
        key: GroupKey,
        ctx: &GroupScreenContext<'_>,
        entries: &[GroupRuleEntry],
    ) -> Option<GroupProjectionState>;
    /// Screen the available contents before any provider fills.
    fn run_contents(&mut self, request: &mut GroupScreenRequest<'_>);
    /// Fill the surviving bindings and prepare the final projection.
    fn fill_upfront(&mut self, request: &mut GroupScreenRequest<'_>);
    /// Screen checks with on-demand facts.
    fn run_checks(&mut self, request: &mut GroupScreenRequest<'_>) -> ScreenResults;
    /// Populate deferred engine and project relations and record counts.
    fn fill_tail(&mut self, request: &mut GroupScreenRequest<'_>, counts: ScreenResults);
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
