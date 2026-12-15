//! Unit tests for cell-budget saturation, entry/session/row caps, and `same_rows` matching.

use super::interface::RepeatsServicePort;
use super::service::{cell_charge, find_evaluated, reuse_get, reuse_remember};
use super::types::{
    CarriedMemoTable, EvaluatedMemo, HostedMemoTable, MemoAdmission, MemoCandidate,
    NodeReuseCandidate, NodeReuseMemo, ProjectMemoTable, ReuseDeps,
};
use crate::cross_file::concepts::last_reader::types::WorkScope;
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::service_test::fake_store::Store;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_operators::{HostedNumber, InputNumber, PlanNodeId, RelationInput};
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::{
    table::{
        schema::Shape,
        types::{CellKind, CellWord, ColumnName, Count, RowCount, ShapeColumn},
    },
    table_write::interface::TableWriteServicePort as _,
    tables::types::WorkerShare,
};

type TestStore = Store;

fn make_table(
    buffers: &mut ryo_operators::FileBuffers<TestStore>,
    width: usize,
    rows: usize,
    seed: u64,
) -> <TestStore as ryo_table::pack_tables::interface::PackTablesServicePort>::Table {
    let cols: Vec<ShapeColumn> = (0_usize..width)
        .map(|i| ShapeColumn {
            name: ColumnName::from(format!("c{i}")),
            kind: CellKind::Number,
        })
        .collect();
    let shape = Shape::from(cols);
    let prep = buffers.writes().prepare(&shape);
    let mut writer = buffers.writes().write(&prep, RowCount::from(rows));
    let mut row_buf = Vec::with_capacity(width);
    for row_idx in 0_usize..rows {
        row_buf.clear();
        for col_idx in 0_usize..width {
            row_buf.push(CellWord::from(
                seed.wrapping_add(u64::try_from(row_idx + col_idx).unwrap_or(0)),
            ));
        }
        writer.row(&row_buf);
    }
    writer.finish()
}

#[test]
fn retention_charge_saturates() {
    assert_eq!(
        cell_charge(RowCount::from(0_usize), Count::from(4_usize)),
        Count::from(0_usize)
    );
    assert_eq!(
        cell_charge(RowCount::from(10_usize), Count::from(0_usize)),
        Count::from(10_usize)
    );
    assert_eq!(
        cell_charge(RowCount::from(usize::MAX), Count::from(2_usize)),
        Count::from(usize::MAX)
    );
}

#[test]
fn evaluated_memo_enforces_entry_session_and_row_caps_and_matches_same_rows() {
    let service = super::factory::new(
        std::sync::Arc::new(ryo_relations::CatalogService),
        instrumentation::Off,
    );
    check(&service);
}
fn check(service: &impl RepeatsServicePort) {
    use ryo_relations::{
        catalog::interface::Catalog as _, catalog::interface::RelationsItem as _,
        catalog::types::FilesystemFile,
    };
    let (plan, input, root) = crate::cross_file::service_test::ordered_plan();
    let file_name: &str = ryo_relations::CatalogService
        .name(FilesystemFile::relation())
        .into();
    let programs = crate::cross_file::service_test::make_programs_with_bases(&[file_name]);
    let rule = ryo_operators::RuleOrdinal::from(0_u32);
    let mut restored = rustc_hash::FxHashSet::default();
    assert_eq!(
        service.compute_reusable_nodes(&programs, rule, &plan, root, &restored),
        vec![NodeReuseCandidate {
            node: input,
            deps: ReuseDeps::INVENTORY
        }]
    );
    assert!(restored.insert(input));
    assert_eq!(
        service.compute_reusable_nodes(&programs, rule, &plan, root, &restored),
        Vec::<NodeReuseCandidate>::new()
    );
    let factory = Store::default();
    let mut buffers =
        ryo_operators::FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let scope = first_scope();
    let mut memo = EvaluatedMemo::<TestStore>::default();

    let cap_in = make_table(&mut buffers, 4_usize, 1_024_usize, 1_u64);
    let out_ok = make_table(&mut buffers, 1_usize, 2_usize, 9_u64);
    let carried = [CarriedMemoTable {
        input: InputNumber::from(0_usize),
        table: cap_in.clone(),
    }];
    assert_eq!(
        service.admit_evaluation(
            &mut memo,
            &mut buffers,
            &MemoCandidate {
                scope,
                inputs: &carried,
                project: &[],
                hosted: &[],
                output: &out_ok,
                answer_rows: Count::from(32_usize),
            },
        ),
        MemoAdmission::Admitted
    );
    assert_eq!(memo.cells, Count::from(4_096_usize));

    assert_eq!(
        service.admit_evaluation(
            &mut memo,
            &mut buffers,
            &MemoCandidate {
                scope,
                inputs: &carried,
                project: &[],
                hosted: &[],
                output: &out_ok,
                answer_rows: Count::from(33_usize),
            },
        ),
        MemoAdmission::Rejected
    );
    assert_eq!(memo.cells, Count::from(4_096_usize));

    let over_in = make_table(&mut buffers, 1_usize, 4_097_usize, 2_u64);
    assert_eq!(
        service.admit_evaluation(
            &mut memo,
            &mut buffers,
            &MemoCandidate {
                scope,
                inputs: &[CarriedMemoTable {
                    input: InputNumber::from(0_usize),
                    table: over_in,
                }],
                project: &[],
                hosted: &[],
                output: &out_ok,
                answer_rows: Count::from(1_usize),
            },
        ),
        MemoAdmission::Rejected
    );
    assert_eq!(memo.cells, Count::from(4_096_usize));
}

