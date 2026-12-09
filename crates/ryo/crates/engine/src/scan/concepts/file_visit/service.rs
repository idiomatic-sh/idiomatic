//! Owner preparation (`prepare_frozen_scan`) and worker opening (`open_worker_core`).

use super::types::{
    CatalogSnapshot, FrozenScan, FrozenScanState, GroupKey, GroupWorkerState, PreparedGroup,
    ScanScratchCore,
};
use crate::scan::concepts::answers::types::{AbsentWord, AnswerWords};
use crate::scan::concepts::crossing_origins::service::CrossingRegistry;
use crate::scan::concepts::file_inputs::types::{FileFactCache, WordSlice};
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_relations::service::fill_job_host_tables;
use crate::scan::concepts::file_relations::types::WordTranslationCache;
use crate::scan::concepts::outcomes::types::{BindingPlace, OpenCounters};
use crate::scan::constants::{
    EXECUTE_OPEN_HOST_TABLES, EXECUTE_OPEN_SEEDED, EXECUTE_OPEN_TREE, EXECUTE_SCAN_BIND,
    EXECUTE_SHARE,
};
use crate::scan::errors::BindingRefusal;
use crate::scan::types::{FileLanguage, HostSource, JobRules, ScanInputs};
use crate::screen::interface::Screen;
use crate::screen::types::{ScreenScratch, ScreenTarget};
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::FillCompleteness;
use ryo_operators::{RuleOrdinal, TextCarriage};
use ryo_plan::{BindingNumber, RuleCut, WorkerRule};
use ryo_programs::{Bind, BindLanguage, BindRequest};
use ryo_relations::{Catalog, Terms};
use ryo_symbols::{Intern as _, TextBytes};
use ryo_table::{CellWord, Count, ReservedWords, StoreFactory, Tables, WorkerShare};
use ryo_tree::{FileTree, KindBits, Locate};
use std::collections::{BTreeMap, BTreeSet};

/// Language vocabulary prepared for one target group during owner `share`.
struct TargetLanguageVocab<'p> {
    /// Binding language target.
    bind_lang: BindLanguage<'p>,
    /// Screen language target.
    screen_target: ScreenTarget<'p>,
    /// Reserved unknown-reason dictionary IDs in canonical order.
    reserved_ids: Vec<ryo_symbols::TextId>,
    /// Interned static kind words indexed by `KindBits`.
    kind_words: WordSlice,
    /// Interned fixed field words indexed by `FieldCode`.
    fixed_field_words: WordSlice,
    /// Per-kind text carriage flags.
    text_kinds: Vec<TextCarriage>,
}

/// Reserves unknown reasons and interns static kind/field vocabularies for one target language.
fn prepare_target_vocab<'p>(
    language: FileLanguage,
    languages: &'p [crate::scan::types::ScanLanguage<'p>],
    dict: &mut ryo_symbols::Dictionary,
) -> TargetLanguageVocab<'p> {
    let lang = match language {
        FileLanguage::Claimed(lang_num) => {
            languages.get(usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX))
        }
        FileLanguage::Unclaimed => None,
    };
    let Some(lang) = lang else {
        return TargetLanguageVocab {
            bind_lang: BindLanguage::Unclaimed,
            screen_target: ScreenTarget::Unclaimed,
            reserved_ids: Vec::new(),
            kind_words: WordSlice::default(),
            fixed_field_words: WordSlice::default(),
            text_kinds: Vec::new(),
        };
    };
    let walk = lang.connection.walk();
    let mut reserved_ids = Vec::new();
    for reason in walk.unknown_reasons() {
        let spelling: &str = reason.text.into();
        let id = dict.reserve(TextBytes::from(spelling.as_bytes()));
        reserved_ids.push(id);
    }
    let kind_ids: Vec<_> = lang
        .screen
        .kinds
        .iter()
        .map(|name| dict.intern(TextBytes::from(<&str>::from(*name).as_bytes())))
        .collect();
    let field_ids: Vec<_> = lang
        .screen
        .fields
        .iter()
        .map(|name| dict.intern(TextBytes::from(<&str>::from(*name).as_bytes())))
        .collect();
    let kind_count = usize::from(walk.kind_count());
    let text_kinds: Vec<TextCarriage> = (0_usize..kind_count)
        .map(|idx| walk.spells(KindBits::from(u16::try_from(idx).unwrap_or(u16::MAX))))
        .collect();
    TargetLanguageVocab {
        bind_lang: BindLanguage::Claimed(lang.linked),
        screen_target: ScreenTarget::Claimed(lang.screen),
        reserved_ids,
        kind_words: WordSlice::from_ids(kind_ids),
        fixed_field_words: WordSlice::from_ids(field_ids),
        text_kinds,
    }
}

