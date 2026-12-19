//! Open a selected pair policy over borrowed readers and verify the input arity contract.
use super::interface::BandPathBindingServicePort;
use crate::compare::schema::ScalarCell;
use crate::compare::types::{Comparator, Scalar};
use crate::kernels::concepts::band::schema::{BandHandled, BandRequest, PairPhase};
use crate::kernels::concepts::band_paths::interface::BandPathsServicePort;
use crate::kernels::concepts::band_paths::types::PairContext;
use crate::kernels::concepts::flat_eval::interface::FlatCompilerServicePort;
use crate::kernels::concepts::flat_eval::service_test as flat_tests;
use crate::operands::types::ProbeMark;
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::test_dispatch;
use crate::test_tables::TestTable;
use instrumentation::Off;
use ryo_table::table::types::{CellKind, KeyReach, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use std::sync::Arc;

pub(crate) fn open<'scan, 'read, 'cols, I, S, E, F, P>(
    binding: &'scan I,
    inputs: &[&'scan S],
    ctx: PairContext<'read, S::Cursor<'cols>>,
    compiler: &'scan P,
    eval: E,
    emit: F,
) -> impl BandPathsServicePort + 'scan
where
    I: BandPathBindingServicePort,
    'cols: 'read,
    'read: 'scan,
    S: TableRead + 'cols,
    P: FlatCompilerServicePort<'read, S::Cursor<'cols>> + 'scan,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
    F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan,
{
    I::Paths::from((binding, inputs, ctx, compiler, eval, emit))
}

#[test]
fn unsupported_arities_decline_both_attempts_without_evaluation_or_publication() {
    let policy = crate::kernels::concepts::band_paths::factory::new(Off);
    let flat = crate::kernels::concepts::flat_eval::factory::new(Off);
    let shape = test_dispatch::numeric_shape(1);
    let left = TestTable::from_rows(&shape, &[&[1]]);
    let right = TestTable::from_rows(&shape, &[&[2]]);
    let readers = [left.reader(), right.reader(), right.reader()];
    let inputs = readers.each_ref();
    let columns = inputs.map(|reader| [reader.column(0.into())]);
    let all_slices = [
        columns[0].as_slice(),
        columns[1].as_slice(),
        columns[2].as_slice(),
    ];
    let select = Selection {
        admission: None,
        candidates: Candidates::All,
        multiplicity: Multiplicity::All,
        condition: Scalar::Compare(
            Comparator::Less,
            Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Number)),
            Box::new(Scalar::Column(1.into(), 0.into(), CellKind::Number)),
        ),
        values: Vec::new(),
        plan: Arc::default(),
    };
    let request = BandRequest {
        select: &select,
        probe: &ProbeMark::Probed(1.into()),
    };
    for arity in [0, 1, 3] {
        let col_slices = &all_slices[..arity];
        let ctx = PairContext {
            columns: col_slices,
            bucketed: [None, None],
            phase: PairPhase::CrossFile,
            reaches: [KeyReach::EveryPiece; 2],
        };
        let compiler = flat_tests::open_compiler(&flat, col_slices);
        let mut paths = open(
            &policy,
            &inputs[..arity],
            ctx,
            &compiler,
            |_, _| panic!("evaluated {arity} sources"),
            |_, _| panic!("published from {arity} sources"),
        );
        assert_eq!(paths.sorted(request), Ok(BandHandled::Fallback));
        assert_eq!(paths.pushed(request), Ok(BandHandled::Fallback));
    }
}
