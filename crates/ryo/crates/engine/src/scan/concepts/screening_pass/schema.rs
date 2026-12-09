//! Helper structures and view construction for [`super::service::ScreeningPassService`].

use super::types::FileLend;
use crate::scan::concepts::file_inputs::types::{
    FileFactCache, FileInputs, LentProvider, RunWordsView, WordSlice,
};
use crate::scan::concepts::file_visit::types::{FrozenScan, GroupKey, PreparedGroup};
use crate::scan::concepts::upfront_fill::service::GroupRuleEntry;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{FileBytes, ScanFile};
use crate::screen::types::{Completeness, ParseRecovery, ProjectionCoverage};
use rustc_hash::FxHashMap;
use ryo_language::{
    ByteSlice, FactSource, FillCompleteness, SymbolTable as _, SymbolTableService, SymbolText,
    SyntaxCompleteness, WalkEngine,
};
use ryo_operators::{FieldWords, FileBuffers, HostedNumber};
use ryo_relations::{CatalogService, FileId, NO_SYMBOL, Relation, RelationName};
use ryo_symbols::{Dictionary, Intern as _, TextBytes, TextId};
use ryo_table::{Count, Tables};
use ryo_tree::FileTree;
use std::cell::RefCell;
use std::collections::BTreeMap;

/// Whether the active language uses static fixed field words or per-file field words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FieldVocabulary {
    /// Field codes are fixed across every file of the language.
    Fixed,
    /// Field codes vary per file and must be interned per visit.
    PerFile,
}

/// Extracted parse recovery, projection completeness, and fill completeness of a [`FileLend`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LendState {
    /// Syntax parse recovery classification.
    pub parse: ParseRecovery,
    /// Projection completeness flags for contents screening.
    pub completeness: Completeness,
    /// Whether every fill of this file is guaranteed complete.
    pub fills_complete: FillCompleteness,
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

/// Optional lazy fill handles wired into `FileInputs` during the post-fill checks pass.
pub(crate) struct LazyScreenHandles<'a, 'f, S, F>
where
    S: Tables,
    F: FactSource + ?Sized,
{
    /// Lent language provider for first-use catalog fills.
    pub provider: LentProvider<'a, 'f, F>,
    /// Mutable group buffers handle for first-use catalog fills.
    pub buffers: &'a RefCell<&'a mut FileBuffers<S>>,
}

/// Builds a `FileInputs` view over `inputs` and `partial_snapshot` for `Screen::contents`/`checks`.
#[expect(
    clippy::too_many_arguments,
    reason = "Screen view construction bridges group inputs, tree, cache, run words, optional lazy handles, and partials."
)]
#[must_use = "Pass the built FileInputs view into Screen::contents or Screen::checks."]
pub(crate) fn make_screen_view<'a, 'f, S, F>(
    inputs: &'a GroupViewInputs<'a, S>,
    tree: &'a FileTree,
    cache: &'a FileFactCache<S>,
    run_words: RunWordsView<'a>,
    lazy: Option<LazyScreenHandles<'a, 'f, S, F>>,
    empty_named: &'a FxHashMap<RelationName, S::Table>,
    empty_err: &'a FxHashMap<RelationName, FileRefusal>,
    partial_snapshot: &'a [Relation],
) -> FileInputs<'a, 'f, S, F, CatalogService>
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
        catalog: &CatalogService,
        reader_store: inputs.reader_store,
        cache,
        provider,
        hosted: inputs.hosted,
        named_tables: empty_named,
        named_errors: empty_err,
        project_tables: empty_named,
        partial_snapshot,
        run_words_view: run_words,
        lazy_buffers,
        refusal_out: None,
        walk: inputs.walk,
    }
}

/// Builds a checks-phase `FileInputs` view (wiring lazy first-use fills when lent) and invokes `visit`.
pub(crate) fn with_checks_view<S, F, R>(
    view_inputs: &GroupViewInputs<'_, S>,
    language_name: &ryo_relations::LanguageName,
    empty_tree: &FileTree,
    lend: &mut FileLend<'_, '_, F>,
    worker_group: &mut crate::scan::concepts::file_visit::types::GroupWorkerState<S>,
    partial_rels: &[Relation],
    visit: impl FnOnce(
        &FileInputs<'_, '_, S, F, CatalogService>,
        &mut crate::screen::types::ScreenScratch,
    ) -> R,
) -> R
where
    S: Tables,
    F: FactSource + ?Sized,
{
    let empty_named = FxHashMap::default();
    let empty_err = FxHashMap::default();
    match lend {
        FileLend::Lent { file: num_file, .. } => {
            let bounds = crate::scan::concepts::file_relations::types::ExtentBounds {
                home: view_inputs.file_id,
                elements: Count::from(usize::from(ryo_tree::TreeRead::element_count(
                    num_file.tree,
                ))),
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
                &empty_named,
                &empty_err,
                partial_rels,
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
                &empty_named,
                &empty_err,
                partial_rels,
            );
            visit(&view, &mut worker_group.screen_scratch)
        }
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
pub(crate) fn lend_tree<'a, F>(
    lend: &'a FileLend<'a, '_, F>,
    empty_tree: &'a FileTree,
) -> &'a FileTree
where
    F: FactSource + ?Sized,
{
    match lend {
        FileLend::Lent { file: num_file, .. } => num_file.tree,
        FileLend::NotLent => empty_tree,
    }
}

/// Static per-group projection inputs shared between `contents` and `checks` passes.
pub(crate) struct GroupViewInputs<'a, S>
where
    S: Tables,
{
    /// Visited file ID.
    pub file_id: FileId,
    /// Visited repository path.
    pub path: ryo_language::SourcePath<'a>,
    /// File source bytes.
    pub source: FileBytes<'a>,
    /// Extracted lend completeness state.
    pub lend_state: LendState,
    /// Optional projected per-position words.
    pub position_words: Option<&'a [TextId]>,
    /// Prepared group.
    pub group: &'a PreparedGroup,
    /// Active field words slice.
    pub field_words: &'a [ryo_table::CellWord],
    /// Whether field words are fixed or per-file.
    pub vocab: FieldVocabulary,
    /// Lightweight store handle.
    pub reader_store: &'a S,
    /// Host tables by number.
    pub hosted: &'a FxHashMap<HostedNumber, Result<S::Table, FileRefusal>>,
    /// Active walk engine.
    pub walk: Option<&'a dyn WalkEngine>,
}
