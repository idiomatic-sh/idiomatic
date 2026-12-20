//! Unit tests for `EnginePlanServicePort` verifying `RuleCut::ProjectOnly` routing, scan-target
//! pruning, selection interning, and request-place assignment.
use super::interface::EnginePlanServicePort;
use super::types::{NotesRequirement, RouteFileLength, RoutingPolicy, SelectedRuleFiles};
use crate::cases_test::route as route_factory;
use crate::domain::admit::factory as admit_factory;
use crate::domain::admit::types::{AdmittedRuleSpec, QueryApplicability};
use crate::domain::route::types::{ByteLength, FileIndex, ShardBudget};
use instrumentation::Off;
use ryo_engine::answers::types::RowKeeping;
use ryo_engine::scan::types::{
    BindingPlace, EnabledRule, FileLanguage, RequestPlace, SelectionNumber, SyntaxGate,
};
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::{PreparedProgram, RuleOrdinal, StepScope};
use ryo_operators::steps::types::{RelationInput, StepNumber};
use ryo_plan::expansion::types::{EmitSubject, PlanEmit, PlanRelation, RelationSource, RuleEmit};
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_plan::lower::types::{BindingSlice, Plan, PlannedRule};
use ryo_plan::partition::types::{RuleCut, RuleSlice};
use ryo_programs::load::types::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry,
    ProgramParts, Programs, RuleCoverage,
};
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::RelationName;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{ColumnName, Count, ShapeColumn};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Constructs a canonical relation catalog for unit test schemas.
fn test_catalog() -> impl CatalogServicePort {
    let description = ryo_relations::description::factory::new(Off);
    let terms = ryo_relations::terms::factory::new(
        Off,
        ryo_relations::terms::collections::vocabularies::declaration_kind::factory::new(Off),
        ryo_relations::terms::collections::vocabularies::parameter_kind::factory::new(Off),
        ryo_relations::terms::collections::vocabularies::value_kind::factory::new(Off),
        ryo_relations::terms::collections::vocabularies::mapping_kind::factory::new(Off),
        ryo_relations::terms::collections::vocabularies::dependency_kind::factory::new(Off),
        ryo_relations::terms::collections::vocabularies::dependency_origin::factory::new(Off),
    );
    let cells = ryo_relations::cells::factory::new(Off);
    let writer = ryo_relations::row_writer::factory::new(Off);
    let form = ryo_relations::form::factory::new(cells.clone(), writer.clone(), Off);
    ryo_relations::factory::new(description, terms, cells, writer, form, Off)
}

/// Builds a fresh `EnginePlanServicePort` wired with `Off` instrumentation.
fn make_engine_plan() -> impl EnginePlanServicePort {
    super::factory::new(
        test_catalog(),
        ryo_relations::description::factory::new(Off),
        admit_factory::new(Off),
        route_factory::new(Off),
        Off,
    )
}

fn catalog_shape(relation: Relation) -> Shape {
    let catalog = test_catalog();
    Shape::from(
        catalog
            .columns(relation)
            .iter()
            .map(|&column| ShapeColumn {
                name: ColumnName::from(<&str>::from(catalog.column_name(column)).to_owned()),
                kind: catalog.kind(column),
            })
            .collect::<Vec<_>>(),
    )
}

fn make_spec(name: &str, query_text: &str) -> AdmittedRuleSpec {
    AdmittedRuleSpec {
        id: RuleId::try_from(WrittenText::from(name.to_owned())).expect("valid rule id"),
        query: RyoQlQuery::try_from(QueryView::from(query_text)).expect("valid query"),
        applicability: QueryApplicability::Always,
        parameters: BTreeMap::new(),
        include_patterns: Vec::new(),
        exclude_patterns: Vec::new(),
        observations: Vec::new(),
    }
}

