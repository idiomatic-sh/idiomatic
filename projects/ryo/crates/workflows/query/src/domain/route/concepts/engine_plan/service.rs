//! Pure domain service building language metadata, rule packs, slot plans, and weighted shards.
use super::interface::{EnginePlanServicePort, LanguagePlanServicePort};
use super::types::EnabledRuleSelection;
use super::types::OwnedRulePacks;
use super::types::OwnedScanTargets;
use super::types::PreparedLanguages;
use super::types::ScreenLanguages;
use super::types::SliceCandidateOrdinals;
use super::types::{
    NotesRequirement, OwnedLanguageConfig, OwnedRulePack, OwnedScanTarget, PreparedLanguage,
    RouteFileLength, RoutedShards, RoutingPolicy, SelectedRuleFiles, SlotExecutionPlan,
};
use crate::domain::admit::interface::AdmitServicePort;
use crate::domain::admit::types::RuleObservations;
use crate::domain::admit::types::{AdmittedRuleSpec, QueryApplicability, ResolvedSourceLanguage};
use crate::domain::route::interface::RouteServicePort;
use crate::domain::route::types::{BindingCount, FileIndex, RouteFile, RoutePoint, Shard};
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_engine::answers::types::RowKeeping;
use ryo_engine::cross_file::types::{ClosedRule, ProjectReach};
use ryo_engine::scan::types::{
    BindingLayout, BindingPlace, EnabledRule, FileLanguage, HostSource, RequestPlace, ScanBinding,
    ScanCounters, SelectionNumber, SyntaxGate,
};
use ryo_engine::screen::types::{Availability, Numbering, Offered, RelationOffer, ScreenLanguage};
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_language::connection::types::{Coverage, Recognition};
use ryo_language::project::concepts::linked::interface::LinkedServicePort as _;
use ryo_operators::prepare::types::{RuleOrdinal, StepScope};
use ryo_plan::lower::types::{BindingSlice, DeclaredShape};
use ryo_plan::partition::types::RuleCut;
use ryo_programs::load::types::{
    LayoutUse, LinkedLanguage, Parameter, ProgramAdmissionView, ProgramCoverageView,
    ProgramCutView, ProgramHostedView, Programs, RelationSupply, Supply,
};
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::Class;
use ryo_relations::description::interface::DescriptionServicePort;
use ryo_relations::description::types::{
    FieldWord, FixedName, KindVocabulary, KindWord, RelationName,
};
use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::query_tokens::types::{QueryText, QueryView};
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleCatalog;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{ColumnName, Count, ShapeColumn};
use ryo_tree::tree_read::types::Presence;
use std::collections::{BTreeMap, BTreeSet};

/// Distinct `(language, selection)` pair used to deduplicate per-language binding unions.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct LanguageSelection {
    /// File's recognized language.
    language: FileLanguage,
    /// File's interned enabled-rule selection ordinal.
    selection: SelectionNumber,
}

/// Pure engine-plan preparation and shard-routing service.
#[derive(Clone, Debug)]
pub(super) struct EnginePlanService<PlanPolicy, I> {
    /// Plan policy.
    policy: PlanPolicy,
    /// Measurement adapter bound by the composing root.
    instruments: I,
}
/// Relation metadata.
pub(super) struct RelationMetadata<C, D> {
    /// Relation catalog for static relation metadata.
    catalog: C,
    /// Relation description metadata distinguishing engine vs language relations.
    description: D,
}
/// Request policy.
pub(super) struct RequestPolicy<A, R> {
    /// Request admission service converting typed parameters to kernel constants.
    admit: A,
    /// Routing service providing file weights and bin packing.
    route: R,
}
/// Plan policy.
pub(super) struct PlanPolicy<RelationMetadata, RequestPolicy> {
    /// Relation metadata.
    relations: RelationMetadata,
    /// Request policy.
    requests: RequestPolicy,
}

