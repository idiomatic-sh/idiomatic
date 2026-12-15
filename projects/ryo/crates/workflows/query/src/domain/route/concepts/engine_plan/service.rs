//! Pure domain helpers building language metadata, rule packs, slot plans, and weighted shards.

use super::types::{
    NotesRequirement, OwnedLanguageConfig, OwnedRulePack, OwnedScanTarget, PreparedLanguage,
    RouteFileLength, RoutedShards, SelectedRuleFiles, SlotExecutionPlan,
};
use crate::domain::admit::service::parameter_value_to_constant;
use crate::domain::admit::types::{
    AdmittedRuleSpec, HostRelation, QueryApplicability, ResolvedSourceLanguage,
};
use crate::domain::route::service::{build_request_hosts, file_weight, pack_shards};
use crate::domain::route::types::{BindingCount, FileIndex, RouteFile, Shard, ShardBudget};
use rustc_hash::FxHashMap;
use ryo_engine::{
    Availability, BindingLayout, BindingPlace, ClosedRule, EnabledRule, FileLanguage, HostSource,
    Numbering, Offered, ProjectReach, RelationOffer, RequestPlace, RowKeeping, ScanBinding,
    ScanCounters, ScreenLanguage, SelectionNumber, SyntaxGate,
};
use ryo_language::{
    Coverage, FilePath, LanguageConnection, LanguageNumber, Recognition, SourcePath,
};
use ryo_operators::{RuleOrdinal, StepScope};
use ryo_plan::{
    lower::types::{BindingSlice, ContextObservation, DeclaredShape},
    partition::types::RuleCut,
};
use ryo_programs::{
    LayoutUse, LinkedLanguage, Parameter, Programs, RelationSupply, Supply,
    admission as program_admission, coverage as program_coverage, hosted as program_hosted,
    program_cut,
};
use ryo_relations::{
    CatalogService, DescriptionService,
    catalog::interface::Catalog as _,
    catalog::types::Class,
    cells::types::FileId,
    description::interface::Description as _,
    description::types::{FieldWord, FixedName, KindVocabulary, KindWord, RelationName},
};
use ryo_ryoql::syntax::service::{modules as query_modules, root as query_root};
use ryo_ryoql::{QueryText, RuleText};
use ryo_table::table::{types::{ColumnName, Count}, schema::Shape};
use ryo_tree::tree_read::types::Presence;
use std::collections::{BTreeMap, BTreeSet};

/// Builds prepared language metadata from linked [`LanguageConnection`]s.
#[must_use = "pass prepared languages into key derivation and scan setup"]
pub fn prepare_languages(
    connections: &[LanguageConnection<impl instrumentation::Instruments>],
) -> Vec<PreparedLanguage> {
    let mut prepared = Vec::with_capacity(connections.len());
    for connection in connections {
        let walk = connection.walk();
        let vocab = walk.vocabulary();
        let kinds_vocab = KindVocabulary {
            language: connection.name().clone(),
            kinds: vocab
                .kinds
                .0
                .iter()
                .map(|word| KindWord::from(<&str>::from(*word).to_owned()))
                .collect(),
            fields: vocab
                .fields
                .0
                .iter()
                .map(|word| FieldWord::from(<&str>::from(*word).to_owned()))
                .collect(),
            fixed: vocab
                .fixed
                .0
                .iter()
                .map(|word| FixedName::from(<&str>::from(*word).to_owned()))
                .collect(),
        };
        let projections = walk.projections();
        let project = connection.project();
        let mut supplies = Vec::new();
        let mut offers = Vec::new();
        for &relation in CatalogService.all() {
            let coverage = walk.coverage(relation);
            let is_engine = DescriptionService.class_of(relation) == Class::Engine;
            let supply = if projections.contains(&relation) {
                Supply::Tree
            } else if is_engine {
                Supply::Filled
            } else {
                match coverage {
                    Coverage::Answers => Supply::Filled,
                    Coverage::Absent(_) | Coverage::Elsewhere => Supply::Unavailable,
                }
            };
            supplies.push(RelationSupply { relation, supply });
            let availability = if is_engine {
                Availability::Available
            } else {
                match coverage {
                    Coverage::Answers => Availability::Available,
                    Coverage::Elsewhere => match project.coverage(relation) {
                        Coverage::Answers => Availability::Available,
                        Coverage::Absent(_) | Coverage::Elsewhere => Availability::Unavailable,
                    },
                    Coverage::Absent(_) => Availability::Unavailable,
                }
            };
            offers.push(RelationOffer {
                relation,
                offered: Offered {
                    numbered: Numbering::Numbered,
                    expands: walk.includes_expansions(relation),
                    available: availability,
                    absent: Presence::Absent,
                },
            });
        }
        let declares: Vec<DeclaredShape> = walk
            .named_declarations()
            .iter()
            .map(|decl| DeclaredShape {
                name: RelationName::from(<&str>::from(decl.name).to_owned()),
                shape: Shape::from(
                    decl.columns
                        .iter()
                        .map(|col| ryo_table::table::types::ShapeColumn {
                            name: ColumnName::from(<&str>::from(col.name).to_owned()),
                            kind: col.kind,
                        })
                        .collect::<Vec<_>>(),
                ),
            })
            .collect();
        let config_str: &str = walk.configuration_identity().into();
        prepared.push(PreparedLanguage {
            name: connection.name().clone(),
            build: connection.build().clone(),
            config: OwnedLanguageConfig(Box::from(config_str)),
            linked: LinkedLanguage {
                vocabulary: kinds_vocab,
                supplies,
                declares,
            },
            kinds: vocab.kinds.0.clone(),
            fields: vocab.fields.0.clone(),
            offers,
        });
    }
    prepared
}