fn make_entry(ord: u32, emit: StepScope) -> LoadEntry {
    LoadEntry {
        rule: RuleOrdinal::from(ord),
        result: Ok(AdmittedRule {
            plan: PreparedProgram::default(),
            bases: Box::new([]),
            hosted: Box::new([]),
            admission: Admission {
                file_cells: HostFiles::Unkeyed,
                sliced_host: HostSlicing::Unsliced,
                file_inventory: InventoryNeed::Unneeded,
                layout: LayoutUse::Unproved,
            },
            coverage: vec![(
                BindingSlice::Ordinary,
                RuleCoverage {
                    emit,
                    frontiers: Box::new([]),
                    reads: Box::new([]),
                    negative_file: Box::new([]),
                    negative_project: Box::new([]),
                },
            )],
        }),
    }
}

fn build_mixed_cut_programs() -> Programs {
    let local_rule = PlannedRule {
        rule: RuleOrdinal::from(0_u32),
        steps: vec![OperatorCall::Base(RelationInput::from(0_u32))],
        emit: RuleEmit::Written(PlanEmit {
            step: StepNumber::from(0_usize),
            subject: EmitSubject::from("file".to_owned()),
            key: vec![ColumnName::from("span".to_owned())],
            subject_column: ColumnNumber::from(0_u32),
        }),
        cut: RuleCut::FileLocal,
        slice: RuleSlice::Unsliced,
        scopes: vec![StepScope::PerFile],
    };
    let project_rule = PlannedRule {
        rule: RuleOrdinal::from(1_u32),
        steps: vec![OperatorCall::Base(RelationInput::from(1_u32))],
        emit: RuleEmit::Written(PlanEmit {
            step: StepNumber::from(0_usize),
            subject: EmitSubject::from("path".to_owned()),
            key: vec![ColumnName::from("path".to_owned())],
            subject_column: ColumnNumber::from(0_u32),
        }),
        cut: RuleCut::ProjectOnly,
        slice: RuleSlice::Unsliced,
        scopes: vec![StepScope::CrossFile],
    };
    let plan = Plan {
        indices: HashMap::from([
            (RuleOrdinal::from(0_u32), Count::from(0_usize)),
            (RuleOrdinal::from(1_u32), Count::from(1_usize)),
        ]),
        relations: vec![
            PlanRelation {
                name: RelationName::from("filesystem.line".to_owned()),
                source: RelationSource::Catalog(Relation::FilesystemLine),
                shape: catalog_shape(Relation::FilesystemLine),
            },
            PlanRelation {
                name: RelationName::from("filesystem.file".to_owned()),
                source: RelationSource::Catalog(Relation::FilesystemFile),
                shape: catalog_shape(Relation::FilesystemFile),
            },
        ],
        rules: vec![local_rule, project_rule],
        unplanned: Vec::new(),
    };
    Programs::from(ProgramParts {
        symbols: FrozenDictionary::default(),
        absent: TextId::from(0_u32),
        catalogs: vec![plan],
        rules: vec![
            make_entry(0_u32, StepScope::PerFile),
            make_entry(1_u32, StepScope::CrossFile),
        ],
    })
}

