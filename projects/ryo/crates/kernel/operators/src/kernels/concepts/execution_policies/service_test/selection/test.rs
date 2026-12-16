//! Exercise both strategy choices over the same pair of tables.
use crate::compare::types::{FunctionItems, Scalar, SourceAlias};
use crate::kernels::concepts::band::interface::BandServicePort;
use crate::kernels::concepts::band::schema::{BandHandled, BandRequest, PairPhase};
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::band_paths::interface::BandPathsServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort;
use crate::kernels::concepts::selection_scan::types::{ScanInputs, SelectSpec};
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort as _;
use crate::kernels::concepts::{axis, band, select, select_uniqueness, selection_scan};
use crate::kernels::schema::SelectScratch;
use crate::kernels::service::KernelsService;
use crate::kernels::types::SelectionPolicies;
use crate::operands::types::{CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns};
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::concepts::projection_binding::interface::ProjectionBindingServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorName, SelectArguments};
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::row_groups::service_test::{self as grouping, Projection};
use crate::run::interface::RunServicePort as _;
use crate::test_tables::{TestTable, TestWriter};
use crate::{builder, test_dispatch, test_operations};
use instrumentation::Off;
use ryo_table::table::types::{CellKind, KeyReach};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use std::sync::atomic::Ordering;

#[derive(Clone)]
struct RejectPair;

impl BandBindingServicePort for RejectPair {
    type Kit = Off;
    fn observer(&self) -> &Off {
        &Off
    }
    type Pair<'scan, P>
        = &'scan RejectPair
    where
        P: BandPathsServicePort + 'scan;
}

impl<'a, P> From<(&'a RejectPair, P)> for &'a RejectPair {
    fn from((binding, _): (&'a RejectPair, P)) -> Self {
        binding
    }
}

impl BandServicePort for &RejectPair {
    fn run_pair(&mut self, _request: BandRequest<'_>) -> Result<BandHandled, OperatorFault> {
        Err(OperatorFault::WrongBinding)
    }
}

#[derive(Clone)]
struct GeneralOnly(Off);

impl SelectionBindingServicePort for GeneralOnly {
    type Band = RejectPair;
    fn bands(&self) -> &RejectPair {
        panic!("the general path must not request a band binding")
    }
    type Scan<'a, P>
        = GeneralScan<'a, P>
    where
        P: SelectionPathsServicePort + 'a;
}

impl<'a, P> From<(&'a GeneralOnly, P)> for GeneralScan<'a, P> {
    fn from((binding, paths): (&'a GeneralOnly, P)) -> Self {
        Self(&binding.0, paths)
    }
}

struct GeneralScan<'a, P>(&'a Off, P);

impl<'scan, P: SelectionPathsServicePort> SelectionScanServicePort<'scan>
    for GeneralScan<'scan, P>
{
    type Kit = Off;
    fn observer(&self) -> &'scan Off {
        self.0
    }
    fn empty_input(&self) -> ScanInputs {
        self.1.empty_input()
    }
    fn scan(mut self, spec: SelectSpec<'_>) -> Result<(), OperatorFault> {
        self.1.run_select_general(spec)
    }
}

#[test]
fn selection_and_nested_pair_strategy_can_be_replaced_independently() {
    let normal = product(selection_scan::factory::new(Off, band::factory::new(Off))).unwrap();
    assert_eq!(normal, [[5, 9], [5, 3], [2, 9], [2, 3]]);
    let rejected = product(selection_scan::factory::new(Off, RejectPair));
    assert_eq!(rejected, Err(OperatorFault::WrongBinding));
    assert_eq!(product(GeneralOnly(Off)).unwrap(), normal);
}

fn product(
    binding: impl SelectionBindingServicePort + Clone + Send + Sync,
) -> Result<Vec<Vec<u64>>, OperatorFault> {
    select_rows(
        binding,
        crate::run::concepts::row_groups::factory::new(Off),
        SelectionCase::Product,
    )
}

#[derive(Clone, Copy)]
enum SelectionCase {
    Product,
    DistinctSingle,
    DistinctPair,
}