/// Recognizes which linked language claims `path` under `source_language`.
#[must_use = "attach the recognized FileLanguage to ScanFile"]
pub fn file_language_for(
    path: SourcePath<'_>,
    source_language: ResolvedSourceLanguage,
    connections: &[LanguageConnection<impl instrumentation::Instruments>],
) -> FileLanguage {
    match source_language {
        ResolvedSourceLanguage::Fixed(number) => FileLanguage::Claimed(number),
        ResolvedSourceLanguage::Recognized => {
            for (idx, connection) in connections.iter().enumerate() {
                if connection.walk().recognizes(path) == Recognition::Reads {
                    let raw = u32::try_from(idx).unwrap_or(u32::MAX);
                    return FileLanguage::Claimed(LanguageNumber::from(raw));
                }
            }
            FileLanguage::Unclaimed
        }
    }
}

/// Groups one slot's admitted rules by shared [`ryo_ryoql::QueryModuleCatalog`] into owned packs.
#[must_use = "borrow the returned packs into LoadGroup"]
pub fn build_rule_packs(
    specs: &[AdmittedRuleSpec],
    observations: &[Vec<ContextObservation>],
) -> Vec<OwnedRulePack> {
    let mut packs: Vec<OwnedRulePack> = Vec::new();
    for (rule_idx, spec) in specs.iter().enumerate() {
        let catalog = query_modules(&spec.query).clone();
        let root_text: &str = query_root(&spec.query).into();
        let rule_text = RuleText::Written(QueryText::from(root_text.to_owned()));
        let params: Vec<Parameter> = spec
            .parameters
            .iter()
            .map(|(name, value)| Parameter {
                name: name.clone(),
                value: parameter_value_to_constant(value),
            })
            .collect();
        let obs = observations.get(rule_idx).cloned().unwrap_or_default();
        let ordinal = RuleOrdinal::from(u32::try_from(rule_idx).unwrap_or(u32::MAX));

        if let Some(pack) = packs
            .iter_mut()
            .find(|existing| existing.modules == catalog)
        {
            pack.ids.push(spec.id.clone());
            pack.texts.push(rule_text);
            pack.params.push(params);
            pack.observes.push(obs);
            pack.ordinals.push(ordinal);
        } else {
            packs.push(OwnedRulePack {
                modules: catalog,
                ids: vec![spec.id.clone()],
                texts: vec![rule_text],
                params: vec![params],
                observes: vec![obs],
                ordinals: vec![ordinal],
            });
        }
    }
    packs
}