/// Shared contract checker exercising slot planning and shard routing.
fn check(engine_plan: &impl EnginePlanServicePort) {
    let loaded = build_mixed_cut_programs();
    let slot_plan = engine_plan.build_slot_plan_with_keeping(
        Count::from(2_usize),
        &loaded,
        &[],
        RowKeeping::OnePerKey,
    );
    assert_eq!(
        slot_plan.closed_rules.len(),
        1_usize,
        "ProjectOnly rule must be scheduled in closed_rules for CrossFileService"
    );
    assert_eq!(slot_plan.closed_rules[0].rule, RuleOrdinal::from(1_u32));

    let specs = [
        make_spec(
            "local_lines",
            "let rows = select * from \"filesystem.line\";\nemit rows subject file key(span);",
        ),
        make_spec(
            "project_files",
            "let rows = select path from \"filesystem.file\";\nemit rows subject path key(path);",
        ),
    ];
    let selected = [
        SelectedRuleFiles {
            files: BTreeSet::from([FileIndex::from(0_usize), FileIndex::from(1_usize)]),
        },
        SelectedRuleFiles {
            files: BTreeSet::from([FileIndex::from(0_usize), FileIndex::from(1_usize)]),
        },
    ];
    let routed = engine_plan.build_routed_shards_with_keeping(
        &[
            RouteFileLength(ByteLength::from(10_u64)),
            RouteFileLength(ByteLength::from(20_u64)),
        ],
        &specs,
        &selected,
        &loaded,
        slot_plan.scan_bindings.as_slice(),
        &RoutingPolicy {
            shard_budget: ShardBudget::from(2_usize),
            rows: RowKeeping::OnePerKey,
            rule_requests: &[],
        },
    );
    assert_eq!(routed.selection_per_file.len(), 2_usize);
    assert_eq!(
        routed.selections.len(),
        1_usize,
        "identical per-file rule sets must deduplicate into one interned selection"
    );
    for &sel in &routed.selection_per_file {
        let enabled = routed
            .selections
            .get(usize::try_from(u32::from(sel)).unwrap_or(usize::MAX))
            .map_or(&[][..], |sel| sel.as_slice());
        let bindings: Vec<BindingPlace> = enabled.iter().map(|rule| rule.binding).collect();
        assert_eq!(
            bindings,
            vec![BindingPlace(Count::from(0_usize))],
            "interned selection must contain only FileLocal bindings, never RuleCut::ProjectOnly"
        );
    }
}

#[test]
fn build_routed_shards_omits_project_only_rules_while_keeping_them_in_closed_rules() {
    let engine_plan = make_engine_plan();
    check(&engine_plan);
}

#[test]
fn build_scan_targets_prunes_bindings_per_language_in_deterministic_order() {
    let engine_plan = make_engine_plan();
    let enabled = |idx: usize| EnabledRule {
        binding: BindingPlace(Count::from(idx)),
        syntax: SyntaxGate::AcceptedOnly,
        rows: RowKeeping::EveryRow,
        request: RequestPlace::from(0_u32),
    };
    let selections = vec![
        super::types::EnabledRuleSelection(Vec::new()),
        super::types::EnabledRuleSelection(vec![enabled(0_usize), enabled(2_usize)]),
        super::types::EnabledRuleSelection(vec![enabled(1_usize)]),
        super::types::EnabledRuleSelection(vec![enabled(2_usize), enabled(3_usize)]),
    ];

    let empty = engine_plan.build_scan_targets(&[], &[], &selections, NotesRequirement::Unwanted);
    assert!(empty.is_empty(), "empty slot must bind zero scan targets");

    let lang0 = FileLanguage::Claimed(LanguageNumber::from(0_u32));
    let lang1 = FileLanguage::Claimed(LanguageNumber::from(1_u32));
    let lang2 = FileLanguage::Claimed(LanguageNumber::from(2_u32));

    let mixed_langs = [
        FileLanguage::Unclaimed,
        lang2,
        lang0,
        FileLanguage::Unclaimed,
        lang2,
        lang1,
    ];
    let mixed_sels = [
        SelectionNumber::from(2_u32),
        SelectionNumber::from(1_u32),
        SelectionNumber::from(3_u32),
        SelectionNumber::from(2_u32),
        SelectionNumber::from(3_u32),
        SelectionNumber::from(0_u32),
    ];

    let pruned = engine_plan.build_scan_targets(
        &mixed_langs,
        &mixed_sels,
        &selections,
        NotesRequirement::Unwanted,
    );
    assert_eq!(pruned.len(), 3_usize);
    assert_eq!(pruned[0].language, lang0);
    assert_eq!(
        pruned[0].bindings,
        vec![
            BindingPlace(Count::from(2_usize)),
            BindingPlace(Count::from(3_usize))
        ]
    );
    assert_eq!(pruned[1].language, lang2);
    assert_eq!(
        pruned[1].bindings,
        vec![
            BindingPlace(Count::from(0_usize)),
            BindingPlace(Count::from(2_usize)),
            BindingPlace(Count::from(3_usize)),
        ]
    );
    assert_eq!(pruned[2].language, FileLanguage::Unclaimed);
    assert_eq!(pruned[2].bindings, vec![BindingPlace(Count::from(1_usize))]);

    let with_notes = engine_plan.build_scan_targets(
        &mixed_langs,
        &mixed_sels,
        &selections,
        NotesRequirement::Wanted,
    );
    assert_eq!(with_notes.len(), 4_usize);
    assert_eq!(with_notes[1].language, lang1);
    assert_eq!(with_notes[1].bindings.len(), 0_usize);
}

