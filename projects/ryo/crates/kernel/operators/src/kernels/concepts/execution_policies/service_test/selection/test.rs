//! Exercise both strategy choices over the same pair of tables.
use crate::compare::types::{FunctionItems, Scalar, SourceAlias};
use crate::kernels::concepts::band::interface::BandServicePort;
use crate::kernels::concepts::band::schema::{BandHandled, BandRequest, PairPhase};
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::band_paths::interface::BandPathsServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::concepts::selection_paths::service::SelectionPathsService;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort;
use crate::kernels::concepts::selection_scan::types::{ScanInputs, SelectSpec};
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort as _;
use crate::kernels::concepts::{axis, band_binding, select, select_uniqueness, selection_binding};
use crate::kernels::schema::SelectScratch;
use crate::kernels::service::KernelsService;
use crate::operands::types::{CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns};
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorName, SelectArguments};
use crate::run::interface::RunServicePort as _;
use crate::test_tables::{TestTable, TestWriter};
use crate::{builder, test_dispatch, test_operations};
use instrumentation::Off;
use ryo_table::table::types::{CellKind, KeyReach};
use ryo_table::table_write::interface::TableWriteServicePort as _;

#[derive(Clone)]
struct RejectPair;

impl BandBindingServicePort for RejectPair {
    fn bind<'scan, P>(&'scan self, _paths: P) -> impl BandServicePort + 'scan
    where
        P: BandPathsServicePort + 'scan,
    {
        self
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
    let normal = product(selection_binding::factory::new(
        Off,
        band_binding::factory::new(Off),
    ))
    .unwrap();
    assert_eq!(normal, [[5, 9], [5, 3], [2, 9], [2, 3]]);
    let rejected = product(selection_binding::factory::new(Off, RejectPair));
    assert_eq!(rejected, Err(OperatorFault::WrongBinding));
    assert_eq!(product(GeneralOnly(Off)).unwrap(), normal);
}

fn product(
    binding: impl SelectionBindingServicePort + Clone + Send + Sync,
) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let policies = super::super::policies(
        crate::run::concepts::native_keyed::factory::new(Off),
        axis::factory::new(Off),
        binding,
    );
    let worker = KernelsService::new(
        &builder::operator_catalog(Off),
        crate::compare::factory::new(builder::evaluation(FunctionItems, &Off), Off),
        crate::compare::concepts::binding::factory::new(Off, ryo_symbols::factory::new(Off)),
        Off,
        select::factory::new(Off),
        select_uniqueness::factory::new(Off),
        policies,
    );
    let mut work = test_operations::workload(OperatorName::Select, 2, Off)?;
    let shape = test_dispatch::numeric_shape(1);
    let left = TestTable::from_rows(&shape, &[&[5], &[2]]);
    let right = TestTable::from_rows(&shape, &[&[9], &[3]]);
    let readers = [left.reader(), right.reader()];
    let mut writer = TestWriter::new(&test_dispatch::numeric_shape(2));
    let args = SelectArguments {
        sources: [0, 1]
            .map(|step| SelectSource {
                step: step.into(),
                alias: SourceAlias::Unwritten,
            })
            .into(),
        columns: SelectedColumns::All,
        condition: RowCondition::Every,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    };
    let select = Selection {
        admission: None,
        candidates: Candidates::All,
        multiplicity: Multiplicity::All,
        condition: Scalar::Value(CellKind::Flag, 1_u64.into()),
        values: vec![
            Scalar::Column(0.into(), 0.into(), CellKind::Number),
            Scalar::Column(1.into(), 0.into(), CellKind::Number),
        ],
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
        SelectionPathsService::from((
            &worker,
            readers.as_slice(),
            &mut work.context,
            &mut writer,
            scratch,
        )),
    )
    .scan(spec)?;
    Ok(writer.finish().rows_as_words())
}