/// Collects rule ordinals whose lowered plan proved per-file project slicing (`LayoutUse::Proved`)
/// and whose ordinary cut would otherwise require cross-file evaluation.
#[must_use = "pass slice candidate ordinals into CrossFile::project_population"]
pub fn slice_candidate_ordinals(rule_count: Count, programs: &Programs) -> Vec<RuleOrdinal> {
    let rules_len = usize::from(rule_count);
    let mut candidates = Vec::new();
    for idx in 0_usize..rules_len {
        let ordinal = RuleOrdinal::from(u32::try_from(idx).unwrap_or(u32::MAX));
        let ordinary_cov = program_coverage(programs, ordinal, BindingSlice::Ordinary);
        let needs_cross_file = ordinary_cov.emit == StepScope::CrossFile
            || !matches!(program_cut(programs, ordinal), RuleCut::FileLocal);
        if needs_cross_file
            && program_admission(programs, ordinal).layout == LayoutUse::Proved
            && program_coverage(programs, ordinal, BindingSlice::FileSlice).emit
                == StepScope::PerFile
        {
            candidates.push(ordinal);
        }
    }
    candidates
}

/// Builds host tables, scan bindings, and cross-file schedule for one admitted slot using
/// [`RowKeeping::OnePerKey`].
#[must_use = "use the slot execution plan for scan and cross-file phases"]
pub fn build_slot_plan(
    canonical_paths: &[FilePath],
    hosted: Vec<HostRelation>,
    rule_count: Count,
    programs: &Programs,
    project_reach: &[ProjectReach],
) -> SlotExecutionPlan {
    build_slot_plan_with_keeping(
        canonical_paths,
        hosted,
        rule_count,
        programs,
        project_reach,
        RowKeeping::OnePerKey,
    )
}

/// Builds host tables, scan bindings, and cross-file schedule for one admitted slot with explicit
/// [`RowKeeping`] policy (`OnePerKey` for lint findings, `EveryRow` for tabular rows).
#[must_use = "use the slot execution plan for scan and cross-file phases"]
pub(crate) fn build_slot_plan_with_keeping(
    canonical_paths: &[FilePath],
    hosted: Vec<HostRelation>,
    rule_count: Count,
    programs: &Programs,
    project_reach: &[ProjectReach],
    rows: RowKeeping,
) -> SlotExecutionPlan {
    let rules_len = usize::from(rule_count);
    let mut path_index: BTreeMap<FilePath, FileId> = BTreeMap::new();
    for (idx, path) in canonical_paths.iter().enumerate() {
        let id = FileId::from(u32::try_from(idx).unwrap_or(u32::MAX));
        let _prev = path_index.insert(path.clone(), id);
    }
    let hosts = [build_request_hosts(hosted, path_index)];

    let mut scan_bindings = Vec::with_capacity(rules_len);
    let mut all_places = Vec::with_capacity(rules_len);
    let mut closed_rules = Vec::new();
    let mut rule_ordinals = Vec::with_capacity(rules_len);

    for idx in 0_usize..rules_len {
        let ordinal = RuleOrdinal::from(u32::try_from(idx).unwrap_or(u32::MAX));
        rule_ordinals.push(ordinal);
        let place = BindingPlace(Count::from(idx));
        all_places.push(place);
        let hosted_refs: Box<[HostSource]> = program_hosted(programs, ordinal)
            .iter()
            .map(|&table| HostSource {
                supplier: Count::from(0_usize),
                table,
            })
            .collect();
        let ordinary_cov = program_coverage(programs, ordinal, BindingSlice::Ordinary);
        let needs_cross_file = ordinary_cov.emit == StepScope::CrossFile
            || !matches!(program_cut(programs, ordinal), RuleCut::FileLocal);
        let reach = project_reach
            .get(idx)
            .copied()
            .unwrap_or(ProjectReach::WholeProject);
        let use_file_slice = needs_cross_file
            && reach == ProjectReach::PerFile
            && program_admission(programs, ordinal).layout == LayoutUse::Proved
            && program_coverage(programs, ordinal, BindingSlice::FileSlice).emit
                == StepScope::PerFile;
        let (slice, layout) = if use_file_slice {
            (
                BindingSlice::FileSlice,
                BindingLayout::Selected(Count::from(0_usize)),
            )
        } else {
            (BindingSlice::Ordinary, BindingLayout::NoneNeeded)
        };
        scan_bindings.push(ScanBinding {
            load: Count::from(0_usize),
            rule: ordinal,
            slice,
            hosted: hosted_refs,
            layout,
            given: Box::new([]),
        });
        if needs_cross_file && !use_file_slice {
            closed_rules.push(ClosedRule {
                binding: place,
                rule: ordinal,
                rows,
            });
        }
    }

    SlotExecutionPlan {
        hosts,
        scan_bindings,
        all_places,
        closed_rules,
        rule_ordinals,
    }
}