/// Prepares one compatible `(load, target)` group: seeds its dictionary, reserves unknown reasons,
/// interns kind and fixed field words, binds admitted rules, prepares screens, and freezes.
fn prepare_group<B, Sc, I, H>(
    key: GroupKey,
    places: &[BindingPlace],
    inputs: &ScanInputs<'_, H>,
    bind: &B,
    screen: &Sc,
    instruments: &I,
) -> Option<PreparedGroup>
where
    B: Bind,
    Sc: Screen,
    I: Instruments,
{
    let bind_start = instruments.enter(EXECUTE_SCAN_BIND);
    let load = inputs.loads.get(usize::from(key.load))?;
    let mut dict = ryo_symbols::intern::service::seeded(ryo_programs::symbols(load.programs));
    let absent_id = ryo_programs::absent_word(load.programs);
    let absent = AbsentWord::Known(absent_id);
    let vocab = prepare_target_vocab(key.language, inputs.languages, &mut dict);

    let mut worker_rules = Vec::with_capacity(places.len());
    let mut place_to_binding = FxHashMap::default();
    let mut admitted_rules: Vec<RuleOrdinal> = Vec::new();
    let mut seen_rules = BTreeSet::new();
    for (dense_idx, &place) in places.iter().enumerate() {
        let binding_num = BindingNumber(Count::from(dense_idx));
        let _old = place_to_binding.insert(place, binding_num);
        if let Some(binding) = inputs.bindings.get(usize::from(place.0)) {
            if seen_rules.insert(binding.rule) {
                admitted_rules.push(binding.rule);
            }
            worker_rules.push(WorkerRule {
                rule: binding.rule,
                given: binding.given.to_vec(),
                binding: binding_num,
                slice: binding.slice,
            });
        }
    }

    let bound = bind.bind(
        load.programs,
        BindRequest {
            language: vocab.bind_lang,
            bindings: &worker_rules,
            kind_words: vocab.kind_words.as_slice(),
        },
        &mut dict,
    );

    let screens = screen.prepare_screens(
        load.programs,
        load.requirements,
        &bound,
        &admitted_rules,
        vocab.screen_target,
        &mut dict,
    );

    let mut refusals = FxHashMap::default();
    let mut cut_places = FxHashSet::default();
    let mut crossings = CrossingRegistry::default();
    let mut requirement_bindings = 0_usize;
    for &place in places {
        if let Some(&binding_num) = place_to_binding.get(&place) {
            match ryo_programs::reads(&bound, binding_num) {
                Ok(_) => {
                    requirement_bindings += 1_usize;
                    if matches!(
                        ryo_programs::bound_cut(&bound, binding_num),
                        RuleCut::Split(_)
                    ) {
                        let _inserted = cut_places.insert(place);
                    }
                    crossings.register_binding(&bound, binding_num);
                }
                Err(rule_refusal) => {
                    let _old =
                        refusals.insert(place, BindingRefusal::from(rule_refusal.to_string()));
                }
            }
        }
    }
    let requirement_programs = screens.requirement_programs();
    let frozen_dict = ryo_symbols::intern::service::freeze(dict);
    instruments.leave(bind_start, &[]);
    Some(PreparedGroup {
        bound,
        screens,
        dictionary: frozen_dict,
        absent,
        reserved_ids: vocab.reserved_ids.into_boxed_slice(),
        kind_words: vocab.kind_words,
        fixed_field_words: vocab.fixed_field_words,
        text_kinds: vocab.text_kinds.into_boxed_slice(),
        place_to_binding,
        refusals,
        cut_places,
        crossings,
        requirement_bindings: Count::from(requirement_bindings),
        requirement_programs,
    })
}

/// Runs owner-side call preparation across all `inputs.targets`, partitioned by load.
pub(crate) fn prepare_frozen_scan<'p, H, B, Sc, Cat, I>(
    inputs: ScanInputs<'p, H>,
    bind: &B,
    screen: &Sc,
    catalog: &Cat,
    instruments: &I,
) -> FrozenScan<'p, H>
where
    B: Bind,
    Sc: Screen,
    Cat: Catalog,
    I: Instruments,
{
    let share_start = instruments.enter(EXECUTE_SHARE);
    let snapshot = CatalogSnapshot::capture(catalog);
    let mut groups: BTreeMap<GroupKey, PreparedGroup> = BTreeMap::new();
    let mut cut_bindings: FxHashSet<BindingPlace> = FxHashSet::default();
    let mut total_bindings = 0_usize;
    let mut total_programs = 0_usize;

    for target in inputs.targets {
        let mut by_load: BTreeMap<Count, Vec<BindingPlace>> = BTreeMap::new();
        for &place in target.bindings {
            let idx = usize::from(place.0);
            if let Some(binding) = inputs.bindings.get(idx) {
                by_load.entry(binding.load).or_default().push(place);
            }
        }
        for (load, places) in by_load {
            let key = GroupKey {
                load,
                language: target.language,
            };
            if let Some(group) = prepare_group(key, &places, &inputs, bind, screen, instruments) {
                total_bindings += usize::from(group.requirement_bindings);
                total_programs += usize::from(group.requirement_programs);
                cut_bindings.extend(group.cut_places.iter().copied());
                let _old = groups.insert(key, group);
            }
        }
    }

    instruments.leave(share_start, &[]);
    FrozenScan::from_state(FrozenScanState {
        bindings: inputs.bindings,
        languages: inputs.languages,
        paths: inputs.paths,
        hosted: inputs.hosted,
        catalog: snapshot,
        groups,
        cut_bindings,
        open_counters: OpenCounters {
            requirement_bindings: Count::from(total_bindings),
            requirement_programs: Count::from(total_programs),
        },
    })
}