impl<C, D, A, R, I> EnginePlanService<PlanPolicy<RelationMetadata<C, D>, RequestPolicy<A, R>>, I>
where
    C: CatalogServicePort,
    D: DescriptionServicePort,
    A: AdmitServicePort,
    R: RouteServicePort,
    I: Instruments,
{
    /// Bind catalog, description, admission, routing, and measurement collaborators.
    pub(super) const fn new(
        catalog: C,
        description: D,
        admit: A,
        route: R,
        instruments: I,
    ) -> Self {
        Self {
            policy: PlanPolicy {
                relations: RelationMetadata {
                    catalog,
                    description,
                },
                requests: RequestPolicy { admit, route },
            },
            instruments,
        }
    }

    /// Phase-shifts multi-worker shards using a deterministic Van der Corput bit-reversed prefix
    /// rotation and strided shard interleaving so initial workers do not open the `W` largest
    /// files in the repository at the same instant while keeping the heaviest shards in early
    /// waves.
    fn stagger_shards(&self, shards: &mut Vec<Shard>, route_files: &[RouteFile]) {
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
            let max_prefix_weight =
                u128::from(shard.total_weight.0).saturating_mul(2_u128) / 3_u128;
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
                let w = route_files.get(usize::from(file_idx)).map_or(1_u64, |rf| {
                    self.policy
                        .requests
                        .route
                        .file_weight(rf.length, rf.distinct_bindings)
                        .0
                });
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
}

/// Borrowed language-plan reader binding an [`EnginePlanService`] owner and a
/// [`LanguagePortServicePort`].
pub(super) struct LanguagePlanReader<'a, P, L> {
    /// Owning engine-plan service supplying catalog and description metadata.
    plan: &'a P,
    /// Borrowed linked-languages port supplying registered connections.
    language: &'a L,
}

impl<'a, P, L> LanguagePlanReader<'a, P, L> {
    /// Bind the owning engine-plan service and linked-languages port.
    pub(super) const fn with(plan: &'a P, language: &'a L) -> Self {
        Self { plan, language }
    }
}

impl<'a, P, L> From<(&'a P, &'a L)> for LanguagePlanReader<'a, P, L> {
    fn from((plan, language): (&'a P, &'a L)) -> Self {
        Self::with(plan, language)
    }
}

impl<C, D, A, R, I, L> LanguagePlanServicePort
    for LanguagePlanReader<
        '_,
        EnginePlanService<PlanPolicy<RelationMetadata<C, D>, RequestPolicy<A, R>>, I>,
        L,
    >
where
    C: CatalogServicePort,
    D: DescriptionServicePort,
    A: AdmitServicePort,
    R: RouteServicePort,
    I: Instruments,
    L: LanguagePortServicePort,
{
    fn prepare_languages(&self) -> PreparedLanguages {
        let connections = self.language.connections();
        let mut prepared = Vec::with_capacity(connections.len());
        for connection in connections {
            let reg = connection.as_ref();
            let walk = reg.walk.as_ref();
            let vocab = walk.vocabulary();
            let kinds_vocab = KindVocabulary {
                language: reg.identity.name.clone(),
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
            let project = reg.project.as_ref();
            let mut supplies = Vec::new();
            let mut offers = Vec::new();
            for &relation in self.plan.policy.relations.catalog.all() {
                let coverage = walk.coverage(relation);
                let is_engine =
                    self.plan.policy.relations.description.class_of(relation) == Class::Engine;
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
                            .map(|col| ShapeColumn {
                                name: ColumnName::from(<&str>::from(col.name).to_owned()),
                                kind: col.kind,
                            })
                            .collect::<Vec<_>>(),
                    ),
                })
                .collect();
            let config_str: &str = walk.configuration_identity().into();
            prepared.push(PreparedLanguage {
                name: reg.identity.name.clone(),
                build: reg.identity.build.clone(),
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
        PreparedLanguages(prepared)
    }

    fn file_language_for(
        &self,
        path: SourcePath<'_>,
        source_language: ResolvedSourceLanguage,
    ) -> FileLanguage {
        match source_language {
            ResolvedSourceLanguage::Fixed(number) => FileLanguage::Claimed(number),
            ResolvedSourceLanguage::Recognized => {
                for (idx, connection) in self.language.connections().iter().enumerate() {
                    if connection.as_ref().walk.recognizes(path) == Recognition::Reads {
                        let raw = u32::try_from(idx).unwrap_or(u32::MAX);
                        return FileLanguage::Claimed(LanguageNumber::from(raw));
                    }
                }
                FileLanguage::Unclaimed
            }
        }
    }

    fn build_screen_languages<'p>(
        &self,
        prepared_languages: &'p [PreparedLanguage],
    ) -> ScreenLanguages<'p> {
        self.language
            .connections()
            .iter()
            .zip(prepared_languages.iter())
            .enumerate()
            .map(|(idx, (conn, prep))| ScreenLanguage {
                language: LanguageNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                kinds: prep.kinds.as_slice(),
                fields: prep.fields.as_slice(),
                word_columns: match conn.as_ref().walk.source_words() {
                    SourceWords::Declared { columns, .. } => columns,
                    SourceWords::Undeclared => &[],
                },
                relations: prep.offers.as_slice(),
            })
            .collect()
    }
}

