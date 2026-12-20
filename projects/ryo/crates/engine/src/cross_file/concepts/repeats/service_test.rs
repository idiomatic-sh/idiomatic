//! Unit tests for cell-budget saturation, entry/session/row caps, and `same_rows` matching.
use super::interface::RepeatMemoServicePort as _;
use super::interface::RepeatsServicePort;
use super::types::MemoMiss;
use super::types::{
    CarriedMemoTable, EvaluatedMemo, HostedMemoTable, MemoAdmission, MemoCandidate,
    NodeReuseCandidate, NodeReuseMemo, ProjectMemoTable, ReuseDeps,
};
use crate::cross_file::concepts::last_reader::types::WorkScope;
use crate::scan::types::BindingPlace;

use crate::scan::service_test::fake_store::Store;
use instrumentation::Off;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;

use crate::cross_file::concepts::framing::types::CarriedNodeSet;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::schema::FilesystemFile;
use ryo_relations::cells::interface::RelationsItem as _;
use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ColumnName, Count, RowCount, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use std::sync::Arc;

type TestStore = Store;
fn bound<'a, P, W>(service: &'a P, worker: &'a W) -> P::Session<'a, TestStore, W>
where
    P: RepeatsServicePort,
    W: RunServicePort<TestStore>,
{
    P::Session::from((service, worker))
}

fn make_table(
    buffers: &mut impl RunServicePort<TestStore>,
    width: usize,
    rows: usize,
    seed: u64,
) -> <TestStore as PackTablesServicePort>::Table {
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
    let service = super::factory::new(Arc::new(crate::scan::service_test::catalog(Off)), Off);
    assert_eq!(
        service.cell_charge(RowCount::from(0_usize), Count::from(4_usize)),
        Count::from(0_usize)
    );
    assert_eq!(
        service.cell_charge(RowCount::from(10_usize), Count::from(0_usize)),
        Count::from(10_usize)
    );
    assert_eq!(
        service.cell_charge(RowCount::from(usize::MAX), Count::from(2_usize)),
        Count::from(usize::MAX)
    );
}