/// Routing policy parameters for [`build_routed_shards_with_keeping`].
pub(crate) struct RoutingPolicy<'a> {
    /// Target shard count budget.
    pub shard_budget: ShardBudget,
    /// Per-rule row keeping policy.
    pub rows: RowKeeping,
    /// Per-rule [`RequestPlace`] assignments for cross-file requests.
    pub rule_requests: &'a [RequestPlace],
}

/// Computes interned per-file enabled-rule selections and packs files into deterministic weighted
/// worker shards using [`RowKeeping::OnePerKey`].
///
/// Project-only rules (`RuleCut::ProjectOnly`) that remain on `BindingSlice::Ordinary` are
/// evaluated in the cross-file phase and omitted from per-file selections.
#[must_use = "dispatch the routed shards to the worker scheduler"]
pub fn build_routed_shards(
    file_lengths: &[RouteFileLength],
    specs: &[AdmittedRuleSpec],
    selected_per_rule: &[SelectedRuleFiles],
    programs: &Programs,
    scan_bindings: &[ScanBinding],
    shard_budget: ShardBudget,
) -> RoutedShards {
    build_routed_shards_with_keeping(
        file_lengths,
        specs,
        selected_per_rule,
        programs,
        scan_bindings,
        &RoutingPolicy {
            shard_budget,
            rows: RowKeeping::OnePerKey,
            rule_requests: &[],
        },
    )
}

/// Computes interned per-file enabled-rule selections and packs files into deterministic weighted
/// worker shards with explicit [`RoutingPolicy`].
#[must_use = "dispatch the routed shards to the worker scheduler"]
pub(crate) fn build_routed_shards_with_keeping(
    file_lengths: &[RouteFileLength],
    specs: &[AdmittedRuleSpec],
    selected_per_rule: &[SelectedRuleFiles],
    programs: &Programs,
    scan_bindings: &[ScanBinding],
    policy: &RoutingPolicy<'_>,
) -> RoutedShards {
    let file_count = file_lengths.len();
    let mut route_files = Vec::with_capacity(file_count);
    let mut selections: Vec<Vec<EnabledRule>> = Vec::new();
    let mut selection_index: FxHashMap<Vec<EnabledRule>, SelectionNumber> = FxHashMap::default();
    let mut selection_per_file: Vec<SelectionNumber> = Vec::with_capacity(file_count);

    for (file_idx, length) in file_lengths.iter().enumerate() {
        let file_key = FileIndex::from(file_idx);
        let mut enabled = Vec::new();
        for (rule_idx, selected) in selected_per_rule.iter().enumerate() {
            let ordinal = RuleOrdinal::from(u32::try_from(rule_idx).unwrap_or(u32::MAX));
            let is_file_sliced = scan_bindings
                .get(rule_idx)
                .is_some_and(|binding| binding.slice == BindingSlice::FileSlice);
            if !is_file_sliced && matches!(program_cut(programs, ordinal), RuleCut::ProjectOnly) {
                continue;
            }
            if selected.files.contains(&file_key) {
                let gate = match specs.get(rule_idx).map(|spec| spec.applicability) {
                    Some(QueryApplicability::AcceptedSyntax) => SyntaxGate::AcceptedOnly,
                    Some(QueryApplicability::Always) | None => SyntaxGate::AnySyntax,
                };
                enabled.push(EnabledRule {
                    binding: BindingPlace(Count::from(rule_idx)),
                    syntax: gate,
                    rows: policy.rows,
                    request: policy
                        .rule_requests
                        .get(rule_idx)
                        .copied()
                        .unwrap_or_else(|| RequestPlace::from(0_u32)),
                });
            }
        }
        route_files.push(RouteFile {
            index: file_key,
            length: length.0,
            distinct_bindings: BindingCount::from(enabled.len()),
        });
        let sel_num = if let Some(&existing) = selection_index.get(&enabled) {
            existing
        } else {
            let next = SelectionNumber::from(u32::try_from(selections.len()).unwrap_or(u32::MAX));
            let _old = selection_index.insert(enabled.clone(), next);
            selections.push(enabled);
            next
        };
        selection_per_file.push(sel_num);
    }

    let mut shards = pack_shards(&route_files, policy.shard_budget);
    stagger_shards(&mut shards, &route_files);
    RoutedShards {
        selections,
        selection_per_file,
        shards,
    }
}