#[test]
fn evaluated_memo_enforces_session_cap_and_matches_same_rows() {
    let service = super::factory::new(
        std::sync::Arc::new(ryo_relations::CatalogService),
        instrumentation::Off,
    );
    let factory = Store::default();
    let mut buffers =
        ryo_operators::FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let scope = first_scope();
    let mut memo = EvaluatedMemo::<TestStore>::default();
    let cap_in = make_table(&mut buffers, 4_usize, 1_024_usize, 1_u64);
    let out_ok = make_table(&mut buffers, 1_usize, 2_usize, 9_u64);
    let carried = [CarriedMemoTable {
        input: InputNumber::from(0_usize),
        table: cap_in,
    }];
    assert_eq!(
        service.admit_evaluation(
            &mut memo,
            &mut buffers,
            &MemoCandidate {
                scope,
                inputs: &carried,
                project: &[],
                hosted: &[],
                output: &out_ok,
                answer_rows: Count::from(1_usize),
            },
        ),
        MemoAdmission::Admitted
    );

    for idx in 1_u64..=3_u64 {
        let tbl = make_table(&mut buffers, 4_usize, 1_024_usize, idx + 10_u64);
        assert_eq!(
            service.admit_evaluation(
                &mut memo,
                &mut buffers,
                &MemoCandidate {
                    scope,
                    inputs: &[CarriedMemoTable {
                        input: InputNumber::from(0_usize),
                        table: tbl,
                    }],
                    project: &[],
                    hosted: &[],
                    output: &out_ok,
                    answer_rows: Count::from(1_usize),
                },
            ),
            MemoAdmission::Admitted
        );
    }
    assert_eq!(memo.cells, Count::from(16_384_usize));
    let empty_in = make_table(&mut buffers, 1_usize, 0_usize, 0_u64);
    assert_eq!(
        service.admit_evaluation(
            &mut memo,
            &mut buffers,
            &MemoCandidate {
                scope,
                inputs: &[CarriedMemoTable {
                    input: InputNumber::from(0_usize),
                    table: empty_in,
                }],
                project: &[],
                hosted: &[],
                output: &out_ok,
                answer_rows: Count::from(0_usize),
            },
        ),
        MemoAdmission::Rejected
    );
    assert_eq!(memo.cells, Count::from(16_384_usize));

    let same_in = make_table(&mut buffers, 4_usize, 1_024_usize, 1_u64);
    let hit = find_evaluated(
        &mut memo,
        &buffers,
        scope,
        &[CarriedMemoTable {
            input: InputNumber::from(0_usize),
            table: same_in,
        }],
        &[],
        &[],
    );
    assert!(hit.is_some());
    assert_eq!(memo.hits, Count::from(1_usize));

    let proj = make_table(&mut buffers, 1_usize, 1_usize, 5_u64);
    let miss = find_evaluated(
        &mut memo,
        &buffers,
        scope,
        &carried,
        &[ProjectMemoTable {
            input: RelationInput::from(0_u32),
            table: proj,
        }],
        &[],
    );
    assert!(miss.is_none());
}

