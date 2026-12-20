//! Unit tests for file routing, overlay merging, shard packing, and pure `HostTables`.
use super::concepts::engine_plan::factory as engine_plan_factory;
use super::concepts::engine_plan::interface::EnginePlanServicePort as _;
use super::interface::RouteServicePort;
use super::types::{
    BindingCount, ByteLength, FileIndex, OverlayEntry, RouteFile, ShardBudget, ShardWeight,
    SourceText,
};
use crate::cases_test::route as route_factory;
use crate::domain::admit::factory as admit_factory;
use crate::domain::admit::types::{HostCell, HostNumber, HostRelation, HostRow, HostText};
use crate::domain::route::types::FilePathIndex;
use crate::domain::route::types::HostRelations;
use instrumentation::Off;
use ryo_engine::answers::types::RowKeeping;
use ryo_engine::cross_file::types::ProjectReach;
use ryo_engine::host_tables::interface::HostTablesServicePort as _;
use ryo_engine::host_tables::types::HostValue;
use ryo_engine::scan::types::{BindingLayout, ExecutablePermission};
use ryo_language::author::types::FilePath;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::{HostedNumber, PreparedProgram, RuleOrdinal, StepScope};
use ryo_operators::steps::types::{PlanNodeId, RelationInput, StepNumber};
use ryo_plan::expansion::types::{EmitSubject, PlanEmit, PlanRelation, RelationSource, RuleEmit};
use ryo_plan::lower::types::{BindingSlice, Plan, PlannedRule};
use ryo_plan::partition::types::{Cut, FileSlice, RuleCut, RuleSlice};
use ryo_programs::load::types::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry,
    ProgramBase, ProgramParts, Programs, RuleCoverage,
};
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::{
    HostColumnName, HostKind, HostRelationName, HostedColumn, RelationName,
};
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellWord, ColumnName, Count, ShapeColumn};
use std::collections::{BTreeMap, HashMap};

/// Builds a canonical relation catalog for unit test schemas.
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

/// Shared contract checker exercising file weights, overlays, shard packing, and host tables.
fn check(route: &impl RouteServicePort) {
    assert_eq!(
        route.file_weight(ByteLength::from(0_u64), BindingCount::from(0_usize)),
        ShardWeight::from(1_u64),
        "zeros clamp to one"
    );
    assert_eq!(
        route.file_weight(ByteLength::from(100_u64), BindingCount::from(3_usize)),
        ShardWeight::from(300_u64),
        "length times distinct bindings"
    );
    assert_eq!(
        route.file_weight(ByteLength::from(u64::MAX), BindingCount::from(2_usize)),
        ShardWeight::from(u64::MAX),
        "multiplication saturates cleanly"
    );
}

#[test]
fn file_weight_clamps_zeros_and_saturates_overflow() {
    let route = route_factory::new(Off);
    check(&route);
}

#[test]
fn merges_overlays_preserving_base_order_and_last_writer_wins() {
    let route = route_factory::new(Off);
    let base = vec![
        FilePath::from("a.txt".to_owned()),
        FilePath::from("b.txt".to_owned()),
    ];
    let given = vec![
        OverlayEntry {
            overlay_path: FilePath::from("b.txt".to_owned()),
            source: SourceText::from("v1"),
            permission: ExecutablePermission::NotExecutable,
        },
        OverlayEntry {
            overlay_path: FilePath::from("c.txt".to_owned()),
            source: SourceText::from("c1"),
            permission: ExecutablePermission::NotExecutable,
        },
    ];
    let beside = vec![OverlayEntry {
        overlay_path: FilePath::from("b.txt".to_owned()),
        source: SourceText::from("v2"),
        permission: ExecutablePermission::Executable,
    }];

    let merged = route.merge_overlays(&base, &given, &beside);
    assert_eq!(
        merged.paths,
        vec![
            FilePath::from("a.txt".to_owned()),
            FilePath::from("b.txt".to_owned()),
            FilePath::from("c.txt".to_owned()),
        ],
        "base paths stay in place and overlay-only paths append"
    );
    assert_eq!(
        merged
            .effective
            .get(&FilePath::from("b.txt".to_owned()))
            .map(|entry| (&entry.source, entry.permission)),
        Some((&SourceText::from("v2"), ExecutablePermission::Executable)),
        "beside overlay overrides earlier given overlay"
    );
}