impl<C, D, A, R, I> EnginePlanServicePort
    for EnginePlanService<PlanPolicy<RelationMetadata<C, D>, RequestPolicy<A, R>>, I>
where
    C: CatalogServicePort + Send + Sync,
    D: DescriptionServicePort + Send + Sync,
    A: AdmitServicePort,
    R: RouteServicePort,
    I: Instruments,
{
    type Languages<'a, L>
        = LanguagePlanReader<'a, Self, L>
    where
        Self: 'a,
        L: LanguagePortServicePort + 'a;

    fn build_rule_packs(
        &self,
        specs: &[AdmittedRuleSpec],
        observations: &[RuleObservations],
    ) -> OwnedRulePacks {
        let mut packs: Vec<OwnedRulePack> = Vec::new();
        for (rule_idx, spec) in specs.iter().enumerate() {
            let catalog = <&QueryModuleCatalog>::from(&spec.query).clone();
            let root_text: &str = QueryView::from(&spec.query).into();
            let rule_text = RuleText::Written(QueryText::from(root_text.to_owned()));
            let params: Vec<Parameter> = spec
                .parameters
                .iter()
                .map(|(name, value)| Parameter {
                    name: name.clone(),
                    value: self
                        .policy
                        .requests
                        .admit
                        .parameter_value_to_constant(value),
                })
                .collect();
            let obs = observations
                .get(rule_idx)
                .map(|entry| entry.0.clone())
                .unwrap_or_default();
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
        OwnedRulePacks(packs)
    }

    fn slice_candidate_ordinals(
        &self,
        rule_count: Count,
        programs: &Programs,
    ) -> SliceCandidateOrdinals {
        let rules_len = usize::from(rule_count);
        let mut candidates = Vec::new();
        for idx in 0_usize..rules_len {
            let ordinal = RuleOrdinal::from(u32::try_from(idx).unwrap_or(u32::MAX));
            let Ok(ordinary_cov) =
                ProgramCoverageView::from((programs, ordinal, BindingSlice::Ordinary)).0
            else {
                continue;
            };
            let needs_cross_file = ordinary_cov.emit == StepScope::CrossFile
                || !matches!(
                    ProgramCutView::from((programs, ordinal)).0,
                    Ok(RuleCut::FileLocal)
                );
            if needs_cross_file
                && matches!(
                    ProgramAdmissionView::from((programs, ordinal)).0,
                    Ok(admission) if admission.layout == LayoutUse::Proved
                )
                && matches!(
                    ProgramCoverageView::from((programs, ordinal, BindingSlice::FileSlice)).0,
                    Ok(slice_cov) if slice_cov.emit == StepScope::PerFile
                )
            {
                candidates.push(ordinal);
            }
        }
        SliceCandidateOrdinals(candidates)
    }

    fn build_slot_plan_with_keeping(
        &self,
        rule_count: Count,
        programs: &Programs,
        project_reach: &[ProjectReach],
        rows: RowKeeping,
    ) -> SlotExecutionPlan {
        let rules_len = usize::from(rule_count);
        let mut scan_bindings = Vec::with_capacity(rules_len);
        let mut all_places = Vec::with_capacity(rules_len);
        let mut closed_rules = Vec::new();

        for idx in 0_usize..rules_len {
            let ordinal = RuleOrdinal::from(u32::try_from(idx).unwrap_or(u32::MAX));
            let place = BindingPlace(Count::from(idx));
            all_places.push(place);
            let hosted_refs: Box<[HostSource]> = ProgramHostedView::from((programs, ordinal))
                .0
                .unwrap_or(&[])
                .iter()
                .map(|&table| HostSource {
                    supplier: Count::from(0_usize),
                    table,
                })
                .collect();
            let needs_cross_file = matches!(
                ProgramCoverageView::from((programs, ordinal, BindingSlice::Ordinary)).0,
                Ok(cov) if cov.emit == StepScope::CrossFile
            ) || !matches!(
                ProgramCutView::from((programs, ordinal)).0,
                Ok(RuleCut::FileLocal)
            );
            let reach = project_reach
                .get(idx)
                .copied()
                .unwrap_or(ProjectReach::WholeProject);
            let use_file_slice = needs_cross_file
                && reach == ProjectReach::PerFile
                && matches!(
                    ProgramAdmissionView::from((programs, ordinal)).0,
                    Ok(admission) if admission.layout == LayoutUse::Proved
                )
                && matches!(
                    ProgramCoverageView::from((programs, ordinal, BindingSlice::FileSlice)).0,
                    Ok(slice_cov) if slice_cov.emit == StepScope::PerFile
                );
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
            scan_bindings,
            all_places,
            closed_rules,
        }
    }

    fn build_routed_shards_with_keeping(
        &self,
        file_lengths: &[RouteFileLength],
        specs: &[AdmittedRuleSpec],
        selected_per_rule: &[SelectedRuleFiles],
        programs: &Programs,
        scan_bindings: &[ScanBinding],
        policy: &RoutingPolicy<'_>,
    ) -> RoutedShards {
        self.instruments.measure(RoutePoint::Plan.into(), || {
            let file_count = file_lengths.len();
            let mut route_files = Vec::with_capacity(file_count);
            let mut selections: Vec<EnabledRuleSelection> = Vec::new();
            let mut selection_index: FxHashMap<EnabledRuleSelection, SelectionNumber> =
                FxHashMap::default();
            let mut selection_per_file: Vec<SelectionNumber> = Vec::with_capacity(file_count);

            for (file_idx, length) in file_lengths.iter().enumerate() {
                let file_key = FileIndex::from(file_idx);
                let mut enabled = Vec::new();
                for (rule_idx, selected) in selected_per_rule.iter().enumerate() {
                    let ordinal = RuleOrdinal::from(u32::try_from(rule_idx).unwrap_or(u32::MAX));
                    let is_file_sliced = scan_bindings
                        .get(rule_idx)
                        .is_some_and(|binding| binding.slice == BindingSlice::FileSlice);
                    if !is_file_sliced
                        && matches!(
                            ProgramCutView::from((programs, ordinal)).0,
                            Ok(RuleCut::ProjectOnly)
                        )
                    {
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
                let enabled_sel = EnabledRuleSelection(enabled);
                let sel_num = if let Some(&existing) = selection_index.get(&enabled_sel) {
                    existing
                } else {
                    let next =
                        SelectionNumber::from(u32::try_from(selections.len()).unwrap_or(u32::MAX));
                    let _old = selection_index.insert(enabled_sel.clone(), next);
                    selections.push(enabled_sel);
                    next
                };
                selection_per_file.push(sel_num);
            }

            let mut shards = self
                .policy
                .requests
                .route
                .pack_shards(&route_files, policy.shard_budget)
                .0;
            self.stagger_shards(&mut shards, &route_files);
            RoutedShards {
                selections,
                selection_per_file,
                shards,
            }
        })
    }

    fn build_scan_targets(
        &self,
        present_languages: &[FileLanguage],
        selection_per_file: &[SelectionNumber],
        selections: &[EnabledRuleSelection],
        notes: NotesRequirement,
    ) -> OwnedScanTargets {
        debug_assert_eq!(
            present_languages.len(),
            selection_per_file.len(),
            "present_languages and selection_per_file must align 1-to-1 per file"
        );
        let mut seen: FxHashSet<LanguageSelection> = FxHashSet::default();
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

    fn accumulate_scan_counters(&self, total: &mut ScanCounters, delta: ScanCounters) {
        total.files_lent = Count::from(
            usize::from(total.files_lent).saturating_add(usize::from(delta.files_lent)),
        );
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
            usize::from(total.literal_positions)
                .saturating_add(usize::from(delta.literal_positions)),
        );
        total.visit_projects = Count::from(
            usize::from(total.visit_projects).saturating_add(usize::from(delta.visit_projects)),
        );
    }
}
