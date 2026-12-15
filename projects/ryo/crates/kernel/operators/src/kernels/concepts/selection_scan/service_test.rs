//! A reader admitted by the select item is projected onto the supplied destination.
use super::interface::SelectionScanServicePort;
use super::types::SelectSpec;
use crate::compare::types::Scalar;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::kernels::concepts::select_kernel::interface::SelectKernelServicePort as _;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort as _;
use crate::kernels::schema::SelectScratch;
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::test_tables::{TestTable, TestWriter};
use crate::{OperatorCall, OperatorName};
use instrumentation::Off;
use ryo_table::{
    table::types::{CellKind, KeyReach},
    table_write::interface::TableWriteServicePort as _,
};

fn check<'a>(service: impl SelectionScanServicePort<'a>, spec: SelectSpec<'_>) {
    assert_eq!(service.empty_input(), None);
    assert_eq!(service.scan(spec), Ok(()));
}

#[test]
fn projects_the_bound_source_in_encounter_order() {
    let mut work = crate::test_operations::workload(OperatorName::Select, 4, Off).unwrap();
    let bound = crate::prepare::service::bound_node(&work.plan, work.node);
    let OperatorCall::Select(args) = &bound.call else {
        panic!("expected a select")
    };
    let shape = crate::test_dispatch::numeric_shape(1);
    let table = TestTable::from_rows(&shape, &[&[8], &[2], &[8]]);
    let readers = [table.reader()];
    let mut writer = TestWriter::new(&shape);
    let select = Selection {
        admission: None,
        candidates: Candidates::All,
        multiplicity: Multiplicity::All,
        condition: Scalar::Value(CellKind::Flag, 1_u64.into()),
        values: vec![Scalar::Column(0.into(), 0.into(), CellKind::Number)],
    };
    let spec = SelectSpec {
        select: &select,
        args,
        bucketed: [None, None],
        phase: PairPhase::CrossFile,
        reaches: [KeyReach::EveryPiece; 2],
    };
    let kit = instrumentation::recording::Recorder::default();
    let worker = crate::test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone());
    let state = &mut work.worker.scratch;
    let scratch = SelectScratch {
        seen: &mut state.projected,
        answers: &mut state.answers,
    };
    let service = worker.selection(&readers, &mut work.context, &mut writer, scratch);
    check(service, spec);
    assert_eq!(writer.finish().rows_as_words(), [[8], [2], [8]]);
    let empty = TestTable::from_rows(&shape, &[]);
    let empty_readers = [empty.reader()];
    let mut empty_writer = TestWriter::new(&shape);
    let empty_scratch = SelectScratch {
        seen: &mut state.projected,
        answers: &mut state.answers,
    };
    let empty_scan = worker.selection(
        &empty_readers,
        &mut work.context,
        &mut empty_writer,
        empty_scratch,
    );
    assert_eq!(empty_scan.empty_input(), Some(0.into()));
    assert_eq!(empty_scan.select_rows(spec), Ok(()));
    assert_eq!(
        empty_writer.finish().rows_as_words(),
        Vec::<Vec<u64>>::new()
    );
    let snapshot = kit.snapshot().expect("scan closed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::selection_scan::service::scan"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.outcomes["Succeeded"], 1);
}

impl crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort
    for TestWriter
{
    fn projection(&mut self) -> &mut impl ryo_table::table_fill::interface::TableFillServicePort {
        self
    }
}