#[test]
fn packs_shards_by_descending_weight_into_least_loaded_bins() {
    let route = route_factory::new(Off);
    let files = vec![
        RouteFile {
            index: FileIndex::from(0_usize),
            length: ByteLength::from(10_u64),
            distinct_bindings: BindingCount::from(1_usize),
        },
        RouteFile {
            index: FileIndex::from(1_usize),
            length: ByteLength::from(50_u64),
            distinct_bindings: BindingCount::from(1_usize),
        },
        RouteFile {
            index: FileIndex::from(2_usize),
            length: ByteLength::from(40_u64),
            distinct_bindings: BindingCount::from(1_usize),
        },
        RouteFile {
            index: FileIndex::from(3_usize),
            length: ByteLength::from(30_u64),
            distinct_bindings: BindingCount::from(1_usize),
        },
    ];
    let shards = route.pack_shards(&files, ShardBudget::from(2_usize));
    assert_eq!(shards.len(), 2_usize, "two workers produce two shards");
    assert_eq!(
        shards
            .first()
            .map(|shard| (&shard.files, shard.total_weight)),
        Some((
            &vec![FileIndex::from(1_usize), FileIndex::from(0_usize)],
            ShardWeight::from(60_u64)
        )),
        "heaviest item plus smallest item balance bin 0"
    );
    assert_eq!(
        shards
            .get(1_usize)
            .map(|shard| (&shard.files, shard.total_weight)),
        Some((
            &vec![FileIndex::from(2_usize), FileIndex::from(3_usize)],
            ShardWeight::from(70_u64)
        )),
        "second and third heaviest balance bin 1"
    );
}

#[test]
fn request_hosts_fills_file_number_and_text_columns() {
    let route = route_factory::new(Off);
    let mut path_index = BTreeMap::new();
    let _prev = path_index.insert(FilePath::from("x.txt".to_owned()), FileId::from(4_u32));
    let hosts = route.build_request_hosts(
        HostRelations(vec![HostRelation {
            name: HostRelationName::from("meta".to_owned()),
            columns: vec![
                HostedColumn {
                    name: HostColumnName::from("file".to_owned()),
                    kind: HostKind::File,
                },
                HostedColumn {
                    name: HostColumnName::from("num".to_owned()),
                    kind: HostKind::Number,
                },
                HostedColumn {
                    name: HostColumnName::from("label".to_owned()),
                    kind: HostKind::Text,
                },
            ],
            rows: vec![
                HostRow {
                    cells: vec![
                        HostCell::File(FilePath::from("x.txt".to_owned())),
                        HostCell::Number(HostNumber::from(-5_i64)),
                        HostCell::Text(HostText::from("alpha")),
                    ],
                },
                HostRow {
                    cells: vec![
                        HostCell::File(FilePath::from("missing.txt".to_owned())),
                        HostCell::Number(HostNumber::from(-1_i64)),
                        HostCell::Text(HostText::from("beta")),
                    ],
                },
            ],
        }]),
        FilePathIndex(path_index),
    );
    assert_eq!(hosts.shapes().len(), 1_usize, "one host shape built");

    let columns: Vec<Vec<_>> = hosts
        .columns(HostedNumber::from(0_u32))
        .expect("host columns must be available")
        .map(Iterator::collect)
        .collect();
    let [files, numbers, text] = columns.as_slice() else {
        panic!("expected three host columns");
    };
    let raw = |cell: &HostValue<'_>| match cell {
        HostValue::Word(word) => *word,
        HostValue::Text(_) => panic!("expected a raw word"),
    };
    assert_eq!(
        files.iter().map(raw).collect::<Vec<_>>(),
        [CellWord::from(4_u64), CellWord::from(u64::from(u32::MAX))],
        "mapped and missing paths"
    );
    assert_eq!(
        numbers.iter().map(raw).collect::<Vec<_>>(),
        [
            CellWord::from((-5_i64).cast_unsigned()),
            CellWord::from((-1_i64).cast_unsigned())
        ],
        "negative numbers retain every bit"
    );
    let [HostValue::Text(alpha), HostValue::Text(beta)] = text.as_slice() else {
        panic!("expected two uninterpreted spellings");
    };
    assert_eq!(<&[u8]>::from(*alpha), b"alpha");
    assert_eq!(<&[u8]>::from(*beta), b"beta");
}