#[test]
fn evaluated_memo_enforces_entry_session_and_row_caps_and_matches_same_rows() {
    let service = super::factory::new(Arc::new(crate::scan::service_test::catalog(Off)), Off);
    check(&service);
}
fn check<Policy>(service: &Policy)
where
    Policy: RepeatsServicePort,
{
    let (plan, input, root) = crate::cross_file::service_test::ordered_plan();
    let file_name: &str = crate::scan::service_test::catalog(Off)
        .name(FilesystemFile::RELATION)
        .into();
    let programs = crate::cross_file::service_test::make_programs_with_bases(&[file_name]);
    let rule = RuleOrdinal::from(0_u32);
    let mut restored = CarriedNodeSet::default();
    assert_eq!(
        service
            .compute_reusable_nodes(&programs, rule, &plan, root, &restored)
            .0,
        vec![NodeReuseCandidate {
            node: input,
            deps: ReuseDeps::INVENTORY
        }]
    );
    assert!(restored.0.insert(input));
    assert_eq!(
        service.compute_reusable_nodes(&programs, rule, &plan, root, &restored),
        super::types::ReusableNodes(Vec::new())
    );
    let factory = Store::default();
    let mut buffers =
        crate::scan::service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let scope = first_scope();
    let mut memo = EvaluatedMemo::<TestStore>::default();

    let cap_in = make_table(&mut buffers, 4_usize, 1_024_usize, 1_u64);
    let out_ok = make_table(&mut buffers, 1_usize, 2_usize, 9_u64);
    let carried = [CarriedMemoTable {
        input: InputNumber::from(0_usize),
        table: cap_in.clone(),
    }];
    assert_eq!(
        bound(service, &buffers).admit_evaluation(
            &mut memo,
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
        bound(service, &buffers).admit_evaluation(
            &mut memo,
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
        bound(service, &buffers).admit_evaluation(
            &mut memo,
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
    let service = super::factory::new(Arc::new(crate::scan::service_test::catalog(Off)), Off);
    let factory = Store::default();
    let mut buffers =
        crate::scan::service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let scope = first_scope();
    let mut memo = EvaluatedMemo::<TestStore>::default();
    let cap_in = make_table(&mut buffers, 4_usize, 1_024_usize, 1_u64);
    let out_ok = make_table(&mut buffers, 1_usize, 2_usize, 9_u64);
    let carried = [CarriedMemoTable {
        input: InputNumber::from(0_usize),
        table: cap_in,
    }];
    assert_eq!(
        bound(&service, &buffers).admit_evaluation(
            &mut memo,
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
            bound(&service, &buffers).admit_evaluation(
                &mut memo,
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
        bound(&service, &buffers).admit_evaluation(
            &mut memo,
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
    let hit = bound(&service, &buffers).find_evaluated(
        &mut memo,
        scope,
        &[CarriedMemoTable {
            input: InputNumber::from(0_usize),
            table: same_in,
        }],
        &[],
        &[],
    );
    let _hit = hit.expect("matching populations reuse the materialization");
    assert_eq!(memo.hits, Count::from(1_usize));

    let proj = make_table(&mut buffers, 1_usize, 1_usize, 5_u64);
    let miss = bound(&service, &buffers).find_evaluated(
        &mut memo,
        scope,
        &carried,
        &[ProjectMemoTable {
            input: RelationInput::from(0_u32),
            table: proj,
        }],
        &[],
    );
    assert!(matches!(miss, Err(MemoMiss::DifferentInputs)));
}

#[test]
fn node_reuse_memo_seeds_and_retrieves_small_tables() {
    let service = super::factory::new(Arc::new(crate::scan::service_test::catalog(Off)), Off);
    let factory = Store::default();
    let mut buffers =
        crate::scan::service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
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
    buffers.seed(node, small);

    let mut reuse = NodeReuseMemo::<TestStore>::from(Count::from(2_usize));
    bound(&service, &buffers).reuse_remember(
        &mut reuse,
        &[NodeReuseCandidate {
            node,
            deps: ReuseDeps::INVENTORY,
        }],
        scope_a,
        &[],
    );
    let _hit = bound(&service, &buffers)
        .reuse_get(&reuse, node, ReuseDeps::INVENTORY, scope_b, &[])
        .expect("matching populations reuse the materialization");
}

#[test]
fn repeat_and_node_memos_distinguish_host_contents_and_charge_empty_entries() {
    let service = super::factory::new(Arc::new(crate::scan::service_test::catalog(Off)), Off);
    let factory = Store::default();
    let mut buffers =
        crate::scan::service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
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
        bound(&service, &buffers).admit_evaluation(
            &mut memo,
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
    assert!(matches!(
        bound(&service, &buffers).find_evaluated(&mut memo, scope, &[], &[], &host_b),
        Err(MemoMiss::DifferentInputs)
    ));
    let _hit = bound(&service, &buffers)
        .find_evaluated(&mut memo, scope, &[], &[], &host_a_copy)
        .expect("matching populations reuse the materialization");

    // Empty-input memo entries must charge at least 1 cell so they never accumulate for free.
    let mut empty_memo = EvaluatedMemo::<TestStore>::default();
    assert_eq!(
        bound(&service, &buffers).admit_evaluation(
            &mut empty_memo,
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
    buffers.seed(node, out);
    let mut reuse = NodeReuseMemo::<TestStore>::from(Count::from(2_usize));
    bound(&service, &buffers).reuse_remember(
        &mut reuse,
        &[NodeReuseCandidate {
            node,
            deps: ReuseDeps::HOST,
        }],
        scope,
        &host_a,
    );
    assert!(matches!(
        bound(&service, &buffers).reuse_get(&reuse, node, ReuseDeps::HOST, scope, &host_b),
        Err(MemoMiss::DifferentInputs)
    ));
    let _reused = bound(&service, &buffers)
        .reuse_get(&reuse, node, ReuseDeps::HOST, scope, &host_a_copy)
        .expect("matching populations reuse the materialization");
}

fn first_scope() -> WorkScope {
    WorkScope {
        binding: BindingPlace(Count::from(0_usize)),
        inventory: Count::from(0_usize),
        files: Count::from(0_usize),
    }
}