#[test]
fn node_reuse_memo_seeds_and_retrieves_small_tables() {
    let factory = Store::default();
    let mut buffers =
        ryo_operators::FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let scope_a = WorkScope {
        binding: BindingPlace(Count::from(0_usize)),
        inventory: Count::from(1_usize),
        files: Count::from(2_usize),
    };
    let scope_b = WorkScope {
        binding: BindingPlace(Count::from(9_usize)),
        inventory: Count::from(1_usize),
        files: Count::from(2_usize),
    };
    let node = PlanNodeId::from(0_u32);
    let small = make_table(&mut buffers, 2_usize, 4_usize, 7_u64);
    ryo_operators::run::service::seed(&mut buffers, node, small);

    let mut reuse = NodeReuseMemo::<TestStore>::new(Count::from(2_usize));
    reuse_remember(
        &mut reuse,
        &mut buffers,
        &[NodeReuseCandidate {
            node,
            deps: ReuseDeps::INVENTORY,
        }],
        scope_a,
        &[],
    );
    assert!(reuse_get(&reuse, &buffers, node, ReuseDeps::INVENTORY, scope_b, &[]).is_some());
}

#[test]
fn repeat_and_node_memos_distinguish_host_contents_and_charge_empty_entries() {
    let service = super::factory::new(
        std::sync::Arc::new(ryo_relations::CatalogService),
        instrumentation::Off,
    );
    let factory = Store::default();
    let mut buffers =
        ryo_operators::FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let scope = first_scope();
    let host_a = [HostedMemoTable {
        number: HostedNumber::from(0_u32),
        table: make_table(&mut buffers, 1_usize, 2_usize, 10_u64),
    }];
    let host_a_copy = [HostedMemoTable {
        number: HostedNumber::from(0_u32),
        table: make_table(&mut buffers, 1_usize, 2_usize, 10_u64),
    }];
    let host_b = [HostedMemoTable {
        number: HostedNumber::from(0_u32),
        table: make_table(&mut buffers, 1_usize, 2_usize, 99_u64),
    }];
    let out = make_table(&mut buffers, 1_usize, 1_usize, 1_u64);

    let mut memo = EvaluatedMemo::<TestStore>::default();
    assert_eq!(
        service.admit_evaluation(
            &mut memo,
            &mut buffers,
            &MemoCandidate {
                scope,
                inputs: &[],
                project: &[],
                hosted: &host_a,
                output: &out,
                answer_rows: Count::from(1_usize),
            },
        ),
        MemoAdmission::Admitted
    );
    assert!(find_evaluated(&mut memo, &buffers, scope, &[], &[], &host_b).is_none());
    assert!(find_evaluated(&mut memo, &buffers, scope, &[], &[], &host_a_copy).is_some());

    // Empty-input memo entries must charge at least 1 cell so they never accumulate for free.
    let mut empty_memo = EvaluatedMemo::<TestStore>::default();
    assert_eq!(
        service.admit_evaluation(
            &mut empty_memo,
            &mut buffers,
            &MemoCandidate {
                scope,
                inputs: &[],
                project: &[],
                hosted: &[],
                output: &out,
                answer_rows: Count::from(0_usize),
            },
        ),
        MemoAdmission::Admitted
    );
    assert_eq!(empty_memo.cells, Count::from(1_usize));

    // HostScoped node reuse must not collide when host-table contents differ.
    let node = PlanNodeId::from(1_u32);
    ryo_operators::run::service::seed(&mut buffers, node, out);
    let mut reuse = NodeReuseMemo::<TestStore>::new(Count::from(2_usize));
    reuse_remember(
        &mut reuse,
        &mut buffers,
        &[NodeReuseCandidate {
            node,
            deps: ReuseDeps::HOST,
        }],
        scope,
        &host_a,
    );
    assert!(reuse_get(&reuse, &buffers, node, ReuseDeps::HOST, scope, &host_b).is_none());
    assert!(reuse_get(&reuse, &buffers, node, ReuseDeps::HOST, scope, &host_a_copy).is_some());
}

fn first_scope() -> WorkScope {
    WorkScope {
        binding: BindingPlace(Count::from(0_usize)),
        inventory: Count::from(0_usize),
        files: Count::from(0_usize),
    }
}