fn build_proved_sliceable_programs() -> Programs {
    let catalog = test_catalog();
    let shape = Shape::from(
        catalog
            .columns(Relation::ModuleIdentity)
            .iter()
            .map(|&col| ShapeColumn {
                name: ColumnName::from(<&str>::from(catalog.column_name(col)).to_owned()),
                kind: catalog.kind(col),
            })
            .collect::<Vec<_>>(),
    );
    let empty_cov = |emit| RuleCoverage {
        emit,
        frontiers: Box::new([]),
        reads: Box::new([]),
        negative_file: Box::new([]),
        negative_project: Box::new([]),
    };
    let split_rule = PlannedRule {
        rule: RuleOrdinal::from(0_u32),
        steps: vec![OperatorCall::Base(RelationInput::from(0_u32))],
        emit: RuleEmit::Written(PlanEmit {
            step: StepNumber::from(0_usize),
            subject: EmitSubject::from("file".to_owned()),
            key: vec![ColumnName::from("file".to_owned())],
            subject_column: ColumnNumber::from(0_u32),
        }),
        cut: RuleCut::Split(Cut {
            crossing: Vec::new(),
            steps: vec![StepScope::CrossFile],
            emit: StepScope::CrossFile,
        }),
        slice: RuleSlice::Sliced(FileSlice {
            relations: vec![Relation::ModuleIdentity],
            steps: vec![StepScope::PerFile],
        }),
        scopes: vec![StepScope::CrossFile],
    };
    let plan = Plan {
        indices: HashMap::from([(RuleOrdinal::from(0_u32), Count::from(0_usize))]),
        relations: vec![PlanRelation {
            name: RelationName::from("module-identity".to_owned()),
            source: RelationSource::Catalog(Relation::ModuleIdentity),
            shape,
        }],
        rules: vec![split_rule],
        unplanned: Vec::new(),
    };
    let entry = LoadEntry {
        rule: RuleOrdinal::from(0_u32),
        result: Ok(AdmittedRule {
            plan: PreparedProgram::default(),
            bases: Box::new([ProgramBase {
                name: RelationName::from("module-identity".to_owned()),
                input: RelationInput::from(0_u32),
                node: PlanNodeId::from(0_u32),
            }]),
            hosted: Box::new([]),
            admission: Admission {
                file_cells: HostFiles::Unkeyed,
                sliced_host: HostSlicing::Unsliced,
                file_inventory: InventoryNeed::Unneeded,
                layout: LayoutUse::Proved,
            },
            coverage: vec![
                (BindingSlice::Ordinary, empty_cov(StepScope::CrossFile)),
                (BindingSlice::FileSlice, empty_cov(StepScope::PerFile)),
            ],
        }),
    };
    Programs::from(ProgramParts {
        symbols: FrozenDictionary::default(),
        absent: TextId::from(0_u32),
        catalogs: vec![plan],
        rules: vec![entry],
    })
}

#[test]
fn build_slot_plan_binds_proved_per_file_rule_as_file_slice_with_zero_closed_rules() {
    let engine_plan = engine_plan_factory::new(
        test_catalog(),
        ryo_relations::description::factory::new(Off),
        admit_factory::new(Off),
        route_factory::new(Off),
        Off,
    );
    let loaded = build_proved_sliceable_programs();
    assert_eq!(
        engine_plan.slice_candidate_ordinals(Count::from(1_usize), &loaded),
        vec![RuleOrdinal::from(0_u32)],
        "LayoutUse::Proved cross-file rule with PerFile FileSlice coverage must be a slice candidate"
    );

    let per_file_plan = engine_plan.build_slot_plan_with_keeping(
        Count::from(1_usize),
        &loaded,
        &[ProjectReach::PerFile],
        RowKeeping::OnePerKey,
    );
    assert!(
        per_file_plan.closed_rules.is_empty(),
        "Proved + PerFile rule must run 100% during Scan with zero closed_rules"
    );
    assert_eq!(
        per_file_plan.scan_bindings[0].slice,
        BindingSlice::FileSlice
    );
    assert_eq!(
        per_file_plan.scan_bindings[0].layout,
        BindingLayout::Selected(Count::from(0_usize))
    );

    let whole_plan = engine_plan.build_slot_plan_with_keeping(
        Count::from(1_usize),
        &loaded,
        &[ProjectReach::WholeProject],
        RowKeeping::OnePerKey,
    );
    assert_eq!(
        whole_plan.closed_rules.len(),
        1_usize,
        "WholeProject reach must safely fall back to cross-file closed_rules"
    );
    assert_eq!(whole_plan.scan_bindings[0].slice, BindingSlice::Ordinary);
    assert_eq!(
        whole_plan.scan_bindings[0].layout,
        BindingLayout::NoneNeeded
    );
}
