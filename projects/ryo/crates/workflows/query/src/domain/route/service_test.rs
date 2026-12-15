//! Unit tests for file routing, overlay merging, shard packing, and pure `HostTables`.

use super::service::{OverlayMerger, build_request_hosts, file_weight, pack_shards};
use super::types::{
    BindingCount, ByteLength, FileIndex, OverlayEntry, RouteFile, ShardBudget, ShardWeight,
    SourceText,
};
use crate::domain::admit::types::{HostCell, HostNumber, HostRelation, HostRow, HostText};
use ryo_engine::{ExecutablePermission, HostTables as _};
use ryo_language::FilePath;
use ryo_operators::HostedNumber;
use ryo_relations::{
    cells::types::FileId,
    description::types::{HostColumnName, HostKind, HostRelationName, HostedColumn},
};
use ryo_symbols::{intern::interface::InternServicePort as _, lookup::types::FrozenDictionary};
use ryo_table::CellWord;
use std::collections::BTreeMap;

#[cfg(test)]
#[path = "../../../tests/support/tables/fake.rs"]
pub(crate) mod fake_store;

/// Type alias reusing the shared test table writer to capture filled columns.
type CaptureSink = fake_store::TestWriter;

#[test]
fn file_weight_clamps_zeros_and_saturates_overflow() {
    assert_eq!(
        file_weight(ByteLength::from(0_u64), BindingCount::from(0_usize)),
        ShardWeight::from(1_u64),
        "zeros clamp to one"
    );
    assert_eq!(
        file_weight(ByteLength::from(100_u64), BindingCount::from(3_usize)),
        ShardWeight::from(300_u64),
        "length times distinct bindings"
    );
    assert_eq!(
        file_weight(ByteLength::from(u64::MAX), BindingCount::from(2_usize)),
        ShardWeight::from(u64::MAX),
        "multiplication saturates cleanly"
    );
}

#[test]
fn merges_overlays_preserving_base_order_and_last_writer_wins() {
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

    let merged = OverlayMerger::new(instrumentation::Off).merge_overlays(&base, &given, &beside);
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
    let shards = pack_shards(&files, ShardBudget::from(2_usize));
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
    let mut path_index = BTreeMap::new();
    let _prev = path_index.insert(FilePath::from("x.txt".to_owned()), FileId::from(4_u32));
    let hosts = build_request_hosts(
        vec![HostRelation {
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
        }],
        path_index,
    );
    assert_eq!(hosts.shapes().len(), 1_usize, "one host shape built");

    let mut dict = ryo_symbols::factory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let mut sink = CaptureSink::default();
    let () = hosts
        .fill(HostedNumber::from(0_u32), &mut dict, &mut sink)
        .expect("host table fill must succeed");
    assert_eq!(sink.columns.len(), 3_usize, "three columns filled");
    assert_eq!(
        sink.columns.first().and_then(|col| col.first()).copied(),
        Some(CellWord::from(4_u64)),
        "file path resolves to mapped FileId"
    );
    assert_eq!(
        sink.columns
            .first()
            .and_then(|col| col.get(1_usize))
            .copied(),
        Some(CellWord::from(u64::from(u32::MAX))),
        "unmapped file path resolves to NO_FILE sentinel"
    );
    assert_eq!(
        sink.columns
            .get(1_usize)
            .and_then(|col| col.first())
            .copied(),
        Some(CellWord::from((-5_i64).cast_unsigned())),
        "signed number encodes verbatim"
    );
    assert_eq!(
        sink.columns
            .get(1_usize)
            .and_then(|col| col.get(1_usize))
            .copied(),
        Some(CellWord::from((-1_i64).cast_unsigned())),
        "signed number -1 encodes verbatim as u64::MAX without confusion"
    );
}

fn build_proved_sliceable_programs() -> ryo_programs::Programs {
    use ryo_operators::{
        OperatorCall, PlanNodeId, RelationInput, RuleOrdinal, StepNumber, StepScope,
    };
    use ryo_plan::{
        lower::types::{
            BindingSlice, EmitSubject, Plan, PlanEmit, PlanRelation, PlannedRule, RelationSource,
            RuleEmit,
        },
        partition::types::{Cut, FileSlice, RuleCut, RuleSlice},
    };
    use ryo_programs::{
        Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry,
        ProgramBase, RuleCoverage, programs,
    };
    use ryo_relations::{
        CatalogService, catalog::interface::Catalog as _, catalog::types::Relation,
        description::types::RelationName,
    };
    use ryo_symbols::lookup::types::TextId;
    use ryo_table::{ColumnName, ColumnNumber, Count, Shape, ShapeColumn};
    use std::collections::HashMap;

    let shape = Shape::from(
        CatalogService
            .columns(Relation::ModuleIdentity)
            .iter()
            .map(|&col| ShapeColumn {
                name: ColumnName::from(<&str>::from(CatalogService.column_name(col)).to_owned()),
                kind: CatalogService.kind(col),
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
            plan: ryo_operators::PreparedProgram::default(),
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
    programs(
        FrozenDictionary::default(),
        TextId::from(0_u32),
        vec![plan],
        vec![entry],
    )
}

#[test]
fn build_slot_plan_binds_proved_per_file_rule_as_file_slice_with_zero_closed_rules() {
    use super::concepts::engine_plan::service::{build_slot_plan, slice_candidate_ordinals};
    use ryo_engine::{BindingLayout, ProjectReach};
    use ryo_operators::RuleOrdinal;
    use ryo_plan::lower::types::BindingSlice;
    use ryo_table::Count;

    let loaded = build_proved_sliceable_programs();
    let paths = [FilePath::from("pkg/mod.ext".to_owned())];
    assert_eq!(
        slice_candidate_ordinals(Count::from(1_usize), &loaded),
        vec![RuleOrdinal::from(0_u32)],
        "LayoutUse::Proved cross-file rule with PerFile FileSlice coverage must be a slice candidate"
    );

    let per_file_plan = build_slot_plan(
        &paths,
        Vec::new(),
        Count::from(1_usize),
        &loaded,
        &[ProjectReach::PerFile],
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

    let whole_plan = build_slot_plan(
        &paths,
        Vec::new(),
        Count::from(1_usize),
        &loaded,
        &[ProjectReach::WholeProject],
    );
    assert_eq!(
        whole_plan.closed_rules.len(),
        1_usize,
        "WholeProject reach must safely fall back to CrossFile closed_rules"
    );
    assert_eq!(whole_plan.scan_bindings[0].slice, BindingSlice::Ordinary);
    assert_eq!(
        whole_plan.scan_bindings[0].layout,
        BindingLayout::NoneNeeded
    );
}