/// Builds the [`ReservedWords`] map for a prepared group from `Terms` and reserved unknown reasons.
fn build_reserved_words<T>(
    terms: &T,
    group: &PreparedGroup,
    dict: &mut ryo_symbols::Dictionary,
) -> ReservedWords
where
    T: Terms,
{
    let absent_cell = match group.absent {
        AbsentWord::Known(id) => CellWord::from(u64::from(u32::from(id))),
        AbsentWord::Missing => CellWord::from(0_u64),
    };
    let mut reserved = ryo_table::table::service::reserved_words(absent_cell);
    ryo_table::table::service::reserve(
        &mut reserved,
        CellWord::from(u64::from(u32::from(ryo_relations::NO_SYMBOL))),
        absent_cell,
    );
    for declared in terms.declared_terms() {
        let run_id = dict.intern(TextBytes::from(<&str>::from(declared.text).as_bytes()));
        ryo_table::table::service::reserve(
            &mut reserved,
            CellWord::from(u64::from(u32::from(declared.symbol))),
            CellWord::from(u64::from(u32::from(run_id))),
        );
    }
    for (idx, &run_id) in group.reserved_ids.iter().enumerate() {
        let reason = ryo_relations::UnknownReason::from(u8::try_from(idx).unwrap_or(u8::MAX));
        let sym = terms.unknown_symbol(reason);
        ryo_table::table::service::reserve(
            &mut reserved,
            CellWord::from(u64::from(u32::from(sym))),
            CellWord::from(u64::from(u32::from(run_id))),
        );
    }
    reserved
}

/// Opens a worker's [`ScanScratchCore`]: clones the locator, seeds group dictionaries and buffers,
/// and fills only the [`HostSource`] tables referenced by `rules`.
pub(crate) fn open_worker_core<'s, 'p, S, F, L, H, T, I>(
    shared: &'s FrozenScan<'p, H>,
    share: WorkerShare,
    rules: JobRules<'s>,
    stores: &F,
    locate: &L,
    terms: &T,
    instruments: &I,
) -> ScanScratchCore<'s, S, L, H>
where
    'p: 's,
    S: Tables,
    F: StoreFactory<Store = S>,
    L: Locate + Clone,
    H: HostTables,
    T: Terms,
    I: Instruments,
{
    let seed_start = instruments.enter(EXECUTE_OPEN_SEEDED);
    let mut groups: BTreeMap<GroupKey, GroupWorkerState<S>> = BTreeMap::new();
    let rel_count = Count::from(shared.state().catalog.all.len());
    for (&key, group) in &shared.state().groups {
        let buffers = ryo_operators::run::service::open(stores, share);
        let mut dictionary = ryo_symbols::intern::service::seeded(&group.dictionary);
        let reserved = build_reserved_words(terms, group, &mut dictionary);
        let _old = groups.insert(
            key,
            GroupWorkerState {
                buffers,
                dictionary,
                fact_cache: FileFactCache::new(rel_count, FillCompleteness::Complete),
                file_word_cache: WordTranslationCache::default(),
                named_word_cache: WordTranslationCache::default(),
                reserved,
                answer_words: AnswerWords::new(),
                screen_scratch: ScreenScratch::default(),
            },
        );
    }
    instruments.leave(seed_start, &[]);

    let host_start = instruments.enter(EXECUTE_OPEN_HOST_TABLES);
    let mut host_buffers = ryo_operators::run::service::open(stores, share);
    let mut host_sources: Vec<HostSource> = Vec::new();
    for &place in rules.0 {
        let idx = usize::from(place.0);
        if let Some(binding) = shared.state().bindings.get(idx) {
            host_sources.extend(binding.hosted.iter().copied());
        }
    }
    let mut host_dict =
        ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default());
    let host_tables = fill_job_host_tables(
        &host_sources,
        shared.state().hosted,
        &mut host_buffers,
        &mut host_dict,
    );
    let mut host_by_number = FxHashMap::default();
    for (&src, res) in &host_tables {
        let _old = host_by_number.insert(src.table, res.clone());
    }
    instruments.leave(host_start, &[]);

    let tree_start = instruments.enter(EXECUTE_OPEN_TREE);
    let reader_store = stores.worker(share);
    let empty_tree = FileTree::default();
    let visit_tree = FileTree::default();
    instruments.leave(tree_start, &[]);

    ScanScratchCore {
        shared,
        locator: locate.clone(),
        reader_store,
        host_buffers,
        host_tables,
        host_by_number,
        groups,
        empty_tree,
        visit_tree,
        visit_symbols: ryo_language::Symbols::default(),
        file_field_words: WordSlice::default(),
        position_words: Vec::new(),
        common_demands: FxHashMap::default(),
        last_distinct_pairs: Count::from(0_usize),
        last_literal_positions: Count::from(0_usize),
        open_counters: shared.state().open_counters,
    }
}