#[test]
fn build_routed_shards_deduplicates_identical_selections_and_separates_distinct_ones() {
    let engine_plan = make_engine_plan();
    let loaded = build_mixed_cut_programs();
    let specs = [
        make_spec(
            "local_lines",
            "let rows = select * from \"filesystem.line\";\nemit rows subject file key(span);",
        ),
        make_spec(
            "project_files",
            "let rows = select path from \"filesystem.file\";\nemit rows subject path key(path);",
        ),
    ];
    let selected = vec![
        SelectedRuleFiles {
            files: BTreeSet::from([FileIndex::from(0_usize), FileIndex::from(2_usize)]),
        },
        SelectedRuleFiles {
            files: BTreeSet::from([
                FileIndex::from(0_usize),
                FileIndex::from(1_usize),
                FileIndex::from(2_usize),
            ]),
        },
    ];
    let routed = engine_plan.build_routed_shards_with_keeping(
        &[
            RouteFileLength(ByteLength::from(10_u64)),
            RouteFileLength(ByteLength::from(20_u64)),
            RouteFileLength(ByteLength::from(30_u64)),
        ],
        &specs,
        &selected,
        &loaded,
        &[],
        &RoutingPolicy {
            shard_budget: ShardBudget::from(4_usize),
            rows: RowKeeping::OnePerKey,
            rule_requests: &[],
        },
    );
    assert_eq!(
        routed.selections.len(),
        2_usize,
        "two distinct rule sets (files 0&2 vs file 1) must intern into exactly 2 selections"
    );
    assert_eq!(
        routed.selection_per_file[0], routed.selection_per_file[2],
        "files with identical enabled rules must share the same SelectionNumber"
    );
    assert_ne!(
        routed.selection_per_file[0], routed.selection_per_file[1],
        "files with different enabled rules must get distinct SelectionNumbers"
    );
}

#[test]
fn build_routed_shards_with_keeping_assigns_per_rule_request_places() {
    let engine_plan = make_engine_plan();
    let loaded = build_mixed_cut_programs();
    let specs = [
        make_spec(
            "local_lines_a",
            "let rows = select * from \"filesystem.line\";\nemit rows subject file key(span);",
        ),
        make_spec(
            "local_lines_b",
            "let rows = select * from \"filesystem.line\";\nemit rows subject file key(span);",
        ),
    ];
    let selected = vec![
        SelectedRuleFiles {
            files: BTreeSet::from([FileIndex::from(0_usize)]),
        },
        SelectedRuleFiles {
            files: BTreeSet::from([FileIndex::from(0_usize)]),
        },
    ];
    let rule_requests = [RequestPlace::from(3_u32), RequestPlace::from(7_u32)];
    let routed = engine_plan.build_routed_shards_with_keeping(
        &[RouteFileLength(ByteLength::from(10_u64))],
        &specs,
        &selected,
        &loaded,
        &[],
        &RoutingPolicy {
            shard_budget: ShardBudget::from(1_usize),
            rows: RowKeeping::OnePerKey,
            rule_requests: &rule_requests,
        },
    );
    assert_eq!(routed.selections.len(), 1_usize);
    assert_eq!(routed.selections[0].len(), 1_usize);
    assert_eq!(routed.selections[0][0].request, RequestPlace::from(3_u32));
}