/// Phase-shifts multi-worker shards using a deterministic Van der Corput bit-reversed prefix
/// rotation and strided shard interleaving so initial workers do not open the `W` largest files
/// in the repository at the same instant while keeping the heaviest shards in early waves.
fn stagger_shards(shards: &mut Vec<Shard>, route_files: &[RouteFile]) {
    const PHASE_SLOTS: [u128; 8] = [0, 4, 2, 6, 1, 5, 3, 7];
    const STRIDE: usize = 8_usize;

    let shard_count = shards.len();
    if shard_count <= 1_usize {
        return;
    }
    for (shard_idx, shard) in shards.iter_mut().enumerate() {
        if shard.files.len() < 4_usize {
            continue;
        }
        let phase = PHASE_SLOTS
            .get(shard_idx % PHASE_SLOTS.len())
            .copied()
            .unwrap_or(0_u128);
        if phase == 0_u128 {
            continue;
        }
        let max_prefix_weight = u128::from(shard.total_weight.0).saturating_mul(2_u128) / 3_u128;
        let target_weight = max_prefix_weight.saturating_mul(phase) / 8_u128;
        if target_weight == 0_u128 {
            continue;
        }
        let max_prefix_files = shard.files.len().saturating_sub(1_usize);
        let mut prefix_files = 0_usize;
        let mut acc_weight = 0_u128;
        for &file_idx in shard.files.iter().rev() {
            if prefix_files >= max_prefix_files {
                break;
            }
            let w = route_files
                .get(usize::from(file_idx))
                .map_or(1_u64, |rf| file_weight(rf.length, rf.distinct_bindings).0);
            let next_weight = acc_weight.saturating_add(u128::from(w));
            if next_weight > target_weight {
                break;
            }
            acc_weight = next_weight;
            prefix_files = prefix_files.saturating_add(1_usize);
        }
        if prefix_files > 0_usize {
            shard.files.rotate_right(prefix_files);
        }
    }
    if shard_count > STRIDE {
        let mut slots: Vec<Option<Shard>> = shards.drain(..).map(Some).collect();
        for offset in 0..STRIDE {
            let mut idx = offset;
            while idx < shard_count {
                if let Some(shard) = slots.get_mut(idx).and_then(Option::take) {
                    shards.push(shard);
                }
                idx = idx.saturating_add(STRIDE);
            }
        }
    }
}

/// Builds per-language [`ScreenLanguage`] views for `Scan::share`.
#[must_use = "pass screen languages into ScanInputs"]
pub fn build_screen_languages<'a>(
    connections: &'a [LanguageConnection<impl instrumentation::Instruments>],
    prepared_languages: &'a [PreparedLanguage],
) -> Vec<ScreenLanguage<'a>> {
    connections
        .iter()
        .zip(prepared_languages.iter())
        .enumerate()
        .map(|(idx, (conn, prep))| ScreenLanguage {
            language: LanguageNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)),
            kinds: prep.kinds.as_slice(),
            fields: prep.fields.as_slice(),
            words: conn.walk().source_words(),
            relations: prep.offers.as_slice(),
        })
        .collect()
}

/// Distinct `(language, selection)` pair used to deduplicate per-language binding unions.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct LanguageSelection {
    /// File's recognized language.
    language: FileLanguage,
    /// File's interned enabled-rule selection ordinal.
    selection: SelectionNumber,
}