#[test]
fn both_distinct_scans_use_the_unary_grouping_policy() {
    let (groups, calls) = grouping::traced(Projection::All);
    assert_eq!(
        select_rows(
            GeneralOnly(Off),
            groups.clone(),
            SelectionCase::DistinctSingle
        )
        .unwrap(),
        [[5], [2]]
    );
    assert_eq!(calls.first.load(Ordering::Relaxed), 3);
    assert_eq!(calls.first_output_fields.load(Ordering::Relaxed), 0);
    assert_eq!(
        select_rows(GeneralOnly(Off), groups, SelectionCase::DistinctPair).unwrap(),
        [[5, 9], [5, 3], [2, 9], [2, 3]]
    );
    assert_eq!(calls.first.load(Ordering::Relaxed), 3);
    assert_eq!(calls.first_output_fields.load(Ordering::Relaxed), 6);
}

fn select_rows(
    binding: impl SelectionBindingServicePort + Clone + Send + Sync,
    groups: impl RowGroupsServicePort + ProjectionBindingServicePort + Clone + Send + Sync,
    case: SelectionCase,
) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let policies = super::super::policies(
        crate::run::concepts::native_keyed::factory::new(
            Off,
            crate::run::concepts::native_tables::factory::new(Off),
        ),
        axis::factory::new(Off),
        binding,
        groups,
    );
    let worker = KernelsService::new(
        &builder::operator_catalog(Off),
        crate::compare::factory::new(builder::evaluation(FunctionItems, &Off), Off),
        crate::compare::concepts::binding::factory::new(Off, ryo_symbols::factory::new(Off)),
        Off,
        SelectionPolicies {
            planner: crate::operator_catalog::concepts::select_execution::factory::new(Off),
            access: select::factory::new(Off),
        },
        select_uniqueness::factory::new(Off),
        policies,
    );
    let mut work = test_operations::workload(OperatorName::Select, 2, Off)?;
    let shape = test_dispatch::numeric_shape(1);
    let (left, multiplicity) = match case {
        SelectionCase::Product => (
            TestTable::from_rows(&shape, &[&[5], &[2]]),
            Multiplicity::All,
        ),
        SelectionCase::DistinctSingle | SelectionCase::DistinctPair => (
            TestTable::from_rows(&shape, &[&[5], &[5], &[2]]),
            Multiplicity::Distinct,
        ),
    };
    let right = TestTable::from_rows(&shape, &[&[9], &[3]]);
    let readers = [left.reader(), right.reader()];
    let selected_readers = if matches!(case, SelectionCase::DistinctSingle) {
        &readers[..1]
    } else {
        readers.as_slice()
    };
    let mut writer = TestWriter::new(&test_dispatch::numeric_shape(selected_readers.len()));
    let args = SelectArguments {
        sources: (0..selected_readers.len())
            .map(|step| SelectSource {
                step: step.into(),
                alias: SourceAlias::Unwritten,
            })
            .collect(),
        columns: SelectedColumns::All,
        condition: RowCondition::Every,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    };
    let select = Selection {
        admission: None,
        candidates: Candidates::All,
        multiplicity,
        condition: Scalar::Value(CellKind::Flag, 1_u64.into()),
        values: (0..selected_readers.len())
            .map(|source| Scalar::Column(source.into(), 0.into(), CellKind::Number))
            .collect(),
    };
    let spec = SelectSpec {
        select: &select,
        args: &args,
        bucketed: [None, None],
        phase: PairPhase::CrossFile,
        reaches: [KeyReach::EveryPiece; 2],
    };
    let state = &mut work.worker.frame_mut().scratch;
    let scratch = SelectScratch {
        seen: &mut state.projected,
        answers: &mut state.answers,
    };
    crate::test_kernels::selection(
        worker.selection(),
        crate::kernels::concepts::selection_paths::factory::new(
            &worker,
            selected_readers,
            &mut work.context,
            &mut writer,
            scratch,
        ),
    )
    .scan(spec)?;
    Ok(writer.finish().rows_as_words())
}