/// Builds per-language [`OwnedScanTarget`] entries in deterministic order, binding ONLY the
/// sorted, deduplicated union of [`BindingPlace`]s actually enabled on at least one file of each
/// present [`FileLanguage`].
///
/// When `notes` is [`NotesRequirement::Wanted`], present languages with zero enabled rules are
/// still emitted with an empty binding slice so project notes can be collected without binding
/// unused rules.
#[must_use = "pass borrowed ScanTarget slices into ScanInputs"]
pub fn build_scan_targets(
    present_languages: &[FileLanguage],
    selection_per_file: &[SelectionNumber],
    selections: &[Vec<EnabledRule>],
    notes: NotesRequirement,
) -> Vec<OwnedScanTarget> {
    debug_assert_eq!(
        present_languages.len(),
        selection_per_file.len(),
        "present_languages and selection_per_file must align 1-to-1 per file"
    );
    let mut seen: rustc_hash::FxHashSet<LanguageSelection> = rustc_hash::FxHashSet::default();
    let mut by_lang: BTreeMap<FileLanguage, BTreeSet<BindingPlace>> = BTreeMap::new();
    for (&language, &selection) in present_languages.iter().zip(selection_per_file.iter()) {
        if notes == NotesRequirement::Wanted {
            let _entry = by_lang.entry(language).or_default();
        }
        if !seen.insert(LanguageSelection {
            language,
            selection,
        }) {
            continue;
        }
        let sel_idx = usize::try_from(u32::from(selection)).unwrap_or(usize::MAX);
        debug_assert!(
            sel_idx < selections.len(),
            "selection ordinal {sel_idx} out of range for {} selections",
            selections.len()
        );
        if let Some(enabled) = selections.get(sel_idx)
            && !enabled.is_empty()
        {
            let places = by_lang.entry(language).or_default();
            for rule in enabled {
                let _inserted = places.insert(rule.binding);
            }
        }
    }
    by_lang
        .into_iter()
        .map(|(language, places)| OwnedScanTarget {
            language,
            bindings: places.into_iter().collect(),
        })
        .collect()
}

/// Accumulates one file's [`ScanCounters`] into a shard total.
pub fn accumulate_scan_counters(total: &mut ScanCounters, delta: ScanCounters) {
    total.files_lent =
        Count::from(usize::from(total.files_lent).saturating_add(usize::from(delta.files_lent)));
    total.skipped = (u64::from(total.skipped).saturating_add(u64::from(delta.skipped))).into();
    total.certified =
        (u64::from(total.certified).saturating_add(u64::from(delta.certified))).into();
    total.evaluated =
        (u64::from(total.evaluated).saturating_add(u64::from(delta.evaluated))).into();
    total.productive =
        (u64::from(total.productive).saturating_add(u64::from(delta.productive))).into();
    total.empty = (u64::from(total.empty).saturating_add(u64::from(delta.empty))).into();
    total.refused = (u64::from(total.refused).saturating_add(u64::from(delta.refused))).into();
    total.step_runs =
        (u64::from(total.step_runs).saturating_add(u64::from(delta.step_runs))).into();
    total.nodes_made =
        (u64::from(total.nodes_made).saturating_add(u64::from(delta.nodes_made))).into();
    total.distinct_pairs = Count::from(
        usize::from(total.distinct_pairs).saturating_add(usize::from(delta.distinct_pairs)),
    );
    total.literal_positions = Count::from(
        usize::from(total.literal_positions).saturating_add(usize::from(delta.literal_positions)),
    );
    total.visit_projects = Count::from(
        usize::from(total.visit_projects).saturating_add(usize::from(delta.visit_projects)),
    );
}

/// Assign selected files to executable scan shards.
pub(crate) struct ShardPlanner<I> {
    /// Measurement adapter bound by the use case.
    instruments: I,
}

impl<I> ShardPlanner<I>
where
    I: instrumentation::Instruments,
{
    /// Bind this owner to the caller's measurement adapter.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Assign selected files to executable scan shards.
    pub(crate) fn build_routed_shards_with_keeping(
        &self,
        file_lengths: &[RouteFileLength],
        specs: &[AdmittedRuleSpec],
        selected_per_rule: &[SelectedRuleFiles],
        programs: &Programs,
        scan_bindings: &[ScanBinding],
        policy: &RoutingPolicy<'_>,
    ) -> RoutedShards {
        self.instruments
            .measure(crate::domain::route::types::RoutePoint::Plan.into(), || {
                build_routed_shards_with_keeping(
                    file_lengths,
                    specs,
                    selected_per_rule,
                    programs,
                    scan_bindings,
                    policy,
                )
            })
    }
}
